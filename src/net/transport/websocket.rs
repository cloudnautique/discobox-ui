//! The HTTP/1.1 upgrade uses the same endpoint and trust settings as REST.

use super::{LOCAL_HOST, Route, Transport, error_chain, transport_error};
use crate::client::{ClientError, ErrorKind};
use hyper::header;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Error;
use tokio_tungstenite::tungstenite::handshake::{client::generate_key, derive_accept_key};
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};

pub trait SocketIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> SocketIo for T {}

pub type WebSocket = WebSocketStream<Box<dyn SocketIo>>;

fn config() -> WebSocketConfig {
    WebSocketConfig::default().max_message_size(Some(20 << 20)).max_frame_size(Some(20 << 20))
}

impl Transport {
    pub async fn websocket(&self, path: &str) -> Result<WebSocket, ClientError> {
        match self.route().await? {
            Route::Http { base, upgrade, .. } => http_upgrade(upgrade, &format!("{base}{path}")).await,
            Route::Unix(socket) => {
                #[cfg(unix)]
                {
                    let stream = tokio::net::UnixStream::connect(socket)
                        .await
                        .map_err(|e| transport_error(format!("Couldn’t reach {}: {e}", socket.display())))?;
                    local_upgrade(stream, path).await
                }
                #[cfg(not(unix))]
                Err(ClientError::new(format!("unix sockets aren’t available here ({})", socket.display())))
            }
            Route::Npipe(pipe) => {
                #[cfg(windows)]
                {
                    let stream = tokio::net::windows::named_pipe::ClientOptions::new()
                        .open(pipe)
                        .map_err(|e| transport_error(format!("Couldn’t reach {pipe}: {e}")))?;
                    local_upgrade(stream, path).await
                }
                #[cfg(not(windows))]
                Err(ClientError::new(format!("named pipes exist only on Windows ({pipe})")))
            }
            Route::Iroh(peer) => local_upgrade(peer.open_stream().await?, path).await.map_err(|e| peer.explain(e)),
        }
    }
}

async fn local_upgrade(stream: impl SocketIo + 'static, path: &str) -> Result<WebSocket, ClientError> {
    tokio_tungstenite::client_async_with_config(
        format!("ws://{LOCAL_HOST}{path}"),
        Box::new(stream) as Box<dyn SocketIo>,
        Some(config()),
    )
    .await
    .map(|(socket, _)| socket)
    .map_err(|e| match e {
        Error::Http(response) => rejected(response.status().as_u16(), response.body().as_deref().unwrap_or_default()),
        other => transport_error(format!("Terminal websocket: {other}")),
    })
}

async fn http_upgrade(client: &reqwest::Client, url: &str) -> Result<WebSocket, ClientError> {
    let key = generate_key();
    let response = client
        .get(url)
        .version(reqwest::Version::HTTP_11)
        .header(header::CONNECTION, "Upgrade")
        .header(header::UPGRADE, "websocket")
        .header(header::SEC_WEBSOCKET_VERSION, "13")
        .header(header::SEC_WEBSOCKET_KEY, &key)
        .send()
        .await
        .map_err(|e| {
            let text = error_chain(&e);
            let kind = if text.contains("certificate") || text.contains("UnknownIssuer") {
                ErrorKind::Certificate
            } else {
                ErrorKind::Transport
            };
            ClientError::new(format!("Terminal websocket: {text}")).kind(kind)
        })?;
    let status = response.status().as_u16();
    if status != 101 {
        let mut response = response;
        // A rejection is a small JSON envelope. Do not buffer an arbitrary HTTP response.
        let body = response.chunk().await.ok().flatten().unwrap_or_default();
        return Err(rejected(status, &body[..body.len().min(4096)]));
    }

    let headers = response.headers();
    let contains = |header: header::HeaderName, token: &str| {
        headers
            .get_all(header)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .any(|value| value.split(',').any(|part| part.trim().eq_ignore_ascii_case(token)))
    };
    if !contains(header::CONNECTION, "upgrade")
        || !contains(header::UPGRADE, "websocket")
        || !headers
            .get(header::SEC_WEBSOCKET_ACCEPT)
            .is_some_and(|accept| accept == derive_accept_key(key.as_bytes()).as_str())
        || headers.contains_key(header::SEC_WEBSOCKET_PROTOCOL)
        || headers.contains_key(header::SEC_WEBSOCKET_EXTENSIONS)
    {
        return Err(ClientError::new("The server sent an invalid terminal websocket upgrade"));
    }
    let io = response.upgrade().await.map_err(|e| transport_error(format!("Terminal websocket: {e}")))?;
    Ok(WebSocketStream::from_raw_socket(Box::new(io) as Box<dyn SocketIo>, Role::Client, Some(config())).await)
}

fn rejected(status: u16, body: &[u8]) -> ClientError {
    ClientError::answered(status, body, || format!("The terminal websocket answered {status}")).retry_server_errors()
}

