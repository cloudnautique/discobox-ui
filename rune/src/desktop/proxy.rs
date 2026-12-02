//! Serve the desktop module on a local origin, adding the companion’s clipboard adapter.

use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited, combinators::UnsyncBoxBody};
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper::{Request, Response, StatusCode, header};
use hyper_util::rt::TokioIo;
use std::error::Error;
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};

const ADAPTER: &str = include_str!("../../../Companion/internal/desktop/desktop_bridge.js");
const MAX_MODULE: usize = 2 << 20;
const WEB_READ_DEADLINE: Duration = Duration::from_secs(30);
type BodyError = Box<dyn Error + Send + Sync>;
type Body = UnsyncBoxBody<Bytes, BodyError>;

pub async fn listen(port: Option<u16>) -> std::io::Result<String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let authority = Arc::new(listener.local_addr()?.to_string());
    let url = format!("http://{authority}");
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let authority = authority.clone();
            tokio::spawn(async move {
                let service = service_fn(|req| {
                    let authority = authority.clone();
                    async move {
                        let res = if req.headers().get(header::HOST).is_none_or(|host| host != authority.as_str()) {
                            response(StatusCode::FORBIDDEN, "Invalid Host")
                        } else if let Some(port) = port {
                            proxy(req, port).await.unwrap_or_else(|_| {
                                response(
                                    StatusCode::BAD_GATEWAY,
                                    "Desktop connection ended. Close and reopen this window to reconnect.",
                                )
                            })
                        } else {
                            demo(req.uri().path())
                        };
                        Ok::<_, std::convert::Infallible>(res)
                    }
                });
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(TokioIo::new(socket), service)
                    .with_upgrades()
                    .await;
            });
        }
    });
    Ok(url)
}

async fn proxy(mut req: Request<Incoming>, port: u16) -> Result<Response<Body>, BodyError> {
    let module = req.uri().path() == "/app.js";
    let incoming_upgrade = req.headers().contains_key(header::UPGRADE).then(|| hyper::upgrade::on(&mut req));
    if module {
        req.headers_mut().remove(header::ACCEPT_ENCODING);
        req.headers_mut().remove(header::IF_NONE_MATCH);
        req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    }
    let socket =
        tokio::time::timeout(Duration::from_secs(10), TcpStream::connect((Ipv4Addr::LOCALHOST, port))).await??;
    let (mut send, connection) = hyper::client::conn::http1::handshake(TokioIo::new(socket)).await?;
    tokio::spawn(async move {
        let _ = connection.with_upgrades().await;
    });
    let mut reply = tokio::time::timeout(WEB_READ_DEADLINE, send.send_request(req)).await??;
    if reply.status() == StatusCode::SWITCHING_PROTOCOLS
        && let Some(incoming) = incoming_upgrade
    {
        let outgoing = hyper::upgrade::on(&mut reply);
        tokio::spawn(async {
            if let Ok((left, right)) = tokio::try_join!(incoming, outgoing) {
                let _ = tokio::io::copy_bidirectional(&mut TokioIo::new(left), &mut TokioIo::new(right)).await;
            }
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
        "window.ipc.postMessage(JSON.stringify({kind, value}))",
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
        use tokio_tungstenite::tungstenite::{Message, handshake::server::Request};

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
                let url = listen(Some(port)).await.unwrap().replacen("http:", "ws:", 1);
                let uri = url::Url::parse(&url).unwrap();
                let stream = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, uri.port().unwrap())).await.unwrap();
                let (mut ws, _) = tokio_tungstenite::client_async(format!("{url}/websockify"), stream).await.unwrap();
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

            let url = listen(Some(port)).await.unwrap();
            let http = reqwest::ClientBuilder::new().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
            let blocked = http.get(&url).header(header::HOST, "unrelated.test").send().await.unwrap();
            assert_eq!(blocked.status(), StatusCode::FORBIDDEN);
            let res = http.get(format!("{url}/app.js")).header(header::ACCEPT_ENCODING, "gzip").send().await.unwrap();
            assert_eq!(res.status(), StatusCode::OK);
            assert_eq!(res.headers()[header::CACHE_CONTROL], "no-store");
            assert!(!res.headers().contains_key(header::ETAG));
            let script = res.text().await.unwrap();
            assert!(script.starts_with("const state = {};"));
            assert!(script.contains("window.ipc.postMessage(JSON.stringify({kind, value}))"));
            upstream.abort();
        });
    }
}
