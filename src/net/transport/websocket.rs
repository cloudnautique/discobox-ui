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
            Route::Http { base, client } => http_upgrade(client, &format!("{base}{path}")).await,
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
    let message = crate::client::server_error_message(body);
    let message = if message.is_empty() { format!("The terminal websocket answered {status}") } else { message };
    let kind = match status {
        401 | 403 => ErrorKind::Unauthorized,
        500..=599 => ErrorKind::Transport,
        _ => ErrorKind::Other,
    };
    ClientError { message, kind, http_status: Some(status), step: None }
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