/// Over HTTPS the server (or a proxy in front of it) offers HTTP/2 first, and reqwest's `http2`
/// is on through iroh's resolver: the upgrade must still go out as HTTP/1.1, or its
/// `Connection: Upgrade` is dropped and the server answers 426.
#[cfg(test)]
mod http1 {
    use super::*;
    use rustls::pki_types::pem::PemObject;
    use std::sync::Arc;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    /// A self-signed certificate for 127.0.0.1, made for this test alone.
    const CERT: &str = "-----BEGIN CERTIFICATE-----\nMIIBjjCCATOgAwIBAgIUfVO8x/yWpdTb+DHFm//O9i7jKdYwCgYIKoZIzj0EAwIw\nFDESMBAGA1UEAwwJMTI3LjAuMC4xMCAXDTI2MTIxODIwMjc1MloYDzIxMjYxMTI0\nMjAyNzUyWjAUMRIwEAYDVQQDDAkxMjcuMC4wLjEwWTATBgcqhkjOPQIBBggqhkjO\nPQMBBwNCAAQ7KjQIShwei0y1MTXjNsMwlPVyW2s48mCY4OiUQOUGNQtVFnGXz5Sn\n5K0iGIfPSeLnBQm8jo//0XpGuzmG+/bno2EwXzAdBgNVHQ4EFgQUK62+uwg3Q0vu\n6TeWAxY8XCZeLwAwHwYDVR0jBBgwFoAUK62+uwg3Q0vu6TeWAxY8XCZeLwAwDwYD\nVR0RBAgwBocEfwAAATAMBgNVHRMBAf8EAjAAMAoGCCqGSM49BAMCA0kAMEYCIQD8\n0Dx4Fu6NswrY+y0u8BS40S8i2JS2nm6wUu+lukTtZAIhALgVdJifdSG/qMXL6haz\nYu7XAb4U7DH0NQnTiPnXQXVZ\n-----END CERTIFICATE-----";
    const KEY: &str = "-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQg0dn+bORs+WEqDdK7\njU4OltYSpfIQGC5m8J41ZuKEt3qhRANCAAQ7KjQIShwei0y1MTXjNsMwlPVyW2s4\n8mCY4OiUQOUGNQtVFnGXz5Sn5K0iGIfPSeLnBQm8jo//0XpGuzmG+/bn\n-----END PRIVATE KEY-----";

    #[test]
    fn a_terminal_upgrade_over_https_stays_on_http_1_1_when_http_2_is_offered() {
        super::super::runtime().block_on(async {
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let cert = rustls::pki_types::CertificateDer::from_pem_slice(CERT.as_bytes()).unwrap();
            let key = rustls::pki_types::PrivateKeyDer::from_pem_slice(KEY.as_bytes()).unwrap();
            let mut config = rustls::ServerConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .unwrap()
                .with_no_client_auth()
                .with_single_cert(vec![cert], key)
                .unwrap();
            config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
            let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base = format!("https://{}", listener.local_addr().unwrap());
            let server = tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let tls = acceptor.accept(stream).await.unwrap();
                let alpn = tls.get_ref().1.alpn_protocol().map(<[u8]>::to_vec);
                assert_eq!(alpn.as_deref(), Some(&b"http/1.1"[..]), "the upgrade offered HTTP/2");
                let mut tls = BufReader::new(tls);
                let (mut key, mut upgrade, mut line) = (String::new(), false, String::new());
                while tls.read_line(&mut line).await.unwrap() > 2 {
                    let lower = line.to_ascii_lowercase();
                    if let Some(value) = lower.strip_prefix("sec-websocket-key:") {
                        key = line[line.len() - value.len()..].trim().to_owned();
                    }
                    upgrade |= lower.starts_with("connection:") && lower.contains("upgrade");
                    line.clear();
                }
                assert!(upgrade, "Connection: Upgrade reached the server");
                let accept = derive_accept_key(key.as_bytes());
                let reply = format!(
                    "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                );
                tls.get_mut().write_all(reply.as_bytes()).await.unwrap();
                tls.get_mut().flush().await.unwrap();
            });
            let root = reqwest::Certificate::from_pem(CERT.as_bytes()).unwrap();
            let client = super::super::http_client(&base, true).tls_certs_only([root]).build().unwrap();
            let socket = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                http_upgrade(&client, &format!("{base}/projects/p/sandboxes/b/agent/execs/e/attach")),
            )
            .await
            .expect("the upgrade answered");
            server.await.unwrap();
            socket.expect("the terminal websocket opened");
        });
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio::net::UnixStream;
    use tokio_tungstenite::tungstenite::Message;

    #[tokio::test]
    async fn local_upgrade_uses_the_logical_host_and_passes_binary_messages() {
        let (client, server) = UnixStream::pair().unwrap();
        let server = async {
            let mut socket = tokio_tungstenite::accept_hdr_async(
                server,
                |request: &tokio_tungstenite::tungstenite::handshake::server::Request, response| {
                    assert_eq!(request.headers()[header::HOST], LOCAL_HOST);
                    assert_eq!(request.uri(), "/attach?replay=true");
                    Ok(response)
                },
            )
            .await
            .unwrap();
            socket.send(Message::Binary(bytes::Bytes::from_static(b"output"))).await.unwrap();
        };
        let client = async {
            let mut socket = local_upgrade(client, "/attach?replay=true").await.unwrap();
            assert_eq!(socket.next().await.unwrap().unwrap(), Message::Binary(bytes::Bytes::from_static(b"output")));
        };
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            tokio::join!(server, client);
        })
        .await
        .unwrap();
    }
}
