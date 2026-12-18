//! A Discobox server reached over iroh, as `pkg/endpoint/iroh_transport.go` reaches one: dial
//! with a fresh per-process key, present a day's certificate from the enrolled key on the first
//! stream, then carry one HTTP/1.1 connection per bidirectional stream.

use super::peerid::{PeerId, peer_certificate};
use crate::client::{ClientError, ErrorKind};
use iroh::endpoint::{Builder, Connection, ConnectionError, RecvStream, SendStream, presets};
use iroh::{EndpointAddr, PublicKey, RelayMode, RelayUrl, SecretKey, TransportAddr};
use std::net::SocketAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The ALPN for a client presenting a peer certificate; the server serves it beside the plain one.
pub const ALPN_CERT: &[u8] = b"discobox/http/1+cert";
const DIAL_TIMEOUT: Duration = Duration::from_secs(30);
const CERT_TIMEOUT: Duration = Duration::from_secs(3);
const STREAM_TIMEOUT: Duration = Duration::from_secs(15);
/// The application close code a server refuses a peer with, its reason in the close frame.
const REFUSED: u32 = 1;

/// How the peer is found: n0's relays and discovery by default, custom relays (which must match
/// the server's), or direct connections only, to the `?addr=` hints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IrohOptions {
    pub relays: Vec<String>,
    pub direct_only: bool,
    /// The enrolled key's 32-byte seed. None loads the key from the OS secure store.
    pub identity: Option<[u8; 32]>,
}

pub struct IrohPeer {
    server: PeerId,
    addrs: Vec<SocketAddr>,
    options: IrohOptions,
    issuer: ed25519_dalek::SigningKey,
    link: tokio::sync::Mutex<Link>,
}

#[derive(Default)]
struct Link {
    endpoint: Option<iroh::Endpoint>,
    connection: Option<Connection>,
}

/// A bidirectional stream as one byte pipe.
pub type Stream = tokio::io::Join<RecvStream, SendStream>;

impl IrohPeer {
    pub fn new(server: PeerId, addrs: Vec<SocketAddr>, options: IrohOptions) -> Result<IrohPeer, ClientError> {
        if options.direct_only && addrs.is_empty() {
            return Err(ClientError::new("Direct connections need at least one ?addr=IP:port in the address"));
        }
        for r in &options.relays {
            validate_relay(r)?;
        }
        let started = std::time::Instant::now();
        let issuer = match options.identity {
            Some(seed) => ed25519_dalek::SigningKey::from_bytes(&seed),
            None => super::identity::load().map_err(|e| ClientError::new(e.message).step(e.step))?,
        };
        crate::client::timed::took(&format!("iroh {}: identity read", server.display()), started);
        Ok(IrohPeer { server, addrs, options, issuer, link: Default::default() })
    }

    async fn bind_endpoint(&self) -> Result<iroh::Endpoint, ClientError> {
        let relays: Vec<RelayUrl> = self.options.relays.iter().filter_map(|r| r.parse().ok()).collect();
        let builder = if self.options.direct_only {
            Builder::new(presets::Minimal)
        } else if relays.is_empty() {
            Builder::new(presets::N0)
        } else {
            Builder::new(presets::N0).relay_mode(RelayMode::custom(relays))
        };
        // A fresh transport key per process: a relay keeps one connection per key, so two
        // processes sharing the enrolled key would evict each other.
        // Relays and discovery are HTTPS: behind a proxy-only network they go through it, and
        // trust the roots $SSL_CERT_FILE adds (a proxy that re-signs, as a discobox's does).
        builder
            .proxy_from_env()
            .ca_tls_config(iroh::tls::CaTlsConfig::embedded().with_extra_roots(extra_roots()))
            .secret_key(SecretKey::generate())
            .bind()
            .await
            .map_err(|e| {
                ClientError::new(format!("Couldn’t open a network socket for iroh: {e}")).kind(ErrorKind::Transport)
            })
    }

    /// Drop the old path without reloading the enrolled key or changing its peer ID.
    pub async fn retire(&self) {
        let old = std::mem::take(&mut *self.link.lock().await);
        if let Some(connection) = old.connection {
            connection.close(0u32.into(), b"reconnecting");
        }
        if let Some(endpoint) = old.endpoint {
            tokio::spawn(async move { endpoint.close().await });
        }
    }

