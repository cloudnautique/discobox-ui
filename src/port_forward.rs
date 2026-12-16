//! Loopback listeners and the sandbox-agent's direct byte-pipe protocol.

use crate::client::{ClientError, Result, SharedClient};
use crate::features::services::ReportedPort;
use crate::net::transport::{WebSocket, runtime};
use bytes::{Buf, BufMut, Bytes, BytesMut};
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::mpsc;
use tokio::task::{JoinHandle, JoinSet};
use tokio_tungstenite::tungstenite::Message;
use tokio_util::sync::CancellationToken;

const MAX_FRAME: usize = 16 << 20;
const INPUT: u8 = 0;
const STDOUT: u8 = 1;
const ERROR: u8 = 5;
const CLOSE_INPUT: u8 = 7;
const CLOSE_OUTPUT: u8 = 13;

pub struct Listener(JoinHandle<()>);

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[derive(Clone)]
pub struct Destination {
    pub client: SharedClient,
    pub project: String,
    pub sandbox: String,
    pub port: ReportedPort,
    pub available: Arc<AtomicBool>,
    pub on_error: Arc<dyn Fn(String) + Send + Sync>,
}

impl Destination {
    async fn dial(&self) -> Option<WebSocket> {
        if !self.available.load(Ordering::Relaxed) {
            return None;
        }
        match self.client.port_tunnel(&self.project, &self.sandbox, &self.port).await {
            Ok(tunnel) => Some(tunnel),
            Err(error) => {
                (self.on_error)(format!("Couldn’t connect to task port {}: {error}", self.port.port));
                None
            }
        }
    }

    pub fn listen(self) -> io::Result<(u16, Listener)> {
        let rt = runtime();
        let _guard = rt.enter();
        let desktop = self.port.is_desktop();
        let http = self.port.protocol() == "http";
        if desktop && !http {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Desktop requires a guarded HTTP forward"));
        }
        let addr = (Ipv4Addr::LOCALHOST, if desktop { 0 } else { self.port.port });
        let fallback = (Ipv4Addr::LOCALHOST, 0);
        if self.port.is_udp() {
            let socket = std::net::UdpSocket::bind(addr).or_else(|_| std::net::UdpSocket::bind(fallback))?;
            socket.set_nonblocking(true)?;
            let local = socket.local_addr()?.port();
            let socket = UdpSocket::from_std(socket)?;
            Ok((local, Listener(rt.spawn(serve_udp(socket, self)))))
        } else {
            let listener = std::net::TcpListener::bind(addr).or_else(|_| std::net::TcpListener::bind(fallback))?;
            let listener = if desktop && listener.local_addr()?.port() == self.port.port {
                // Keep this socket open while rebinding so a known box port never becomes the desktop proxy.
                std::net::TcpListener::bind(fallback)?
            } else {
                listener
            };
            listener.set_nonblocking(true)?;
            let local = listener.local_addr()?.port();
            let listener = TcpListener::from_std(listener)?;
            let task = if http {
                rt.spawn(crate::desktop::proxy::forward(listener, self))
            } else {
                rt.spawn(serve_tcp(listener, self))
            };
            Ok((local, Listener(task)))
        }
    }

    /// Give the HTTP proxy a direct byte stream without exposing a raw loopback listener.
    pub async fn connect_http(&self, lifetime: CancellationToken) -> io::Result<DuplexStream> {
        let tunnel = self.dial().await.ok_or_else(|| io::Error::other("The task port is unavailable"))?;
        let (proxy, relay) = tokio::io::duplex(64 * 1024);
        tokio::spawn(async move {
            lifetime.run_until_cancelled(relay_tcp(relay, tunnel)).await;
        });
        Ok(proxy)
    }
}

async fn serve_tcp(listener: TcpListener, destination: Destination) {
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            _ = connections.join_next(), if !connections.is_empty() => {}
            accepted = listener.accept(), if connections.len() < 128 => {
                let Ok((stream, _)) = accepted else { break };
                let destination = destination.clone();
                connections.spawn(async move {
                    if let Some(tunnel) = destination.dial().await {
                        let _ = relay_tcp(stream, tunnel).await;
                    }
                });
            }
        }
    }
}

async fn relay_tcp(stream: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin, ws: WebSocket) -> Result<()> {
    let (mut ws_write, mut ws_read) = ws.split();
    let (mut read, mut write) = tokio::io::split(stream);
    let send = async {
        let mut buffer = [0; 32 * 1024];
        loop {
            let n = read.read(&mut buffer).await.map_err(relay_error)?;
            if n == 0 {
                ws_write.send(frame(CLOSE_INPUT, &[])).await.map_err(relay_error)?;
                return Ok(());
            }
            ws_write.send(frame(INPUT, &buffer[..n])).await.map_err(relay_error)?;
        }
    };
    let receive = async {
        let mut decoder = Frames::default();
        while let Some(message) = ws_read.next().await {
            decoder.push(message.map_err(relay_error)?);
            while let Some((kind, payload)) = decoder.next()? {
                match kind {
                    STDOUT => write.write_all(&payload).await.map_err(relay_error)?,
                    CLOSE_OUTPUT => return write.shutdown().await.map_err(relay_error),
                    ERROR => return Err(relay_error(String::from_utf8_lossy(&payload))),
                    _ => {}
                }
            }
        }
        Err(relay_error("the tunnel closed"))
    };
    tokio::try_join!(send, receive)?;
    Ok(())
}

