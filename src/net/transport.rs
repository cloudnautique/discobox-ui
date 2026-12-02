//! One request to a Discobox server, over whichever way it is reached: a local socket, a
//! Windows named pipe, HTTP(S), or an iroh peer. Unix, pipe and iroh all carry plain HTTP/1.1
//! to the logical host `discobox.local`, as `pkg/endpoint` does.

use super::endpoint::Endpoint;
use super::iroh::{IrohOptions, IrohPeer};
use crate::client::{ClientError, ErrorKind};
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};

/// The logical host every non-HTTP transport sends (`endpoint.go`).
pub const LOCAL_HOST: &str = "discobox.local";
/// Bodies larger than this are refused, as the companion refuses them.
pub const MAX_BODY: usize = 8 << 20;

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

/// The process's one async runtime; blocking callers (the UI's worker threads) enter it.
pub fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("discobox-net")
            .enable_all()
            .build()
            .expect("start the network runtime")
    })
}

enum Route {
    Http {
        base: String,
        client: reqwest::Client,
    },
    Unix(std::path::PathBuf),
    #[cfg_attr(not(windows), allow(dead_code))]
    Npipe(String),
    Iroh(Arc<IrohPeer>),
}

/// A server, ready to take requests. A `discobox://<name>` address resolves on first use.
pub struct Transport {
    endpoint: Endpoint,
    iroh: IrohOptions,
    route: tokio::sync::OnceCell<Route>,
}

fn transport_error(message: impl Into<String>) -> ClientError {
    ClientError::new(message).kind(ErrorKind::Transport)
}

impl Transport {
    pub fn new(endpoint: Endpoint, iroh: IrohOptions) -> Transport {
        Transport { endpoint, iroh, route: tokio::sync::OnceCell::new() }
    }

    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    async fn route(&self) -> Result<&Route, ClientError> {
        self.route
            .get_or_try_init(|| async {
                let resolved = match &self.endpoint {
                    Endpoint::Named { name, addrs } => resolve_name(name, addrs).await?,
                    other => other.clone(),
                };
                Ok(match resolved {
                    Endpoint::Http(base) => {
                        let client = reqwest::Client::builder()
                            .connect_timeout(Duration::from_secs(10))
                            .redirect(reqwest::redirect::Policy::none())
                            .build()
                            .map_err(|e| ClientError::new(format!("HTTP client: {e}")))?;
                        Route::Http { base, client }
                    }
                    Endpoint::Unix(path) => Route::Unix(path),
                    Endpoint::Npipe(path) => Route::Npipe(path),
                    Endpoint::Iroh { peer, addrs } => {
                        Route::Iroh(Arc::new(IrohPeer::new(peer, addrs, self.iroh.clone())?))
                    }
                    Endpoint::Named { .. } => unreachable!("resolved above"),
                })
            })
            .await
    }

    /// Send one request and read the whole answer, within `deadline`.
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Vec<u8>>,
        deadline: Duration,
    ) -> Result<Response, ClientError> {
        match tokio::time::timeout(deadline, self.request_inner(method, path, body)).await {
            Ok(r) => r,
            Err(_) => Err(transport_error(format!("The server didn’t answer within {} seconds", deadline.as_secs()))),
        }
    }

    async fn request_inner(&self, method: &str, path: &str, body: Option<Vec<u8>>) -> Result<Response, ClientError> {
        match self.route().await? {
            Route::Http { base, client } => {
                let method =
                    reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| ClientError::new(e.to_string()))?;
                let mut req = client.request(method, format!("{base}{path}")).header("Accept", "application/json");
                if let Some(b) = body {
                    req = req.header("Content-Type", "application/json").body(b);
                }
                let res = req.send().await.map_err(|e| {
                    let text = error_chain(&e);
                    let kind = if text.contains("certificate") || text.contains("UnknownIssuer") {
                        ErrorKind::Certificate
                    } else {
                        ErrorKind::Transport
                    };
                    ClientError::new(format!("Couldn’t reach {base}: {text}")).kind(kind)
                })?;
                let status = res.status().as_u16();
                let bytes =
                    res.bytes().await.map_err(|e| transport_error(format!("The answer from {base} broke off: {e}")))?;
                if bytes.len() > MAX_BODY {
                    return Err(ClientError::new("The server’s answer is larger than 8 MiB"));
                }
                Ok(Response { status, body: bytes.to_vec() })
            }
            Route::Unix(path_) => {
                #[cfg(unix)]
                {
                    let stream = tokio::net::UnixStream::connect(path_).await.map_err(|e| {
                        transport_error(format!("Discobox isn’t running on this computer ({}: {e})", path_.display()))
                    })?;
                    http1(stream, method, path, body).await
                }
                #[cfg(not(unix))]
                Err(ClientError::new(format!("unix sockets aren’t available here ({})", path_.display())))
            }
            Route::Npipe(pipe) => {
                #[cfg(windows)]
                {
                    let stream = tokio::net::windows::named_pipe::ClientOptions::new().open(pipe).map_err(|e| {
                        transport_error(format!("Discobox isn’t running on this computer ({pipe}: {e})"))
                    })?;
                    http1(stream, method, path, body).await
                }
                #[cfg(not(windows))]
                Err(ClientError::new(format!("named pipes exist only on Windows ({pipe})")))
            }
            Route::Iroh(peer) => {
                let stream = peer.open_stream().await?;
                http1(stream, method, path, body).await.map_err(|e| peer.explain(e))
            }
        }
    }
}

