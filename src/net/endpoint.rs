//! Server addresses, as `pkg/endpoint` parses them: a local socket or pipe, an HTTP(S) URL, or
//! a peer reached over iroh (`discobox://d1-…`, optionally with `?addr=IP:port` hints).

use super::peerid::PeerId;
use std::net::SocketAddr;
use std::path::PathBuf;

/// Where a server is. `Named` is `discobox://<dns-name>`, which resolves through a
/// `_discobox.<name>` TXT record to a peer, or else to `https://<name>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Endpoint {
    Http(String),
    Unix(PathBuf),
    Npipe(String),
    Iroh { peer: PeerId, addrs: Vec<SocketAddr> },
    Named { name: String, addrs: Vec<SocketAddr> },
}

/// The env var that replaces the platform's default local endpoint.
pub const ADDRESS_ENV: &str = "DISCOBOX_SERVER_ADDRESS";

/// The local server's endpoint on this OS: `$DISCOBOX_SERVER_ADDRESS`, else the socket under
/// `$XDG_RUNTIME_DIR` (or `<temp>/discobox-<uid>`), or the `discobox` named pipe on Windows.
pub fn default_local() -> Result<(Endpoint, Option<String>), String> {
    if let Some(v) = std::env::var(ADDRESS_ENV).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        if v.eq_ignore_ascii_case("unix://") || v.eq_ignore_ascii_case("npipe://") {
            return Err(format!("{ADDRESS_ENV} must name a socket path"));
        }
        return Ok((Endpoint::parse(&v)?, Some(v)));
    }
    Ok((platform_default(), None))
}

#[cfg(windows)]
pub(crate) fn platform_default() -> Endpoint {
    Endpoint::Npipe(r"\\.\pipe\discobox".into())
}

#[cfg(unix)]
pub(crate) fn platform_default() -> Endpoint {
    let base =
        std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| {
            // SAFETY: getuid cannot fail.
            let uid = unsafe { libc_getuid() };
            std::env::temp_dir().join(format!("discobox-{uid}"))
        });
    Endpoint::Unix(base.join("discobox").join("server.sock"))
}

#[cfg(unix)]
unsafe extern "C" {
    #[link_name = "getuid"]
    fn libc_getuid() -> u32;
}

fn npipe_path(host: &str, path: &str) -> String {
    let joined = format!("{host}{path}").replace('/', "\\");
    let trimmed = joined.trim_start_matches('\\');
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with(".\\pipe\\") { format!("\\\\{trimmed}") } else { format!("\\\\.\\pipe\\{trimmed}") }
}

fn hints(url: &url::Url) -> Result<Vec<SocketAddr>, String> {
    let mut addrs = Vec::new();
    for (k, v) in url.query_pairs() {
        if k != "addr" {
            return Err(format!("{k:?} is not an address option; only addr=IP:port is"));
        }
        addrs.push(v.parse::<SocketAddr>().map_err(|_| format!("addr={v} is not an IP:port"))?);
    }
    Ok(addrs)
}

