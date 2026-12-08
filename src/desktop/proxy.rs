//! Guard HTTP forwards on loopback and adapt the desktop module for the native viewer.

use crate::port_forward::Destination;

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited, combinators::UnsyncBoxBody};
use hyper::body::Incoming;
use hyper::client::conn::http1::{self, SendRequest};
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode, header};
use hyper_util::rt::TokioIo;
use std::error::Error;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

const ADAPTER: &str = include_str!("desktop_bridge.js");
const MAX_MODULE: usize = 2 << 20;
const WEB_READ_DEADLINE: Duration = Duration::from_secs(30);
type BodyError = Box<dyn Error + Send + Sync>;
type Body = UnsyncBoxBody<Bytes, BodyError>;
type Sender = SendRequest<Incoming>;

#[derive(Clone)]
enum Upstream {
    Demo,
    Box(Destination),
    #[cfg(test)]
    Fixture(u16),
}

impl Upstream {
    fn is_desktop(&self) -> bool {
        match self {
            Self::Box(destination) => destination.port.is_desktop(),
            _ => true,
        }
    }

    async fn connect(&self, lifetime: CancellationToken) -> Result<Sender, BodyError> {
        match self {
            Self::Box(destination) => sender(destination.connect_http(lifetime.clone()).await?, lifetime).await,
            #[cfg(test)]
            Self::Fixture(port) => {
                let socket = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, *port)).await?;
                sender(socket, lifetime).await
            }
            Self::Demo => unreachable!("the demo is served directly"),
        }
    }
}

struct LocalHosts {
    port: u16,
    loopback: [String; 2],
}

impl LocalHosts {
    fn new(port: u16) -> Self {
        Self { port, loopback: [format!("127.0.0.1:{port}"), format!("localhost:{port}")] }
    }

    fn allows(&self, host: &str) -> bool {
        self.loopback.iter().any(|allowed| allowed == host)
            || (self.port == 80 && matches!(host, "127.0.0.1" | "localhost"))
    }

    fn origin(&self, host: &str) -> String {
        let authority = if self.port == 80 { host.strip_suffix(":80").unwrap_or(host) } else { host };
        format!("http://{authority}")
    }
}

pub async fn demo_url() -> std::io::Result<String> {
    listen(Upstream::Demo).await
}

async fn listen(upstream: Upstream) -> std::io::Result<String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let url = format!("http://{}", listener.local_addr()?);
    tokio::spawn(serve(listener, upstream));
    Ok(url)
}

pub(crate) async fn forward(listener: TcpListener, destination: Destination) {
    serve(listener, Upstream::Box(destination)).await;
}

async fn serve(listener: TcpListener, upstream: Upstream) {
    let Ok(addr) = listener.local_addr() else { return };
    let authorities = Arc::new(LocalHosts::new(addr.port()));
    let lifetime = CancellationToken::new();
    let _cancel_on_drop = lifetime.clone().drop_guard();
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _ = connections.join_next(), if !connections.is_empty() => {}
            result = listener.accept(), if connections.len() < 128 => {
                let Ok((socket, _)) = result else { break };
                let authorities = authorities.clone();
                let upstream = upstream.clone();
                let lifetime = lifetime.clone();
                connections.spawn(async move {
                    let connection = Arc::new(Mutex::new(None));
                    let service = service_fn(|req| {
                        let connection = connection.clone();
                        let authorities = authorities.clone();
                        let upstream = upstream.clone();
                        let lifetime = lifetime.clone();
                        async move {
                            let failure = if upstream.is_desktop() {
                                "Desktop connection ended. Close and reopen this window to reconnect."
                            } else {
                                "The forwarded connection ended."
                            };
                            let reply = handle(req, &authorities, &upstream, &connection, lifetime).await
                                .unwrap_or_else(|_| response(StatusCode::BAD_GATEWAY, failure));
                            Ok::<_, std::convert::Infallible>(reply)
                        }
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(socket), service)
                        .with_upgrades()
                        .await;
                });
            }
        }
    }
}