fn error_chain(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        let part = s.to_string();
        if !text.contains(&part) {
            text.push_str(": ");
            text.push_str(&part);
        }
        source = s.source();
    }
    text
}

/// One HTTP/1.1 exchange on a fresh byte stream, to `discobox.local`.
pub async fn http1<S>(io: S, method: &str, path: &str, body: Option<Vec<u8>>) -> Result<Response, ClientError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, conn) = hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(io))
        .await
        .map_err(|e| transport_error(format!("The server closed the connection: {e}")))?;
    tokio::spawn(async move {
        let _ = conn.await;
    });
    let mut req = hyper::Request::builder()
        .method(method)
        .uri(path)
        .header(hyper::header::HOST, LOCAL_HOST)
        .header(hyper::header::ACCEPT, "application/json");
    if body.is_some() {
        req = req.header(hyper::header::CONTENT_TYPE, "application/json");
    }
    let req =
        req.body(Full::new(Bytes::from(body.unwrap_or_default()))).map_err(|e| ClientError::new(e.to_string()))?;
    let res =
        sender.send_request(req).await.map_err(|e| transport_error(format!("The request didn’t complete: {e}")))?;
    let status = res.status().as_u16();
    let body = Limited::new(res.into_body(), MAX_BODY)
        .collect()
        .await
        .map_err(|e| transport_error(format!("The answer broke off: {e}")))?
        .to_bytes();
    Ok(Response { status, body: body.to_vec() })
}

/// `discobox://<name>`: a `_discobox.<name>` TXT record naming one peer makes it that peer; no
/// record makes it `https://<name>`. A lookup that fails is an error, never a guess.
async fn resolve_name(name: &str, addrs: &[std::net::SocketAddr]) -> Result<Endpoint, ClientError> {
    let record = format!("_discobox.{name}");
    let resolver = iroh::dns::DnsResolver::new();
    let values: Vec<String> = match resolver.lookup_txt(record.clone(), Duration::from_secs(10)).await {
        Ok(found) => found.map(|r| r.to_string()).collect(),
        Err(e) => {
            let text = e.to_string().to_lowercase();
            // NXDOMAIN or an empty answer is "no record"; anything else is a failed lookup.
            if text.contains("no record") || text.contains("nxdomain") || text.contains("not found") {
                Vec::new()
            } else {
                return Err(transport_error(format!("Couldn’t look up {record}: {e}")));
            }
        }
    };
    let mut peer = None;
    for v in values.iter().map(|v| v.trim()).filter(|v| !v.is_empty()) {
        let id = super::peerid::PeerId::parse(v)
            .map_err(|e| ClientError::new(format!("{record} holds {v:?}, which is not a peer ID: {e}")))?;
        match peer {
            Some(p) if p != id => return Err(ClientError::new(format!("{record} names two peers; it must name one"))),
            _ => peer = Some(id),
        }
    }
    match peer {
        Some(peer) => Ok(Endpoint::Iroh { peer, addrs: addrs.to_vec() }),
        None if !addrs.is_empty() => Err(ClientError::new(format!(
            "addr= is a peer’s sockets, but {record} names no peer, so {name} is an HTTPS server"
        ))),
        None => Ok(Endpoint::Http(format!("https://{name}"))),
    }
}