    /// The shared connection, dialing (once, for every waiting caller) when there is none.
    async fn connection(&self) -> Result<Connection, ClientError> {
        let mut link = self.link.lock().await;
        if let Some(c) = link.connection.as_ref().filter(|c| c.close_reason().is_none()) {
            return Ok(c.clone());
        }
        let started = std::time::Instant::now();
        let who = self.server.display();
        if link.endpoint.is_none() {
            link.endpoint = Some(self.bind_endpoint().await?);
            crate::client::timed::took(&format!("iroh {who}: endpoint bound"), started);
        }
        let started = std::time::Instant::now();
        let ep = link.endpoint.as_ref().expect("endpoint was bound above");
        let server = PublicKey::from_bytes(&self.server.0)
            .map_err(|e| ClientError::new(format!("{}: {e}", self.server.display())))?;
        let addr = EndpointAddr::from_parts(server, self.addrs.iter().map(|a| TransportAddr::Ip(*a)));
        let conn = match tokio::time::timeout(DIAL_TIMEOUT, ep.connect(addr, ALPN_CERT)).await {
            Ok(Ok(c)) => c,
            Ok(Err(e)) => return Err(unreachable(&self.server, &e.to_string())),
            Err(_) => return Err(unreachable(&self.server, "no answer within 30 seconds")),
        };
        crate::client::timed::took(&format!("iroh {who}: dialled"), started);
        let started = std::time::Instant::now();
        // The certificate rides the first stream, finished before any HTTP stream opens.
        let cert = peer_certificate(&self.issuer, ep.id().as_bytes(), unix_now());
        let sent = tokio::time::timeout(CERT_TIMEOUT, async {
            let (mut send, mut recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
            send.write_all(&cert).await.map_err(|e| e.to_string())?;
            send.finish().map_err(|e| e.to_string())?;
            let _ = recv.stop(0u32.into());
            Ok::<_, String>(())
        })
        .await;
        match sent {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(self.refusal(&conn).unwrap_or_else(|| unreachable(&self.server, &e))),
            Err(_) => return Err(unreachable(&self.server, "the certificate wasn’t taken within 3 seconds")),
        }
        crate::client::timed::took(&format!("iroh {who}: certificate taken"), started);
        link.connection = Some(conn.clone());
        Ok(conn)
    }

    async fn forget(&self, conn: &Connection) {
        let mut link = self.link.lock().await;
        if link.connection.as_ref().is_some_and(|c| c.stable_id() == conn.stable_id()) {
            link.connection = None;
        }
    }

    /// A fresh stream for one HTTP connection. A lost or stuck connection is redialed once.
    pub async fn open_stream(&self) -> Result<Stream, ClientError> {
        let mut last = None;
        for _ in 0..2 {
            let conn = self.connection().await?;
            match tokio::time::timeout(STREAM_TIMEOUT, conn.open_bi()).await {
                Ok(Ok((send, recv))) => return Ok(tokio::io::join(recv, send)),
                Ok(Err(e)) => {
                    if let Some(refused) = self.refusal(&conn) {
                        self.forget(&conn).await;
                        return Err(refused);
                    }
                    last = Some(e.to_string());
                }
                Err(_) => last = Some("no stream within 15 seconds".into()),
            }
            self.forget(&conn).await;
        }
        Err(unreachable(&self.server, last.as_deref().unwrap_or("the connection was lost")))
    }

    /// Prefer the server's own refusal, which can land on the first read, to a broken pipe.
    pub fn explain(&self, error: ClientError) -> ClientError {
        let refused = self.link.try_lock().ok().and_then(|link| link.connection.as_ref().and_then(|c| self.refusal(c)));
        refused.unwrap_or(error)
    }

    fn refusal(&self, conn: &Connection) -> Option<ClientError> {
        let ConnectionError::ApplicationClosed(close) = conn.close_reason()? else { return None };
        if close.error_code.into_inner() != REFUSED as u64 {
            return None;
        }
        let reason = String::from_utf8_lossy(&close.reason).to_string();
        let lower = reason.to_lowercase();
        if lower.contains("not authorized") || lower.contains("not enrolled") || lower.contains("peer revoked") {
            let me = PeerId(self.issuer.verifying_key().to_bytes()).display();
            return Some(ClientError {
                message: format!(
                    "{reason}. On that computer, run: discobox admin peer add {me} --name \"<this computer>\""
                ),
                kind: ErrorKind::Unauthorized,
                http_status: Some(403),
                step: Some(super::diagnosis::Step::Enrollment),
            });
        }
        Some(ClientError::new(format!("The server refused this connection: {reason}")).kind(ErrorKind::Transport))
    }
}

/// The certificates `$SSL_CERT_FILE` names, if any: added to the roots iroh trusts.
fn extra_roots() -> Vec<rustls::pki_types::CertificateDer<'static>> {
    use rustls::pki_types::pem::PemObject;
    let Some(path) = std::env::var_os("SSL_CERT_FILE") else { return Vec::new() };
    match rustls::pki_types::CertificateDer::pem_file_iter(&path) {
        Ok(certs) => certs.filter_map(Result::ok).collect(),
        Err(_) => Vec::new(),
    }
}

fn unreachable(server: &PeerId, why: &str) -> ClientError {
    ClientError::new(format!("Couldn’t reach {} over iroh: {why}", server.short())).kind(ErrorKind::Transport)
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Relays are HTTPS URLs with no credentials, query or fragment (the companion's rule).
pub fn validate_relay(raw: &str) -> Result<(), ClientError> {
    let url = url::Url::parse(raw.trim()).map_err(|e| ClientError::new(format!("relay {raw:?}: {e}")))?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(ClientError::new(format!("relay {raw:?} must be a plain https:// URL")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retiring_an_iroh_path_replaces_its_transport_key_and_keeps_its_enrollment() {
        super::super::transport::runtime().block_on(async {
            let enrolled = [2; 32];
            let peer = IrohPeer::new(
                PeerId(ed25519_dalek::SigningKey::from_bytes(&[1; 32]).verifying_key().to_bytes()),
                vec!["127.0.0.1:1".parse().unwrap()],
                IrohOptions { direct_only: true, identity: Some(enrolled), ..Default::default() },
            )
            .unwrap();
            let endpoint = peer.bind_endpoint().await.unwrap();
            let first_id = endpoint.id();
            peer.link.lock().await.endpoint = Some(endpoint);
            peer.retire().await;
            assert!(peer.link.lock().await.endpoint.is_none());
            let endpoint = peer.bind_endpoint().await.unwrap();
            assert_ne!(endpoint.id(), first_id);
            assert_eq!(peer.issuer.to_bytes(), enrolled);
            endpoint.close().await;
        });
    }
}