async fn handle(
    req: Request<Incoming>,
    authorities: &LocalHosts,
    upstream: &Upstream,
    connection: &Mutex<Option<Sender>>,
    lifetime: CancellationToken,
) -> Result<Response<Body>, BodyError> {
    let desktop = upstream.is_desktop();
    if let Some(reason) = rejection(&req, authorities, desktop) {
        return Ok(response(StatusCode::FORBIDDEN, reason));
    }
    if matches!(upstream, Upstream::Demo) {
        return Ok(demo(req.uri().path()));
    }
    proxy(req, upstream, connection, desktop, lifetime).await
}

fn rejection<B>(req: &Request<B>, authorities: &LocalHosts, desktop: bool) -> Option<&'static str> {
    let headers = req.headers();
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = hosts.next().and_then(|value| value.to_str().ok());
    let Some(host) = host.filter(|host| authorities.allows(host)) else {
        return Some("Invalid Host");
    };
    if hosts.next().is_some() || req.uri().authority().is_some() || req.method() == Method::CONNECT {
        return Some("Invalid request target or Host");
    }
    if headers.contains_key(header::UPGRADE) {
        let mut origins = headers.get_all(header::ORIGIN).iter();
        let origin = origins.next();
        let invalid = match origin {
            Some(origin) => origin != authorities.origin(host).as_str(),
            None => desktop,
        };
        if invalid || origins.next().is_some() {
            return Some("Invalid upgrade Origin");
        }
    }
    None
}

async fn sender(
    socket: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
    lifetime: CancellationToken,
) -> Result<Sender, BodyError> {
    let (send, connection) = http1::handshake(TokioIo::new(socket)).await?;
    tokio::spawn(async move { lifetime.run_until_cancelled(connection.with_upgrades()).await });
    Ok(send)
}

async fn exchange(
    req: Request<Incoming>,
    upstream: &Upstream,
    connection: &Mutex<Option<Sender>>,
    lifetime: CancellationToken,
) -> Result<Response<Incoming>, BodyError> {
    let mut connection = connection.lock().await;
    let mut previous = connection.take();
    if let Some(send) = previous.as_mut()
        && send.ready().await.is_err()
    {
        previous = None;
    }
    let mut send = match previous {
        Some(send) => send,
        None => upstream.connect(lifetime).await?,
    };
    let reply = send.send_request(req).await?;
    // Keep the sender only after a completed exchange so a timeout drops it.
    if reply.status() != StatusCode::SWITCHING_PROTOCOLS {
        *connection = Some(send);
    }
    Ok(reply)
}

async fn proxy(
    mut req: Request<Incoming>,
    upstream: &Upstream,
    connection: &Mutex<Option<Sender>>,
    desktop: bool,
    lifetime: CancellationToken,
) -> Result<Response<Body>, BodyError> {
    let module = desktop && req.uri().path() == "/app.js";
    let incoming_upgrade = req.headers().contains_key(header::UPGRADE).then(|| hyper::upgrade::on(&mut req));
    if module {
        req.headers_mut().remove(header::ACCEPT_ENCODING);
        req.headers_mut().remove(header::IF_NONE_MATCH);
        req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    }
    let mut reply =
        tokio::time::timeout(WEB_READ_DEADLINE, exchange(req, upstream, connection, lifetime.clone())).await??;
    if reply.status() == StatusCode::SWITCHING_PROTOCOLS
        && let Some(incoming) = incoming_upgrade
    {
        let outgoing = hyper::upgrade::on(&mut reply);
        tokio::spawn(async move {
            lifetime
                .run_until_cancelled(async {
                    if let Ok((left, right)) = tokio::try_join!(incoming, outgoing) {
                        let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(left), &mut TokioIo::new(right)).await;
                    }
                })
                .await;
        });
    }

    if module && reply.status() == StatusCode::OK {
        let (mut parts, body) = reply.into_parts();
        let source =
            tokio::time::timeout(WEB_READ_DEADLINE, Limited::new(body, MAX_MODULE).collect()).await??.to_bytes();
        parts.headers.remove(header::CONTENT_LENGTH);
        parts.headers.remove(header::TRANSFER_ENCODING);
        parts.headers.remove(header::ETAG);
        parts.headers.remove(header::CONTENT_ENCODING);
        parts.headers.insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
        return Ok(Response::from_parts(parts, full(adapt(&source))));
    }
    Ok(reply.map(|body| body.map_err(BodyError::from).boxed_unsync()))
}

