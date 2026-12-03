//! One request to a Discobox server, over whichever way it is reached: a local socket, a
//! Windows named pipe, HTTP(S), or an iroh peer. Unix, pipe and iroh all carry plain HTTP/1.1
//! to the logical host `discobox.local`, as `pkg/endpoint` does.

mod websocket;
pub use websocket::WebSocket;

use super::endpoint::Endpoint;
use super::iroh::{IrohOptions, IrohPeer};
use crate::client::{ClientError, ErrorKind};
use bytes::Bytes;
use futures_util::StreamExt;
use http_body_util::{BodyExt, Full, Limited, StreamBody, combinators::UnsyncBoxBody};
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use url::{Host, Url};

/// The logical host every non-HTTP transport sends (`endpoint.go`).
pub const LOCAL_HOST: &str = "discobox.local";
/// Bodies larger than this are refused, as the companion refuses them.
pub const MAX_BODY: usize = 8 << 20;

fn is_loopback_url(base: &str) -> bool {
    let Ok(url) = Url::parse(base) else { return false };
    match url.host() {
        Some(Host::Domain(host)) => matches!(host, "localhost" | "localhost."),
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|ip| ip.is_loopback()),
        None => false,
    }
}

pub(crate) enum EventBody {
    Http(reqwest::Response),
    Http1 { response: hyper::Response<hyper::body::Incoming>, _task: ConnectionTask },
}

impl EventBody {
    pub(crate) async fn chunk(&mut self) -> Result<Option<Bytes>, ClientError> {
        match self {
            Self::Http(response) => response.chunk().await.map_err(|e| transport_error(e.to_string())),
            Self::Http1 { response, .. } => {
                while let Some(frame) = response.body_mut().frame().await {
                    let frame = frame.map_err(|e| transport_error(e.to_string()))?;
                    if let Ok(bytes) = frame.into_data() {
                        return Ok(Some(bytes));
                    }
                }
                Ok(None)
            }
        }
    }

    fn headers(&self) -> &hyper::HeaderMap {
        match self {
            Self::Http(response) => response.headers(),
            Self::Http1 { response, .. } => response.headers(),
        }
    }

    pub(crate) fn status(&self) -> u16 {
        match self {
            Self::Http(response) => response.status().as_u16(),
            Self::Http1 { response, .. } => response.status().as_u16(),
        }
    }
}

// A locally opened HTTP connection belongs to one response, including when the request is canceled.
pub(crate) struct ConnectionTask(tokio::task::JoinHandle<()>);

impl Drop for ConnectionTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Clone)]
pub(crate) enum RequestBody {
    Json(Bytes),
    File {
        file: Arc<Mutex<std::fs::File>>,
        size: u64,
        progress: crate::client::files::Progress,
        reported: Arc<AtomicU64>,
    },
}

impl RequestBody {
    fn content_type(&self) -> &'static str {
        match self {
            Self::Json(_) => "application/json",
            Self::File { .. } => "application/octet-stream",
        }
    }

    fn size(&self) -> u64 {
        match self {
            Self::Json(json) => json.len() as u64,
            Self::File { size, .. } => *size,
        }
    }
}

fn file_chunks(
    file: Arc<Mutex<std::fs::File>>,
    size: u64,
    progress: crate::client::files::Progress,
    reported: Arc<AtomicU64>,
) -> impl futures_util::Stream<Item = std::io::Result<Bytes>> + Send + 'static {
    futures_util::stream::try_unfold(0, move |offset| {
        let (file, progress, reported) = (file.clone(), progress.clone(), reported.clone());
        async move {
            if offset == size {
                return Ok(None);
            }
            let bytes = tokio::task::spawn_blocking(move || {
                // Each attempt has its own logical offset. Keep the seek and read together
                // even if a read from a canceled HTTP body is still running.
                let mut bytes = vec![0; (size - offset).min(64 * 1024) as usize];
                let mut file = file.lock().map_err(|_| std::io::Error::other("Upload file lock poisoned"))?;
                file.seek(SeekFrom::Start(offset))?;
                file.read_exact(&mut bytes)?;
                Ok::<_, std::io::Error>(Bytes::from(bytes))
            })
            .await??;
            let end = offset + bytes.len() as u64;
            let previous = reported.fetch_max(end, Ordering::Relaxed);
            if end > previous {
                progress(end - previous);
            }
            Ok(Some((bytes, end)))
        }
    })
}