async fn serve_udp(socket: UdpSocket, destination: Destination) {
    let socket = Arc::new(socket);
    let mut peers = HashMap::<SocketAddr, mpsc::Sender<Bytes>>::new();
    let mut flows = JoinSet::new();
    let mut buffer = vec![0; 65536];
    loop {
        tokio::select! {
            _ = flows.join_next(), if !flows.is_empty() => {
                peers.retain(|_, tx| !tx.is_closed());
            }
            packet = socket.recv_from(&mut buffer) => {
                let Ok((n, source)) = packet else { break };
                if let Some(tx) = peers.get(&source).filter(|tx| !tx.is_closed()) {
                    let _ = tx.try_send(Bytes::copy_from_slice(&buffer[..n]));
                } else if flows.len() < 128 {
                    let (tx, rx) = mpsc::channel(16);
                    let _ = tx.try_send(Bytes::copy_from_slice(&buffer[..n]));
                    peers.insert(source, tx);
                    let (socket, destination) = (socket.clone(), destination.clone());
                    flows.spawn(async move {
                        if let Some(tunnel) = destination.dial().await {
                            let _ = relay_udp(socket, source, rx, tunnel).await;
                        }
                    });
                }
            }
        }
    }
}

async fn relay_udp(
    socket: Arc<UdpSocket>,
    source: SocketAddr,
    mut packets: mpsc::Receiver<Bytes>,
    mut ws: WebSocket,
) -> Result<()> {
    let mut decoder = Frames::default();
    loop {
        tokio::select! {
            packet = packets.recv() => match packet {
                Some(packet) => ws.send(frame(INPUT, &packet)).await.map_err(relay_error)?,
                None => break,
            },
            message = ws.next() => {
                let Some(message) = message else { break };
                decoder.push(message.map_err(relay_error)?);
                while let Some((kind, payload)) = decoder.next()? {
                    match kind {
                        STDOUT => { socket.send_to(&payload, source).await.map_err(relay_error)?; }
                        CLOSE_OUTPUT => return Ok(()),
                        ERROR => return Err(relay_error(String::from_utf8_lossy(&payload))),
                        _ => {}
                    }
                }
            }
            _ = tokio::time::sleep(Duration::from_secs(60)) => break,
        }
    }
    Ok(())
}

fn frame(kind: u8, data: &[u8]) -> Message {
    let mut payload = BytesMut::with_capacity(5 + data.len());
    payload.put_u8(kind);
    payload.put_u32(data.len() as u32);
    payload.extend_from_slice(data);
    Message::binary(payload.freeze())
}

#[derive(Default)]
struct Frames(BytesMut);

impl Frames {
    fn push(&mut self, message: Message) {
        if message.is_binary() {
            self.0.extend_from_slice(&message.into_data());
        }
    }

    fn next(&mut self) -> Result<Option<(u8, Bytes)>> {
        let [kind, a, b, c, d, ..] = self.0.as_ref() else { return Ok(None) };
        let (kind, len) = (*kind, u32::from_be_bytes([*a, *b, *c, *d]) as usize);
        if len > MAX_FRAME {
            return Err(relay_error("the tunnel frame exceeds 16 MiB"));
        }
        if self.0.len() < len + 5 {
            return Ok(None);
        }
        self.0.advance(5);
        Ok(Some((kind, self.0.split_to(len).freeze())))
    }
}