impl Endpoint {
    pub fn parse(raw: &str) -> Result<Endpoint, String> {
        let raw = raw.trim();
        if raw.is_empty() {
            return Err("an address is required".into());
        }
        let Some((scheme, _)) = raw.split_once("://") else {
            return Err(format!("{raw:?} is not an address; try unix://, https://host or discobox://d1-…"));
        };
        let scheme = scheme.to_ascii_lowercase();
        // unix and npipe paths are not URLs a host parser accepts on every platform.
        if scheme == "unix" {
            let path = &raw[7..];
            if path.is_empty() {
                return match platform_default() {
                    e @ Endpoint::Unix(_) => Ok(e),
                    _ => Err("unix:// has no default on this computer; name a socket path".into()),
                };
            }
            let path = path.split('?').next().unwrap_or(path);
            let decoded = url::Url::parse(&format!("file://{path}")).ok().and_then(|u| u.to_file_path().ok());
            return Ok(Endpoint::Unix(decoded.unwrap_or_else(|| PathBuf::from(path))));
        }
        if scheme == "npipe" {
            let rest = &raw[8..];
            if rest.is_empty() {
                return match platform_default() {
                    e @ Endpoint::Npipe(_) => Ok(e),
                    _ => Err("npipe:// has no default on this computer; name a pipe".into()),
                };
            }
            let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, String::new()));
            return Ok(Endpoint::Npipe(npipe_path(host, &path)));
        }
        let url = url::Url::parse(raw).map_err(|e| format!("{raw:?}: {e}"))?;
        match scheme.as_str() {
            "http" | "https" => {
                if url.host_str().unwrap_or("").is_empty() {
                    return Err(format!("{raw:?} names no host"));
                }
                Ok(Endpoint::Http(raw.trim_end_matches('/').to_string()))
            }
            "discobox+http" | "discobox+https" => {
                let host = url.host_str().filter(|h| !h.is_empty()).ok_or_else(|| format!("{raw:?} names no host"))?;
                if !url.path().trim_matches('/').is_empty() {
                    return Err("a server address has no path".into());
                }
                if url.query().is_some() {
                    return Err("addr= is for peer addresses, not HTTP ones".into());
                }
                let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
                Ok(Endpoint::Http(format!("{}://{}{port}", &scheme[9..], host.to_ascii_lowercase())))
            }
            "discobox" | "iroh" => {
                if !url.path().trim_matches('/').is_empty() {
                    return Err("a server address has no path; a box link is discobox://server/box".into());
                }
                let host = url.host_str().unwrap_or("");
                if host.is_empty() {
                    return Err("this address names no server".into());
                }
                let addrs = hints(&url)?;
                if host.to_ascii_lowercase().starts_with("d1-") || scheme == "iroh" {
                    return Ok(Endpoint::Iroh { peer: PeerId::parse(host)?, addrs });
                }
                if let Ok(peer) = PeerId::parse(host) {
                    return Ok(Endpoint::Iroh { peer, addrs });
                }
                // An IP or an explicit port is a plain HTTPS server.
                if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') || url.port().is_some() {
                    if !addrs.is_empty() {
                        return Err("addr= is for peer addresses".into());
                    }
                    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
                    return Ok(Endpoint::Http(format!("https://{}{port}", host.to_ascii_lowercase())));
                }
                Ok(Endpoint::Named { name: host.to_ascii_lowercase(), addrs })
            }
            other => Err(format!("{other}:// is not an address discobox speaks")),
        }
    }

    /// The canonical written form, round-tripping through `parse`.
    pub fn address(&self) -> String {
        let with_hints = |base: String, addrs: &[SocketAddr]| {
            if addrs.is_empty() {
                base
            } else {
                format!("{base}?{}", addrs.iter().map(|a| format!("addr={a}")).collect::<Vec<_>>().join("&"))
            }
        };
        match self {
            Endpoint::Http(u) => u.clone(),
            Endpoint::Unix(p) => format!("unix://{}", p.display()),
            Endpoint::Npipe(p) => format!("npipe://{}", p.trim_start_matches('\\').replace('\\', "/")),
            Endpoint::Iroh { peer, addrs } => with_hints(format!("discobox://{}", peer.display()), addrs),
            Endpoint::Named { name, addrs } => with_hints(format!("discobox://{name}"), addrs),
        }
    }

    /// The comparison key the CLI uses to tell two spellings of one server apart.
    pub fn key(&self) -> String {
        match self {
            Endpoint::Iroh { peer, .. } => format!("iroh {}", peer.key()),
            Endpoint::Named { name, .. } => format!("discobox {name}"),
            Endpoint::Http(u) => format!("http {}", u.to_ascii_lowercase()),
            Endpoint::Unix(p) => format!("unix {}", p.display()),
            Endpoint::Npipe(p) => format!("npipe {}", p.to_ascii_lowercase()),
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self, Endpoint::Unix(_) | Endpoint::Npipe(_))
    }

    pub fn is_remote_peer(&self) -> bool {
        matches!(self, Endpoint::Iroh { .. } | Endpoint::Named { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PEER: &str = "d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";

    #[test]
    fn parses_every_form() {
        assert_eq!(Endpoint::parse("https://example.com/").unwrap(), Endpoint::Http("https://example.com".into()));
        assert_eq!(Endpoint::parse("unix:///run/x.sock").unwrap(), Endpoint::Unix("/run/x.sock".into()));
        assert_eq!(Endpoint::parse("npipe:////./pipe/discobox").unwrap(), Endpoint::Npipe(r"\\.\pipe\discobox".into()));
        assert_eq!(Endpoint::parse("npipe://mine").unwrap(), Endpoint::Npipe(r"\\.\pipe\mine".into()));
        assert_eq!(
            Endpoint::parse("discobox+http://Box.Local:8080").unwrap(),
            Endpoint::Http("http://box.local:8080".into())
        );
        assert_eq!(
            Endpoint::parse("discobox://10.0.0.2:9443").unwrap(),
            Endpoint::Http("https://10.0.0.2:9443".into())
        );
        assert_eq!(
            Endpoint::parse("discobox://example.com").unwrap(),
            Endpoint::Named { name: "example.com".into(), addrs: vec![] }
        );
        let e = Endpoint::parse(&format!("discobox://{PEER}?addr=192.0.2.1:4433")).unwrap();
        match &e {
            Endpoint::Iroh { peer, addrs } => {
                assert_eq!(peer.display(), PEER);
                assert_eq!(addrs, &vec!["192.0.2.1:4433".parse().unwrap()]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(Endpoint::parse(&e.address()).unwrap(), e);
    }

    #[test]
    fn refuses_what_discobox_refuses() {
        assert!(Endpoint::parse("").is_err());
        assert!(Endpoint::parse("ftp://x").is_err());
        assert!(Endpoint::parse(&format!("discobox://{PEER}/box")).is_err());
        assert!(Endpoint::parse(&format!("discobox://{PEER}?via=x")).is_err());
        assert!(Endpoint::parse("discobox://d1-nope").is_err());
        assert!(Endpoint::parse("discobox://10.0.0.2?addr=1.2.3.4:5").is_err());
    }
}