pub struct Response {
    pub status: u16,
    pub recording_truncated_from: Option<u64>,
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
                        let mut builder = reqwest::Client::builder()
                            .connect_timeout(Duration::from_secs(10))
                            .redirect(reqwest::redirect::Policy::none());
                        if is_loopback_url(&base) {
                            builder = builder.no_proxy();
                        }
                        let client = builder.build().map_err(|e| ClientError::new(format!("HTTP client: {e}")))?;
                        Route::Http { base, client }
                    }
                    Endpoint::Unix(path) => Route::Unix(path),
                    Endpoint::Npipe(path) => Route::Npipe(path),
                    Endpoint::Iroh { peer, addrs } => {
                        let options = self.iroh.clone();
                        let peer =
                            tokio::task::spawn_blocking(move || IrohPeer::new(peer, addrs, options)).await.map_err(
                                |error| ClientError::new(format!("Couldn’t prepare the Discobox identity: {error}")),
                            )??;
                        Route::Iroh(Arc::new(peer))
                    }
                    Endpoint::Named { .. } => unreachable!("resolved above"),
                })
            })
            .await
    }

    pub(crate) async fn retire_iroh(&self) {
        if let Some(Route::Iroh(peer)) = self.route.get() {
            peer.retire().await;
        }
    }

    /// Send one request and read the whole answer, within `deadline`.
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Vec<u8>>,
        deadline: Duration,
    ) -> Result<Response, ClientError> {
        self.request_bytes(method, path, body.map(Bytes::from), deadline).await
    }

    pub(crate) async fn request_bytes(
        &self,
        method: &str,
        path: &str,
        body: Option<Bytes>,
        deadline: Duration,
    ) -> Result<Response, ClientError> {
        match tokio::time::timeout(deadline, self.request_inner(method, path, body)).await {
            Ok(r) => r,
            Err(_) => Err(transport_error(format!("The server didn’t answer within {} seconds", deadline.as_secs()))),
        }
    }

    async fn request_inner(&self, method: &str, path: &str, body: Option<Bytes>) -> Result<Response, ClientError> {
        let response = self.open(method, path, body.map(RequestBody::Json), "application/json", None).await?;
        let status = response.status();
        let recording_truncated_from = response
            .headers()
            .get("X-Discobox-Audit-Truncated")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        let body = match response {
            EventBody::Http(response) => {
                let bytes =
                    response.bytes().await.map_err(|e| transport_error(format!("The answer broke off: {e}")))?;
                if bytes.len() > MAX_BODY {
                    return Err(ClientError::new("The server’s answer is larger than 8 MiB"));
                }
                bytes
            }
            EventBody::Http1 { response, _task } => {
                let body = Limited::new(response.into_body(), MAX_BODY).collect().await;
                let body = body.map_err(|e| transport_error(format!("The answer broke off: {e}")));
                match self.route().await? {
                    Route::Iroh(peer) => body.map_err(|e| peer.explain(e))?.to_bytes(),
                    _ => body?.to_bytes(),
                }
            }
        };
        Ok(Response { status, body: body.to_vec(), recording_truncated_from })
    }

    /// The deadline applies to response headers. The event reader has its own idle deadline.
    pub(crate) async fn open_events(&self, path: &str, cursor: Option<i64>) -> Result<Option<EventBody>, ClientError> {
        let response =
            tokio::time::timeout(Duration::from_secs(15), self.open("GET", path, None, "text/event-stream", cursor))
                .await
                .map_err(|_| transport_error("The server didn’t open the event stream within 15 seconds"))??;
        match response.status() {
            404 | 405 => return Ok(None),
            200 => {}
            status => return Err(ClientError::new(format!("The project event stream answered {status}"))),
        }
        let is_event_stream = response
            .headers()
            .get(hyper::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("text/event-stream"));
        if !is_event_stream {
            return Err(ClientError::new("The server did not send a project event stream"));
        }
        Ok(Some(response))
    }

    pub(crate) async fn open_file_body(
        &self,
        method: &str,
        path: &str,
        body: Option<RequestBody>,
    ) -> Result<EventBody, ClientError> {
        tokio::time::timeout(Duration::from_secs(120), self.open(method, path, body, "*/*", None))
            .await
            .map_err(|_| transport_error("The file request timed out"))?
    }

    /// A small recorded response. Truncated recordings cannot supply a quota value.
    pub(crate) async fn quota_recording(&self, path: &str) -> Result<Option<Vec<u8>>, ClientError> {
        tokio::time::timeout(Duration::from_secs(6), async {
            let mut response = self.open("GET", path, None, "*/*", None).await?;
            if response.status() == 404 {
                drop(response);
                response = self.open("GET", &format!("/api{path}"), None, "*/*", None).await?;
            }
            if response.status() != 200 || response.headers().contains_key("X-Discobox-Audit-Truncated") {
                return Ok(None);
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                if bytes.len() + chunk.len() > 1 << 20 {
                    return Ok(None);
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(Some(bytes))
        })
        .await
        .map_err(|_| transport_error("The usage recording timed out"))?
    }

    async fn open(
        &self,
        method: &str,
        path: &str,
        body: Option<RequestBody>,
        accept: &'static str,
        cursor: Option<i64>,
    ) -> Result<EventBody, ClientError> {
        match self.route().await? {
            Route::Http { base, client } => {
                let method =
                    reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| ClientError::new(e.to_string()))?;
                let mut req = client.request(method, format!("{base}{path}")).header("Accept", accept);
                if let Some(id) = cursor {
                    req = req.header("Last-Event-ID", id.to_string());
                }
                if let Some(b) = body {
                    req = req.header("Content-Type", b.content_type()).header("Content-Length", b.size());
                    req = match b {
                        RequestBody::Json(data) => req.body(data),
                        RequestBody::File { file, size, progress, reported } => {
                            req.body(reqwest::Body::wrap_stream(file_chunks(file, size, progress, reported)))
                        }
                    };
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
                Ok(EventBody::Http(res))
            }
            Route::Unix(path_) => {
                #[cfg(unix)]
                {
                    let stream = tokio::net::UnixStream::connect(path_).await.map_err(|e| {
                        transport_error(format!("Discobox isn’t running on this computer ({}: {e})", path_.display()))
                    })?;
                    http1(stream, method, path, body, accept, cursor).await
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
                    http1(stream, method, path, body, accept, cursor).await
                }
                #[cfg(not(windows))]
                Err(ClientError::new(format!("named pipes exist only on Windows ({pipe})")))
            }
            Route::Iroh(peer) => {
                let stream = peer.open_stream().await?;
                http1(stream, method, path, body, accept, cursor).await.map_err(|e| peer.explain(e))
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
async fn http1<S>(
    io: S,
    method: &str,
    path: &str,
    body: Option<RequestBody>,
    accept: &'static str,
    cursor: Option<i64>,
) -> Result<EventBody, ClientError>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (mut sender, conn) = hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(io))
        .await
        .map_err(|e| transport_error(format!("The server closed the connection: {e}")))?;
    let task = ConnectionTask(tokio::spawn(async move {
        let _ = conn.await;
    }));
    let mut req = hyper::Request::builder()
        .method(method)
        .uri(path)
        .header(hyper::header::HOST, LOCAL_HOST)
        .header(hyper::header::ACCEPT, accept);
    if let Some(id) = cursor {
        req = req.header("Last-Event-ID", id.to_string());
    }
    if let Some(body) = &body {
        req = req
            .header(hyper::header::CONTENT_TYPE, body.content_type())
            .header(hyper::header::CONTENT_LENGTH, body.size());
    }
    let body: UnsyncBoxBody<Bytes, std::io::Error> = match body {
        Some(RequestBody::File { file, size, progress, reported }) => StreamBody::new(
            file_chunks(file, size, progress, reported).map(|chunk| chunk.map(hyper::body::Frame::data)),
        )
        .boxed_unsync(),
        json => Full::new(match json {
            Some(RequestBody::Json(data)) => data,
            _ => Bytes::new(),
        })
        .map_err(|e| match e {})
        .boxed_unsync(),
    };
    let req = req.body(body).map_err(|e| ClientError::new(e.to_string()))?;
    let res =
        sender.send_request(req).await.map_err(|e| transport_error(format!("The request didn’t complete: {e}")))?;
    Ok(EventBody::Http1 { response: res, _task: task })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn overlapping_upload_attempts_read_from_independent_offsets() {
        let mut file = tempfile::tempfile().unwrap();
        let bytes: Vec<_> = (0..160_000).map(|index| (index % 251) as u8).collect();
        std::io::Write::write_all(&mut file, &bytes).unwrap();
        let file = Arc::new(Mutex::new(file));
        let reported = Arc::new(AtomicU64::new(0));
        let stream = || file_chunks(file.clone(), bytes.len() as u64, Arc::new(|_| {}), reported.clone());
        let (first, retry) = (stream(), stream());
        tokio::pin!(first, retry);
        let chunk = 64 * 1024;
        assert_eq!(first.next().await.unwrap().unwrap().as_ref(), &bytes[..chunk]);
        assert_eq!(retry.next().await.unwrap().unwrap().as_ref(), &bytes[..chunk]);
        assert_eq!(retry.next().await.unwrap().unwrap().as_ref(), &bytes[chunk..2 * chunk]);
        assert_eq!(first.next().await.unwrap().unwrap().as_ref(), &bytes[chunk..2 * chunk]);
        assert_eq!(first.next().await.unwrap().unwrap().as_ref(), &bytes[2 * chunk..]);
        assert_eq!(retry.next().await.unwrap().unwrap().as_ref(), &bytes[2 * chunk..]);
        assert!(retry.next().await.is_none());
        assert_eq!(reported.load(Ordering::Relaxed), bytes.len() as u64);
    }

    #[test]
    fn bypasses_proxies_only_for_loopback_hosts() {
        for base in [
            "http://localhost:1234",
            "https://LOCALHOST.",
            "http://127.0.0.1",
            "http://127.10.20.30",
            "http://[::1]:1234",
            "http://[::ffff:127.0.0.1]",
        ] {
            assert!(is_loopback_url(base), "{base}");
        }
        for base in [
            "https://localhost.example",
            "http://localhost@example.test",
            "http://192.168.1.1",
            "http://[::]",
            "https://[::ffff:192.0.2.1]",
        ] {
            assert!(!is_loopback_url(base), "{base}");
        }
    }
}