fn relay_error(error: impl std::fmt::Display) -> ClientError {
    ClientError::new(format!("Port forwarding: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpStream;

    #[test]
    fn http_forwards_allow_only_local_hosts_and_desktop_uses_a_different_port() {
        runtime().block_on(async {
            let http = reqwest::Client::builder().no_proxy().timeout(Duration::from_secs(5)).build().unwrap();
            for desktop in [false, true] {
                let reserved = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
                let remote = reserved.local_addr().unwrap().port();
                drop(reserved);
                let destination = Destination {
                    client: Arc::new(crate::client::DemoClient::default()),
                    project: "demo".into(),
                    sandbox: "demo-ui".into(),
                    port: serde_json::from_value(serde_json::json!({
                        "port": remote, "protocol": "http",
                        "serviceId": desktop.then_some("ai.discobox.desktop")
                    }))
                    .unwrap(),
                    available: Arc::new(AtomicBool::new(false)),
                    on_error: Arc::new(|_| panic!("a blocked or unavailable request must not dial the server")),
                };
                let (local, _listener) = destination.listen().unwrap();
                if desktop {
                    assert_ne!(local, remote);
                }
                let url = format!("http://127.0.0.1:{local}");
                let blocked = http.get(&url).header("Host", "unrelated.test").send().await.unwrap();
                assert_eq!(blocked.status(), reqwest::StatusCode::FORBIDDEN);
                let allowed = http.get(&url).send().await.unwrap();
                // The allowed request reached the proxy, but the demo destination is unavailable.
                assert_eq!(allowed.status(), reqwest::StatusCode::BAD_GATEWAY);
            }
        });
    }

    #[test]
    fn tcp_forward_uses_local_fallback_and_preserves_half_close() {
        use crate::client::ApiClient;
        use crate::net::{endpoint::Endpoint, iroh::IrohOptions};
        use tokio::io::{AsyncBufReadExt, BufReader};
        use tokio_tungstenite::tungstenite::handshake::server::Request;

        runtime().block_on(async {
            tokio::time::timeout(Duration::from_secs(5), async {
                let server = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
                let occupied = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
                let remote = occupied.local_addr().unwrap().port();
                let authority = server.local_addr().unwrap();
                let fixture = tokio::spawn(async move {
                    let (request, _) = server.accept().await.unwrap();
                    let mut request = BufReader::new(request);
                    let mut line = String::new();
                    request.read_line(&mut line).await.unwrap();
                    assert!(line.starts_with("GET /projects/demo/sandboxes/demo-ui "));
                    loop {
                        line.clear();
                        if request.read_line(&mut line).await.unwrap() == 0 || line == "\r\n" {
                            break;
                        }
                    }
                    let body = r#"{"id":"demo-ui","runtime":{"state":"ready","runtimeState":"running"}}"#;
                    request
                        .get_mut()
                        .write_all(
                            format!(
                                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            )
                            .as_bytes(),
                        )
                        .await
                        .unwrap();
                    drop(request);

                    let (socket, _) = server.accept().await.unwrap();
                    let mut ws = tokio_tungstenite::accept_hdr_async(socket, |request: &Request, response| {
                        assert_eq!(
                            request.uri().to_string(),
                            format!("/projects/demo/sandboxes/demo-ui/agent/tcp/attach?host=localhost&port={remote}")
                        );
                        Ok(response)
                    })
                    .await
                    .unwrap();
                    let mut decoder = Frames::default();
                    let mut received = Vec::new();
                    loop {
                        decoder.push(ws.next().await.unwrap().unwrap());
                        let Some((kind, bytes)) = decoder.next().unwrap() else { continue };
                        if kind == CLOSE_INPUT {
                            break;
                        }
                        assert_eq!(kind, INPUT);
                        received.extend_from_slice(&bytes);
                    }
                    assert_eq!(received, b"hello");
                    ws.send(frame(STDOUT, b"reply")).await.unwrap();
                    ws.send(frame(CLOSE_OUTPUT, &[])).await.unwrap();
                });

                let port = serde_json::from_value(serde_json::json!({"port":remote,"protocol":"tcp"})).unwrap();
                let destination = Destination {
                    client: Arc::new(ApiClient::new(
                        Endpoint::Http(format!("http://{authority}")),
                        IrohOptions::default(),
                    )),
                    project: "demo".into(),
                    sandbox: "demo-ui".into(),
                    port,
                    available: Arc::new(AtomicBool::new(true)),
                    on_error: Arc::new(|_| {}),
                };
                let (local, _listener) = destination.listen().unwrap();
                assert_ne!(local, remote);
                let mut tcp = TcpStream::connect((Ipv4Addr::LOCALHOST, local)).await.unwrap();
                tcp.write_all(b"hello").await.unwrap();
                tcp.shutdown().await.unwrap();
                let mut data = Vec::new();
                tcp.read_to_end(&mut data).await.unwrap();
                assert_eq!(data, b"reply");
                fixture.await.unwrap();
            })
            .await
            .unwrap();
        });
    }

    #[test]
    fn framing_preserves_split_and_empty_frames() {
        let mut frames = Frames::default();
        frames.push(Message::binary(Bytes::from_static(&[STDOUT, 0, 0])));
        assert!(frames.next().unwrap().is_none());
        frames.push(Message::binary(Bytes::from_static(&[0, 2, 42, 43, CLOSE_OUTPUT, 0, 0, 0, 0])));
        assert_eq!(frames.next().unwrap(), Some((STDOUT, Bytes::from_static(&[42, 43]))));
        assert_eq!(frames.next().unwrap(), Some((CLOSE_OUTPUT, Bytes::new())));
        assert!(frames.next().unwrap().is_none());
        assert_eq!(frame(INPUT, &[42]).into_data().as_ref(), &[0, 0, 0, 0, 1, 42]);
    }
}
