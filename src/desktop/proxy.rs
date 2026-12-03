//! Guard HTTP forwards on loopback and adapt the desktop module for the native viewer.

use crate::port_forward::Destination;

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited, combinators::UnsyncBoxBody};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Method, Request, Response, StatusCode, header};
use hyper_util::rt::TokioIo;
use std::error::Error;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

const ADAPTER: &str = include_str!("desktop_bridge.js");
const MAX_MODULE: usize = 2 << 20;
const WEB_READ_DEADLINE: Duration = Duration::from_secs(30);
type BodyError = Box<dyn Error + Send + Sync>;
type Body = UnsyncBoxBody<Bytes, BodyError>;

#[derive(Clone)]
enum Upstream {
    Demo,
    Box(Destination),
    #[cfg(test)]
    Fixture(u16),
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
    let authorities = Arc::new([addr.to_string(), format!("localhost:{}", addr.port())]);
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
                    let service = service_fn(|req| {
                        let authorities = authorities.clone();
                        let upstream = upstream.clone();
                        let lifetime = lifetime.clone();
                        async move {
                            let failure = match &upstream {
                                Upstream::Box(destination) if !destination.port.is_desktop() =>
                                    "The forwarded connection ended.",
                                _ => "Desktop connection ended. Close and reopen this window to reconnect.",
                            };
                            let reply = handle(req, authorities.as_ref(), upstream, lifetime).await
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
    authorities: &[String],
    upstream: Upstream,
    lifetime: CancellationToken,
) -> Result<Response<Body>, BodyError> {
    let headers = req.headers();
    let mut hosts = headers.get_all(header::HOST).iter();
    let host = hosts.next().and_then(|value| value.to_str().ok());
    let Some(host) = host.filter(|host| authorities.iter().any(|allowed| allowed == host)) else {
        return Ok(response(StatusCode::FORBIDDEN, "Invalid Host"));
    };
    if hosts.next().is_some() || req.uri().authority().is_some() || req.method() == Method::CONNECT {
        return Ok(response(StatusCode::FORBIDDEN, "Invalid request target or Host"));
    }
    if headers.contains_key(header::UPGRADE) {
        let mut origins = headers.get_all(header::ORIGIN).iter();
        let expected = format!("http://{host}");
        if origins.next().is_none_or(|origin| origin != expected.as_str()) || origins.next().is_some() {
            return Ok(response(StatusCode::FORBIDDEN, "Invalid upgrade Origin"));
        }
    }
    match upstream {
        Upstream::Demo => Ok(demo(req.uri().path())),
        Upstream::Box(destination) => {
            let desktop = destination.port.is_desktop();
            let socket = tokio::time::timeout(WEB_READ_DEADLINE, destination.connect_http(lifetime.clone())).await??;
            proxy(req, socket, desktop, lifetime).await
        }
        #[cfg(test)]
        Upstream::Fixture(port) => {
            let socket = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).await?;
            proxy(req, socket, true, lifetime).await
        }
    }
}

async fn proxy(
    mut req: Request<Incoming>,
    socket: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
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
    let (mut send, connection) = hyper::client::conn::http1::handshake(TokioIo::new(socket)).await?;
    tokio::spawn(async move {
        let _ = connection.with_upgrades().await;
    });
    let mut reply = tokio::time::timeout(WEB_READ_DEADLINE, send.send_request(req)).await??;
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
}
