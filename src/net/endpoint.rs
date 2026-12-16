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
    if url.query() == Some("") {
        return Err("A peer address query must contain addr=IP:port".into());
    }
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
        let Some((scheme, rest)) = raw.split_once("://") else {
            return Err("Expected an address like unix://, https://host or discobox://d1-…".into());
        };
        let scheme = scheme.to_ascii_lowercase();
        if rest.contains('#') || rest.chars().any(char::is_control) {
            return Err("A server address cannot contain a fragment or control characters".into());
        }
        if rest.contains('?') && !matches!(scheme.as_str(), "discobox" | "iroh") {
            return Err("Only peer addresses can contain a query (addr=IP:port)".into());
        }
        // unix and npipe paths are not URLs a host parser accepts on every platform.
        if scheme == "unix" {
            let path = rest;
            if path.is_empty() {
                return match platform_default() {
                    e @ Endpoint::Unix(_) => Ok(e),
                    _ => Err("unix:// has no default on this computer; name a socket path".into()),
                };
            }
            let literal = PathBuf::from(path);
            // Validate the input before a file URL can interpret a relative path as an authority.
            if !path.starts_with('/') && !literal.is_absolute() {
                return Err("A unix socket address must contain an absolute path".into());
            }
            #[cfg(not(windows))]
            let decoded = url::Url::parse(&format!("file://{path}"))
                .ok()
                .and_then(|url| url.to_file_path().ok())
                .unwrap_or(literal);
            // A slash-rooted Unix path need not be a Windows file URL. In particular,
            // the URL crate can assert if it interprets a socket name as a bare drive.
            #[cfg(windows)]
            let decoded = {
                let path = percent_encoding::percent_decode_str(path)
                    .decode_utf8()
                    .map_err(|_| "A Windows socket path must be UTF-8")?;
                let path = path
                    .strip_prefix('/')
                    .filter(|drive| drive.as_bytes().get(1) == Some(&b':') && std::path::Path::new(drive).is_absolute())
                    .unwrap_or(&path);
                let native = PathBuf::from(path);
                if native.is_absolute() { PathBuf::from(path.replace('/', "\\")) } else { native }
            };
            return Ok(Endpoint::Unix(decoded));
        }
        if scheme == "npipe" {
            if rest.is_empty() {
                return match platform_default() {
                    e @ Endpoint::Npipe(_) => Ok(e),
                    _ => Err("npipe:// has no default on this computer; name a pipe".into()),
                };
            }
            let (host, path) = rest.split_once('/').map(|(h, p)| (h, format!("/{p}"))).unwrap_or((rest, String::new()));
            return Ok(Endpoint::Npipe(npipe_path(host, &path)));
        }
        let location = rest.split('?').next().unwrap_or(rest);
        let (authority, path) = location.split_once('/').unwrap_or((location, ""));
        if authority.contains('@') {
            return Err("A server address cannot contain user info".into());
        }
        if location.contains('\\') || (!matches!(scheme.as_str(), "http" | "https") && !path.is_empty()) {
            return Err("A server address has no path; a task link is discobox://server/box".into());
        }
        if authority.is_empty() {
            return Err("This address names no server".into());
        }
        let url = url::Url::parse(raw).map_err(|e| format!("Invalid server address: {e}"))?;
        match scheme.as_str() {
            "http" | "https" => Ok(Endpoint::Http(url.as_str().trim_end_matches('/').to_string())),
            "discobox+http" | "discobox+https" => {
                let scheme = &scheme[9..];
                let url = url::Url::parse(&format!("{scheme}://{authority}"))
                    .map_err(|e| format!("Invalid server address: {e}"))?;
                Ok(Endpoint::Http(url.origin().ascii_serialization()))
            }
            "discobox" | "iroh" => {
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
                    if url.query().is_some() {
                        return Err("addr= is for peer addresses".into());
                    }
                    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
                    return Ok(Endpoint::Http(format!("https://{}{port}", host.to_ascii_lowercase())));
                }
                let name = url::Host::parse(host).map_err(|e| format!("Invalid server name: {e}"))?;
                Ok(Endpoint::Named { name: name.to_string().trim_end_matches('.').to_ascii_lowercase(), addrs })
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
            Endpoint::Unix(p) => url::Url::from_file_path(p)
                .map(|url| {
                    let location = &url.as_str()["file://".len()..];
                    let root = if url.host_str().is_some() { "//" } else { "" };
                    format!("unix://{root}{location}")
                })
                .unwrap_or_else(|()| format!("unix://{}", p.display())),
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
            Endpoint::Http(u) => format!("http {}", fold_http(u)),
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

/// A URL with only its scheme and host folded to lower case: the path and query are case-sensitive
/// (`/Lab` and `/lab` are two servers behind one proxy), the host never is.
fn fold_http(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return url.to_owned() };
    let (authority, tail) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    format!("{}://{}{tail}", scheme.to_ascii_lowercase(), authority.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_http_servers_that_differ_only_in_the_path_case_are_two_servers() {
        let key = |u: &str| Endpoint::parse(u).unwrap().key();
        assert_ne!(key("https://proxy.example.com/Lab"), key("https://proxy.example.com/lab"));
        assert_eq!(key("HTTPS://Proxy.Example.com/Lab"), key("https://proxy.example.com/Lab"), "host case is folded");
    }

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
    fn rejects_credentials_and_components_that_are_not_server_addresses() {
        for raw in [
            "https://user:secret@example.test",
            "https://@example.test",
            "https://example.test?one=two",
            "https://example.test#",
            "https://user:secret@example.test/api",
            "https://example.test/api?one=two",
            "https://example.test/api#fragment",
            "discobox://example.test/api",
            "discobox+https://example.test/api",
            "https:///example.test",
            "discobox+https://user:secret@example.test",
            "discobox://user:secret@example.test",
            "discobox://example.test#section",
            "discobox://example.test?",
            "unix://relative",
            "unix://server",
            "unix://C:relative",
            "unix://localhost/relative",
            "unix:///tmp/server.sock?mode=1",
            "unix:///tmp/server.sock#fragment",
        ] {
            let error = Endpoint::parse(raw).unwrap_err();
            assert!(!error.contains("secret"), "{error}");
        }
        assert_eq!(Endpoint::parse("HTTPS://Example.TEST:443/").unwrap().address(), "https://example.test");
    }

    #[test]
    fn slash_rooted_socket_paths_remain_parseable_on_windows() {
        assert!(matches!(Endpoint::parse("unix:///C:"), Ok(Endpoint::Unix(_))));
        assert_eq!(
            Endpoint::parse("unix:///run/discobox%20socket.sock").unwrap(),
            Endpoint::Unix("/run/discobox socket.sock".into())
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_socket_paths_round_trip_without_using_file_url_decoding() {
        for raw in ["unix:///C:/discobox%20socket.sock", "unix:////server/share/discobox%20socket.sock"] {
            let socket = Endpoint::parse(raw).unwrap();
            assert!(matches!(&socket, Endpoint::Unix(path) if path.is_absolute()));
            assert_eq!(Endpoint::parse(&socket.address()).unwrap(), socket);
        }
    }

    #[test]
    fn http_server_addresses_keep_reverse_proxy_prefixes() {
        for (raw, expected) in [
            ("https://Example.TEST:443/Team/discobox/", "https://example.test/Team/discobox"),
            ("http://localhost:7080/prefix%20with%20spaces", "http://localhost:7080/prefix%20with%20spaces"),
        ] {
            let endpoint = Endpoint::parse(raw).unwrap();
            assert_eq!(endpoint.address(), expected);
            assert_eq!(Endpoint::parse(&endpoint.address()).unwrap(), endpoint);
        }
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