fn adapt(source: &[u8]) -> Vec<u8> {
    let adapter = ADAPTER.replace(
        "window.webkit?.messageHandlers?.discoboxDesktop?.postMessage({kind, value})",
        "window.ipc?.postMessage(JSON.stringify({kind, value}))",
    );
    let mut script = source.to_vec();
    script.push(b'\n');
    script.extend_from_slice(adapter.as_bytes());
    script
}

fn full(content: impl Into<Bytes>) -> Body {
    Full::new(content.into()).map_err(|e| match e {}).boxed_unsync()
}

fn response(status: StatusCode, content: &'static str) -> Response<Body> {
    let mut response = Response::new(full(content));
    *response.status_mut() = status;
    response
}

fn demo(path: &str) -> Response<Body> {
    let (kind, body) = match path {
        "/" => ("text/html; charset=utf-8", full(include_str!("demo.html"))),
        "/app.js" => ("text/javascript", full(adapt(include_bytes!("demo.js")))),
        _ => return response(StatusCode::NOT_FOUND, "Not Found"),
    };
    let mut response = Response::new(body);
    response.headers_mut().insert(header::CONTENT_TYPE, header::HeaderValue::from_static(kind));
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_80_accepts_an_implicit_port_and_uses_the_browser_origin() {
        let default = LocalHosts::new(80);
        let custom = LocalHosts::new(8080);
        for (host, origin) in
            [("127.0.0.1", "http://127.0.0.1"), ("127.0.0.1:80", "http://127.0.0.1"), ("localhost", "http://localhost")]
        {
            let request = Request::builder()
                .header(header::HOST, host)
                .header(header::UPGRADE, "websocket")
                .header(header::ORIGIN, origin)
                .body(())
                .unwrap();
            assert_eq!(rejection(&request, &default, true), None);
            assert_eq!(rejection(&request, &custom, true), Some("Invalid Host"));
        }
        assert!(!default.allows("unrelated.test"));
        assert!(!default.allows("localhost:443"));
    }

    #[test]
    fn only_desktop_requires_origin_but_all_http_upgrades_reject_foreign_origins() {
        let hosts = LocalHosts::new(8080);
        let mut request = Request::builder()
            .header(header::HOST, "127.0.0.1:8080")
            .header(header::UPGRADE, "websocket")
            .body(())
            .unwrap();
        assert_eq!(rejection(&request, &hosts, false), None);
        assert_eq!(rejection(&request, &hosts, true), Some("Invalid upgrade Origin"));

        for origin in ["https://127.0.0.1:8080", "http://localhost:8080", "https://unrelated.test", "null"] {
            request.headers_mut().insert(header::ORIGIN, origin.parse().unwrap());
            for desktop in [true, false] {
                assert_eq!(rejection(&request, &hosts, desktop), Some("Invalid upgrade Origin"));
            }
        }
        let same = header::HeaderValue::from_static("http://127.0.0.1:8080");
        request.headers_mut().insert(header::ORIGIN, same.clone());
        assert_eq!(rejection(&request, &hosts, true), None);
        assert_eq!(rejection(&request, &hosts, false), None);
        request.headers_mut().append(header::ORIGIN, same);
        assert_eq!(rejection(&request, &hosts, true), Some("Invalid upgrade Origin"));
        assert_eq!(rejection(&request, &hosts, false), Some("Invalid upgrade Origin"));
    }

    #[test]
    fn upstream_connection_is_reused_across_requests_from_one_downstream() {
        crate::net::transport::runtime().block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
                let url = listen(Upstream::Fixture(listener.local_addr().unwrap().port())).await.unwrap();
                let upstream = tokio::spawn(async move {
                    let (socket, _) = listener.accept().await.unwrap();
                    let service = service_fn(|request: Request<Incoming>| async move {
                        Ok::<_, std::convert::Infallible>(Response::new(Full::new(Bytes::copy_from_slice(
                            request.uri().path().as_bytes(),
                        ))))
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(socket), service)
                        .await;
                });

                let authority = url.trim_start_matches("http://");
                let stream = tokio::net::TcpStream::connect(authority).await.unwrap();
                let (mut send, client) = http1::handshake(TokioIo::new(stream)).await.unwrap();
                tokio::spawn(client);
                for path in ["/first", "/second", "/third"] {
                    let request = Request::builder()
                        .uri(path)
                        .header(header::HOST, authority)
                        .body(Full::<Bytes>::default())
                        .unwrap();
                    // Keep-alive hands the connection back only once the last reply has been
                    // read to the end; sending before then fails with "connection was not ready".
                    send.ready().await.unwrap();
                    let reply = send.send_request(request).await.unwrap();
                    assert_eq!(reply.status(), StatusCode::OK);
                    assert_eq!(reply.into_body().collect().await.unwrap().to_bytes().as_ref(), path.as_bytes());
                }
                drop(send);
                upstream.await.unwrap();
            })
            .await
            .unwrap();
        });
    }

    #[test]
    fn desktop_proxy_relays_the_viewers_websocket() {
        use futures_util::{SinkExt, StreamExt};
        use tokio_tungstenite::tungstenite::{Error, Message, client::IntoClientRequest, handshake::server::Request};

        crate::net::transport::runtime().block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let service = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
                let port = service.local_addr().unwrap().port();
                let upstream = tokio::spawn(async move {
                    let (socket, _) = service.accept().await.unwrap();
                    let mut ws = tokio_tungstenite::accept_hdr_async(socket, |request: &Request, response| {
                        assert_eq!(request.uri().path(), "/websockify");
                        Ok(response)
                    })
                    .await
                    .unwrap();
                    let message = ws.next().await.unwrap().unwrap();
                    assert_eq!(message.into_data().as_ref(), b"hello");
                    ws.send(Message::binary(Bytes::from_static(b"viewer frame"))).await.unwrap();
                });
                let origin = listen(Upstream::Fixture(port)).await.unwrap();
                let url = format!("{}/websockify", origin.replacen("http:", "ws:", 1));
                let address = url::Url::parse(&origin).unwrap().port().unwrap();
                for invalid in [None, Some("null"), Some("https://unrelated.test")] {
                    let mut request = url.clone().into_client_request().unwrap();
                    if let Some(origin) = invalid {
                        request.headers_mut().insert(header::ORIGIN, origin.parse().unwrap());
                    }
                    let stream = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, address)).await.unwrap();
                    let error = tokio_tungstenite::client_async(request, stream).await.unwrap_err();
                    assert!(matches!(error, Error::Http(response) if response.status() == StatusCode::FORBIDDEN));
                }
                let mut request = url.into_client_request().unwrap();
                request.headers_mut().insert(header::ORIGIN, origin.parse().unwrap());
                let stream = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, address)).await.unwrap();
                let (mut ws, _) = tokio_tungstenite::client_async(request, stream).await.unwrap();
                ws.send(Message::binary(Bytes::from_static(b"hello"))).await.unwrap();
                assert_eq!(ws.next().await.unwrap().unwrap().into_data().as_ref(), b"viewer frame");
                upstream.await.unwrap();
            })
            .await
            .unwrap();
        });
    }

    #[test]
    fn proxy_adapts_the_desktop_module_and_rejects_unrelated_hosts() {
        crate::net::transport::runtime().block_on(async {
            let service = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
            let port = service.local_addr().unwrap().port();
            let upstream = tokio::spawn(async move {
                let (socket, _) = service.accept().await.unwrap();
                let serve = service_fn(|req: Request<Incoming>| async move {
                    assert_eq!(req.uri().path(), "/app.js");
                    assert!(!req.headers().contains_key(header::ACCEPT_ENCODING));
                    Ok::<_, std::convert::Infallible>(
                        Response::builder()
                            .header(header::CONTENT_TYPE, "text/javascript")
                            .header(header::ETAG, "fixture")
                            .body(Full::new(Bytes::from_static(b"const state = {};")))
                            .unwrap(),
                    )
                });
                let _ = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(socket), serve).await;
            });

            let url = listen(Upstream::Fixture(port)).await.unwrap();
            let http = reqwest::ClientBuilder::new().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
            let blocked = http.get(&url).header(header::HOST, "unrelated.test").send().await.unwrap();
            assert_eq!(blocked.status(), StatusCode::FORBIDDEN);
            let res = http.get(format!("{url}/app.js")).header(header::ACCEPT_ENCODING, "gzip").send().await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
            assert!(!res.headers().contains_key(header::ETAG));
            let script = res.text().await.unwrap();
            assert!(script.starts_with("const state = {};"));
            assert!(script.contains("window.ipc?.postMessage(JSON.stringify({kind, value}))"));
            upstream.abort();
        });
    }

    /// What the viewer opens reaches the desktop with its key, which the desktop trades for a
    /// cookie (as discobox's `requireToken` does), and the cookie then opens the page.
    #[test]
    fn the_viewers_keyed_link_opens_the_desktop_through_the_proxy() {
        const KEY: &str = "k3y/with+symbols&=";
        crate::net::transport::runtime().block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let service = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
                let port = service.local_addr().unwrap().port();
                let upstream = tokio::spawn(async move {
                    loop {
                        let (socket, _) = service.accept().await.unwrap();
                        let serve = service_fn(|req: Request<Incoming>| async move {
                            let keyed = url::form_urlencoded::parse(req.uri().query().unwrap_or("").as_bytes())
                                .any(|(name, value)| name == "token" && value == KEY);
                            let cookie = req.headers().get(header::COOKIE).is_some_and(|c| c == "discobox-desktop-1=d");
                            let reply = Response::builder();
                            let reply = if keyed {
                                reply
                                    .status(StatusCode::SEE_OTHER)
                                    .header(header::LOCATION, "/")
                                    .header(header::SET_COOKIE, "discobox-desktop-1=d; Path=/; HttpOnly; SameSite=Lax")
                            } else if cookie {
                                reply.status(StatusCode::OK)
                            } else {
                                reply.status(StatusCode::UNAUTHORIZED)
                            };
                            Ok::<_, std::convert::Infallible>(reply.body(Full::new(Bytes::new())).unwrap())
                        });
                        tokio::spawn(
                            hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(socket), serve),
                        );
                    }
                });

                let origin = listen(Upstream::Fixture(port)).await.unwrap();
                let http = reqwest::ClientBuilder::new()
                    .no_proxy()
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .unwrap();
                let bare = http.get(&origin).send().await.unwrap();
                assert_eq!(bare.status(), StatusCode::UNAUTHORIZED);

                let page = super::super::viewer_url(&origin, Some(KEY)).unwrap();
                let keyed = http.get(page.as_str()).send().await.unwrap();
                assert_eq!(keyed.status(), StatusCode::SEE_OTHER);
                assert_eq!(keyed.headers()[header::LOCATION], "/");
                let cookie =
                    keyed.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap().to_string();
                let page = http.get(format!("{origin}/")).header(header::COOKIE, cookie).send().await.unwrap();
                assert_eq!(page.status(), StatusCode::OK);
                upstream.abort();
            })
            .await
            .unwrap();
        });
    }
}
