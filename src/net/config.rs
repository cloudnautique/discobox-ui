//! The configuration the `discobox` CLI keeps, read and written the same way so this app and the
//! CLI share registered servers (`servers.json`) and the client file (`client.yaml`).

use super::endpoint::Endpoint;
use super::paths;
use super::peerid::PeerId;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

// ---- servers.json --------------------------------------------------------------------------

/// One server the CLI knows by name (`discobox admin remote add`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub address: String,
    /// The server's peer ID, dashed, when it was learned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
}

impl Server {
    /// A first-use pin is trust state, not a new connection to open at startup.
    pub fn is_dns_pin(&self) -> bool {
        self.id.is_some()
            && matches!(
                Endpoint::parse(&self.address),
                Ok(Endpoint::Named { name, .. }) if self.name == dns_pin_name(&name)
            )
    }
}

fn dns_pin_name(name: &str) -> String {
    let digest = format!("{:x}", Sha256::digest(name));
    format!("dns-pin-{}", &digest[..32])
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Servers {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary: Option<String>,
    #[serde(default)]
    pub servers: Vec<Server>,
}

pub fn servers_path() -> PathBuf {
    paths::config_dir().join("servers.json")
}

impl Servers {
    /// Read `servers.json`. A missing file is no servers; one that does not parse is an error,
    /// as it is to the CLI, rather than a list silently emptied.
    pub fn load_from(path: &Path) -> Result<Servers, String> {
        match std::fs::read(path) {
            Ok(data) if data.iter().all(u8::is_ascii_whitespace) => Ok(Servers::default()),
            Ok(data) => serde_json::from_slice(&data).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Servers::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn load() -> Result<Servers, String> {
        // A test never reads the person's `servers.json` (sec3:t5): hosts reach tests through
        // `hosts::inject_for_test`.
        if cfg!(test) {
            panic!("a test reached the real servers.json; inject the server configuration instead");
        }
        Servers::load_from(&servers_path())
    }

    /// Save under the CLI's lock file, so a concurrent `discobox admin remote` is not lost.
    #[cfg(test)]
    fn save_to(&self, path: &Path) -> Result<(), String> {
        let lock = path.with_extension("lock");
        let _guard = FileLock::acquire(&lock, std::time::Duration::from_secs(5))?;
        self.write(path)
    }

    fn write(&self, path: &Path) -> Result<(), String> {
        let mut data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        data.push(b'\n');
        paths::write_atomic(path, &data, true).map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn find(&self, endpoint: &Endpoint) -> Option<&Server> {
        let key = endpoint.key();
        self.servers.iter().find(|s| Endpoint::parse(&s.address).map(|e| e.key() == key).unwrap_or(false))
    }

    /// A name the CLI accepts: `[a-z0-9][a-z0-9._-]{0,62}`.
    pub fn valid_name(name: &str) -> bool {
        let b = name.as_bytes();
        !b.is_empty()
            && b.len() <= 63
            && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
            && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'_' | b'-'))
    }
}

/// Check the TXT result against all registrations for this DNS name. Hold the CLI lock
/// across the read and write so concurrent first uses agree on a single peer.
pub fn verify_named_peer(path: &Path, endpoint: &Endpoint, peer: Option<PeerId>) -> Result<(), String> {
    let Endpoint::Named { name, .. } = endpoint else { unreachable!("named endpoint required") };
    if peer.is_some()
        && let Some(dir) = path.parent()
    {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    // A missing directory cannot contain a pin. HTTPS fallback without a pin need not create it.
    if peer.is_none()
        && path
            .parent()
            .is_some_and(|dir| std::fs::metadata(dir).is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound))
    {
        return Ok(());
    }
    let lock = path.with_extension("lock");
    let _guard = FileLock::acquire(&lock, std::time::Duration::from_secs(5))?;
    let mut servers = Servers::load_from(path)?;
    let key = endpoint.key();
    let matching = |s: &Server| Endpoint::parse(&s.address).is_ok_and(|endpoint| endpoint.key() == key);
    let mut pinned = false;
    for server in servers.servers.iter().filter(|server| matching(server)) {
        if let Some(id) = &server.id {
            let pin_location = || format!("entry {:?} in {}", server.name, path.display());
            let expected = PeerId::parse(id)
                .map_err(|_| format!("The pinned peer ID for {name} is invalid ({})", pin_location()))?;
            if Some(expected) != peer {
                return Err(format!(
                    "The peer ID for {name} no longer matches its pinned ID ({}) saved in {}.",
                    expected.display(),
                    pin_location()
                ));
            }
            pinned = true;
        }
    }
    if let Some(peer) = peer.filter(|_| !pinned) {
        let id = Some(peer.display());
        if let Some(server) = servers.servers.iter_mut().find(|server| matching(server)) {
            server.id = id;
        } else {
            let registration = dns_pin_name(name);
            if servers.servers.iter().any(|s| s.name == registration) {
                return Err(format!(
                    "Couldn’t save the peer ID for {name}: its pin registration name is already in use"
                ));
            }
            servers.servers.push(Server { name: registration, address: endpoint.address(), id });
        }
        servers.write(path)?;
    }
    Ok(())
}

/// An exclusive lock file, created with `create_new`, as `servers.lock` is held by the CLI.
struct FileLock(PathBuf);

impl FileLock {
    fn acquire(path: &Path, wait: std::time::Duration) -> Result<FileLock, String> {
        let deadline = std::time::Instant::now() + wait;
        loop {
            match std::fs::OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(_) => return Ok(FileLock(path.to_path_buf())),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => return Err(format!("{} is held by another discobox: {e}", path.display())),
            }
        }
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

// ---- client.yaml ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GitCredentials {
    #[default]
    Ask,
    Lend,
    Local,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GitSettings {
    #[serde(default)]
    pub credentials: GitCredentials,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RunSettings {
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub user_skills: bool,
}

/// `client.yaml`: what `discobox run` and the New Box panel take when nothing says otherwise.
/// An unknown key is an error naming it, as it is to the CLI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientConfig {
    #[serde(default)]
    pub git: GitSettings,
    #[serde(default)]
    pub run: Option<RunSettings>,
    /// The old name for `run`; both at once is an error.
    #[serde(default)]
    pub new: Option<RunSettings>,
}

pub const CLIENT_CONFIG_ENV: &str = "DISCOBOX_CLIENT_CONFIG_FILE";

/// The file the client reads: `$DISCOBOX_CLIENT_CONFIG_FILE` (set but empty means none), else
/// `<config>/discobox/client.yaml`. The flag says whether the env var named it.
pub fn client_config_path() -> (Option<PathBuf>, bool) {
    match std::env::var_os(CLIENT_CONFIG_ENV) {
        Some(v) => {
            let v = v.to_string_lossy().trim().to_string();
            ((!v.is_empty()).then(|| PathBuf::from(v)), true)
        }
        None => (Some(paths::config_dir().join("client.yaml")), false),
    }
}

impl ClientConfig {
    pub fn load() -> Result<ClientConfig, String> {
        let (path, named) = client_config_path();
        let Some(path) = path else { return Ok(ClientConfig::default()) };
        match std::fs::read_to_string(&path) {
            Ok(text) => ClientConfig::parse(&text, path.parent()).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !named => Ok(ClientConfig::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn parse(text: &str, dir: Option<&Path>) -> Result<ClientConfig, String> {
        if text.trim().is_empty() {
            return Ok(ClientConfig::default());
        }
        let mut c: ClientConfig = serde_yaml_ng::from_str(text).map_err(|e| e.to_string())?;
        if c.run.is_some() && c.new.is_some() {
            return Err("run and new are the same setting; keep run".into());
        }
        if c.run.is_none() {
            c.run = c.new.take();
        }
        if let Some(run) = c.run.as_mut() {
            for s in run.skills.iter_mut() {
                *s = resolve_skill_path(s, dir);
            }
        }
        Ok(c)
    }

    pub fn run(&self) -> RunSettings {
        self.run.clone().unwrap_or_default()
    }
}

/// `~` is home; a relative directory is relative to the file; a Git URL stays as written.
fn resolve_skill_path(s: &str, dir: Option<&Path>) -> String {
    if s.contains("://") || s.starts_with("git@") {
        return s.to_string();
    }
    if let Some(rest) = s.strip_prefix("~/").or_else(|| (s == "~").then_some("")) {
        let home =
            std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
        return home.join(rest).display().to_string();
    }
    match dir {
        Some(d) if Path::new(s).is_relative() => d.join(s).display().to_string(),
        _ => s.to_string(),
    }
}

// ---- which server ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct ChosenServer {
    pub endpoint: Endpoint,
    pub address: Option<String>,
    pub name: Option<String>,
}

/// The server this app opens on, chosen in the CLI's order: `--server`, `$DISCOBOX_SERVER`, the
/// primary in `servers.json`, then `$DISCOBOX_SERVER_ADDRESS` or this computer's own socket.
/// Retain the configured spelling for callers that pass the address back to the CLI.
pub fn choose_server(flag: Option<&str>) -> Result<ChosenServer, String> {
    // A test never takes the server from `$DISCOBOX_SERVER` (every box sets it) or the person's
    // files: it would build a host for the real server (sec3:t5).
    if cfg!(test) {
        panic!("a test reached the real server choice; inject the server configuration instead");
    }
    let servers = Servers::load()?;
    let named = |value: &str| -> Result<ChosenServer, String> {
        if value.contains("://") {
            let endpoint = Endpoint::parse(value)?;
            let name = servers.find(&endpoint).filter(|s| !s.is_dns_pin()).map(|s| s.name.clone());
            return Ok(ChosenServer { endpoint, address: Some(value.into()), name });
        }
        let s = servers
            .servers
            .iter()
            .find(|s| s.name == value)
            .ok_or_else(|| format!("no server is registered as {value:?}; see discobox admin remote ls"))?;
        Ok(ChosenServer {
            endpoint: Endpoint::parse(&s.address)?,
            address: Some(s.address.clone()),
            name: Some(s.name.clone()),
        })
    };
    // Deliberate: a box sets $DISCOBOX_SERVER to its own pool, and the CLI and this app agree on
    // the order. The log says which one was taken, so an unexpected connection can be explained.
    if let Some(v) = flag.map(str::trim).filter(|v| !v.is_empty()) {
        crate::diag::log("server", "chose the server from --server");
        return named(v);
    }
    if let Some(v) = std::env::var("DISCOBOX_SERVER").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        crate::diag::log("server", "chose the server from $DISCOBOX_SERVER");
        return named(&v);
    }
    if let Some(p) = servers.primary.as_deref().filter(|p| !p.is_empty()) {
        crate::diag::log("server", "chose the primary server from servers.json");
        return named(p);
    }
    crate::diag::log("server", "chose this computer's own server");
    let (endpoint, address) = super::endpoint::default_local()?;
    Ok(ChosenServer { endpoint, address, name: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("discobox-rune-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn client_yaml_is_strict_and_resolves_paths() {
        let c = ClientConfig::parse(
            "git:\n  credentials: lend\nnew:\n  skills: [\"team\", \"https://x/y.git\"]\n  userSkills: true\n",
            Some(Path::new("/etc/db")),
        )
        .unwrap();
        assert_eq!(c.git.credentials, GitCredentials::Lend);
        let team = Path::new("/etc/db").join("team").display().to_string();
        assert_eq!(c.run().skills, vec![team, "https://x/y.git".to_string()]);
        assert!(c.run().user_skills);
        assert!(ClientConfig::parse("gti: {}\n", None).unwrap_err().contains("gti"));
        assert!(ClientConfig::parse("run: {}\nnew: {}\n", None).is_err());
        assert_eq!(ClientConfig::parse("\n", None).unwrap(), ClientConfig::default());
    }

    #[test]
    fn named_peer_pins_persist_and_reject_changes_or_https_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("discobox/servers.json");
        let endpoint = Endpoint::parse("discobox://host.test").unwrap();
        let alias = Endpoint::parse("discobox://HOST.test.?addr=127.0.0.1:1234").unwrap();
        let first = PeerId([1; 32]);
        let second = PeerId([2; 32]);
        verify_named_peer(&path, &endpoint, None).unwrap();
        assert!(!path.exists());
        verify_named_peer(&path, &endpoint, Some(first)).unwrap();

        let saved = Servers::load_from(&path).unwrap();
        let pin = saved.find(&alias).unwrap();
        assert!(pin.is_dns_pin());
        assert_eq!(pin.id.as_deref(), Some(first.display().as_str()));
        verify_named_peer(&path, &alias, Some(first)).unwrap();
        for changed in [None, Some(second)] {
            let error = verify_named_peer(&path, &alias, changed).unwrap_err();
            assert!(error.contains("no longer matches its pinned ID"));
            assert!(error.contains(&pin.name));
            assert!(error.contains(&path.display().to_string()));
            assert_eq!(Servers::load_from(&path).unwrap(), saved);
        }
    }

    #[test]
    fn pinning_an_existing_registration_preserves_its_name_and_primary() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("servers.json");
        let endpoint = Endpoint::parse("discobox://host.test").unwrap();
        let mut initial = Servers {
            primary: Some("work".into()),
            servers: vec![
                Server { name: "work".into(), address: endpoint.address(), id: None },
                Server { name: "other".into(), address: "https://other.test".into(), id: None },
            ],
        };
        initial.save_to(&path).unwrap();
        let peer = PeerId([3; 32]);
        verify_named_peer(&path, &endpoint, Some(peer)).unwrap();
        initial.servers[0].id = Some(peer.display());
        assert!(!initial.servers[0].is_dns_pin());
        assert_eq!(Servers::load_from(&path).unwrap(), initial);
    }

    #[test]
    fn servers_json_round_trips() {
        let d = scratch("servers");
        let p = d.join("servers.json");
        assert_eq!(Servers::load_from(&p).unwrap(), Servers::default());
        let s = Servers {
            primary: Some("home".into()),
            servers: vec![Server { name: "home".into(), address: "https://h.example".into(), id: None }],
        };
        s.save_to(&p).unwrap();
        assert_eq!(Servers::load_from(&p).unwrap(), s);
        assert!(s.find(&Endpoint::parse("https://h.example/").unwrap()).is_some());
        std::fs::write(&p, "{").unwrap();
        assert!(Servers::load_from(&p).is_err());
        assert!(Servers::valid_name("home-1.lab") && !Servers::valid_name("Home") && !Servers::valid_name("-x"));
    }
}
