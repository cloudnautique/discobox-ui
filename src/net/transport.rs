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
use http_body_util::{BodyExt, Full, StreamBody, combinators::UnsyncBoxBody};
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

    async fn read_capped(mut self) -> Result<Vec<u8>, ClientError> {
        let too_large = || ClientError::new("The server’s answer is larger than 8 MiB");
        let length = self
            .headers()
            .get(hyper::header::CONTENT_LENGTH)
            .and_then(|length| length.to_str().ok())
            .and_then(|length| length.parse::<u64>().ok());
        if length.is_some_and(|length| length > MAX_BODY as u64) {
            return Err(too_large());
        }
        let mut body = Vec::new();
        while let Some(chunk) =
            self.chunk().await.map_err(|error| transport_error(format!("The answer broke off: {error}")))?
        {
            if chunk.len() > MAX_BODY - body.len() {
                return Err(too_large());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(body)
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

/// A client for an HTTP(S) server, honouring the proxy settings unless the server is this
/// computer's. `http1` keeps it to HTTP/1.1, for a websocket upgrade: over HTTPS the ALPN may
/// otherwise settle on HTTP/2, and the server answers the upgrade 426.
pub(super) fn http_client(base: &str, http1: bool) -> reqwest::ClientBuilder {
    let mut builder =
        reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).redirect(reqwest::redirect::Policy::none());
    if is_loopback_url(base) {
        builder = builder.no_proxy();
    }
    if http1 {
        builder = builder.http1_only();
    }
    builder
}

enum Route {
    Http {
        base: String,
        client: reqwest::Client,
        /// HTTP/1.1 only, for websocket upgrades: `client` may negotiate HTTP/2 (reqwest's
        /// `http2` is on through iroh's resolver), which can't carry `Connection: Upgrade`.
        upgrade: reqwest::Client,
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
                let started = std::time::Instant::now();
                let resolved = match &self.endpoint {
                    Endpoint::Named { name, addrs } => {
                        let resolved = resolve_name(name, addrs).await?;
                        let named = self.endpoint.clone();
                        let peer = match &resolved {
                            Endpoint::Iroh { peer, .. } => Some(*peer),
                            _ => None,
                        };
                        tokio::task::spawn_blocking(move || {
                            super::config::verify_named_peer(&super::config::servers_path(), &named, peer)
                        })
                        .await
                        .map_err(|e| ClientError::new(format!("Couldn’t check the server’s peer ID: {e}")))?
                        .map_err(ClientError::new)?;
                        resolved
                    }
                    other => other.clone(),
                };
                crate::client::timed::took("route: address resolved", started);
                Ok(match resolved {
                    Endpoint::Http(base) => {
                        let build = |http1: bool| {
                            http_client(&base, http1).build().map_err(|e| ClientError::new(format!("HTTP client: {e}")))
                        };
                        let (client, upgrade) = (build(false)?, build(true)?);
                        Route::Http { base, client, upgrade }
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
        let started = std::time::Instant::now();
        let result = match tokio::time::timeout(deadline, self.request_inner(method, path, body)).await {
            Ok(r) => r,
            Err(_) => Err(transport_error(format!("The server didn’t answer within {} seconds", deadline.as_secs()))),
        };
        trace(method, path, &result);
        let status = result.as_ref().map_or(0, |r| r.status);
        crate::client::timed::took(&format!("{method} {} → {status}", path.split('?').next().unwrap_or(path)), started);
        result
    }

    async fn request_inner(&self, method: &str, path: &str, body: Option<Bytes>) -> Result<Response, ClientError> {
        let response = self.open(method, path, body.map(RequestBody::Json), "application/json", None).await?;
        let status = response.status();
        let recording_truncated_from = response
            .headers()
            .get("X-Discobox-Audit-Truncated")
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.parse().ok());
        let body = response.read_capped().await;
        let body = match body {
            Err(error) if error.kind == ErrorKind::Transport => match self.route().await? {
                Route::Iroh(peer) => return Err(peer.explain(error)),
                _ => return Err(error),
            },
            result => result?,
        };
        Ok(Response { status, body, recording_truncated_from })
    }

    /// The deadline applies to response headers. The event reader has its own idle deadline.
    pub(crate) async fn open_events(&self, path: &str, cursor: Option<i64>) -> Result<Option<EventBody>, ClientError> {
        let response =
            tokio::time::timeout(Duration::from_secs(15), self.open("GET", path, None, "text/event-stream", cursor))
                .await
                .map_err(|_| transport_error("The server didn’t open the event stream within 15 seconds"))??;
        trace_outcome("GET", path, || format!("{} (event stream)", response.status()));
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
            Route::Http { base, client, .. } => {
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

/// `DISCOBOX_UI_TRACE=1` prints one line per request to stderr (when it was made, what, and how it
/// ended), to see how often the app asks a real server for what.
fn trace(method: &str, path: &str, result: &Result<Response, ClientError>) {
    trace_outcome(method, path, || match result {
        Ok(r) => r.status.to_string(),
        Err(e) => format!("error: {}", e.message),
    });
}

fn trace_outcome(method: &str, path: &str, outcome: impl FnOnce() -> String) {
    use std::sync::OnceLock;
    static ON: OnceLock<(bool, std::time::Instant)> = OnceLock::new();
    let (on, start) = ON.get_or_init(|| (std::env::var_os("DISCOBOX_UI_TRACE").is_some(), std::time::Instant::now()));
    if *on {
        eprintln!("{}", trace_line(start.elapsed().as_secs_f32(), method, path, &outcome()));
    }
}

/// One line of the network trace. What a server answers with can echo a credential, and a path can
/// carry one in its query, so both go through the diagnostics redactor first.
fn trace_line(seconds: f32, method: &str, path: &str, outcome: &str) -> String {
    format!("[net] {seconds:7.1}s {method} {} -> {}", crate::diag::redact(path), crate::diag::redact(outcome))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn the_trace_never_carries_a_credential_an_error_echoed() {
        let line = trace_line(
            1.0,
            "GET",
            "/p?password=hunter2hunter2",
            "refused: {\"token\": \"ghp_abcdefghijklmnopqrstuvwxyz0123456789\"} Authorization: Bearer abcd1234",
        );
        for secret in ["hunter2", "ghp_abcdefgh", "abcd1234"] {
            assert!(!line.contains(secret), "{line}");
        }
        assert!(line.contains("GET") && line.contains("refused"));
    }

    async fn send_reply(mut io: impl AsyncRead + AsyncWrite + Unpin, reply: &'static [u8], chunks: usize) {
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            request.push(io.read_u8().await.unwrap());
        }
        if io.write_all(reply).await.is_err() {
            return;
        }
        let chunk = vec![0; MAX_BODY / 8];
        for _ in 0..chunks {
            let prefix = format!("{:x}\r\n", chunk.len());
            if io.write_all(prefix.as_bytes()).await.is_err()
                || io.write_all(&chunk).await.is_err()
                || io.write_all(b"\r\n").await.is_err()
            {
                return;
            }
        }
        if chunks != 0 {
            let _ = io.write_all(b"0\r\n\r\n").await;
        }
    }

    async fn reqwest_reply(reply: &'static [u8], chunks: usize) -> EventBody {
        let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            send_reply(listener.accept().await.unwrap().0, reply, chunks).await;
        });
        EventBody::Http(
            reqwest::Client::builder()
                .no_proxy()
                .build()
                .unwrap()
                .get(format!("http://{address}/"))
                .send()
                .await
                .unwrap(),
        )
    }

    #[test]
    fn http_requests_append_routes_to_the_configured_prefix() {
        runtime().block_on(async {
            let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let base = format!("http://{}/Team/discobox/", listener.local_addr().unwrap());
            let fixture = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    request.push(stream.read_u8().await.unwrap());
                }
                assert!(request.starts_with(b"GET /Team/discobox/projects HTTP/1.1\r\n"));
                stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]").await.unwrap();
            });
            let endpoint = Endpoint::parse(&base).unwrap();
            let response = Transport::new(endpoint, IrohOptions::default())
                .request("GET", "/projects", None, Duration::from_secs(5))
                .await
                .unwrap();
            assert_eq!(response.body, b"[]");
            fixture.await.unwrap();
        });
    }

    #[test]
    fn reqwest_checks_length_and_stops_reading_chunked_answers_at_the_limit() {
        runtime().block_on(async {
            let oversized = reqwest_reply(b"HTTP/1.1 200 OK\r\nContent-Length: 8388609\r\n\r\n", 0).await;
            assert_too_large(oversized.read_capped().await.unwrap_err());
            let chunked = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n";
            let exact = reqwest_reply(chunked, 8).await;
            assert_eq!(exact.read_capped().await.unwrap().len(), MAX_BODY);
            let oversized = reqwest_reply(chunked, 9).await;
            assert_too_large(oversized.read_capped().await.unwrap_err());
        });
    }

    #[test]
    fn shared_local_and_iroh_reader_distinguishes_oversized_from_broken_answers() {
        runtime().block_on(async {
            let (client, server) = tokio::io::duplex(64 * 1024);
            tokio::spawn(send_reply(server, b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n", 9));
            let response = http1(client, "GET", "/", None, "*/*", None).await.unwrap();
            assert_too_large(response.read_capped().await.unwrap_err());

            let (client, server) = tokio::io::duplex(64 * 1024);
            tokio::spawn(send_reply(server, b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nX", 0));
            let response = http1(client, "GET", "/", None, "*/*", None).await.unwrap();
            assert_eq!(response.read_capped().await.unwrap_err().kind, ErrorKind::Transport);
        });
    }

    fn assert_too_large(error: ClientError) {
        assert_eq!(error.kind, ErrorKind::Other);
        assert_eq!(error.message, "The server’s answer is larger than 8 MiB");
    }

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
