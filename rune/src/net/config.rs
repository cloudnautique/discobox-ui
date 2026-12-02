//! The configuration the `discobox` CLI keeps, read and written the same way so this app and the
//! CLI share it: registered servers (`servers.json`), the client file (`client.yaml`), and the
//! enrolled iroh identity (`<cli state>/iroh/id_ed25519`).

use super::endpoint::Endpoint;
use super::paths;
use serde::{Deserialize, Serialize};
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
        Servers::load_from(&servers_path())
    }

    /// Save under the CLI's lock file, so a concurrent `discobox admin remote` is not lost.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let lock = path.with_extension("lock");
        let _guard = FileLock::acquire(&lock, std::time::Duration::from_secs(5))?;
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

// ---- identity ------------------------------------------------------------------------------

/// The enrolled key's file, shared with the CLI so one enrollment covers both on a computer.
pub fn identity_path() -> PathBuf {
    paths::cli_state_dir().join("iroh").join("id_ed25519")
}

/// Load the enrolled ed25519 key (PEM PKCS#8), creating it the first time as the CLI would.
pub fn load_or_create_identity() -> Result<ed25519_dalek::SigningKey, String> {
    load_or_create_identity_at(&identity_path())
}

pub fn load_or_create_identity_at(path: &Path) -> Result<ed25519_dalek::SigningKey, String> {
    use ed25519_dalek::pkcs8::{DecodePrivateKey, EncodePrivateKey, spki::der::pem::LineEnding};
    match std::fs::read_to_string(path) {
        Ok(pem) => ed25519_dalek::SigningKey::from_pkcs8_pem(&pem).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let key = ed25519_dalek::SigningKey::generate(&mut rand::rngs::OsRng);
            let pem = key.to_pkcs8_pem(LineEnding::LF).map_err(|e| e.to_string())?;
            paths::write_atomic(path, pem.as_bytes(), true).map_err(|e| format!("{}: {e}", path.display()))?;
            Ok(key)
        }
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

// ---- which server ---------------------------------------------------------------------------

/// The server this app opens on, chosen in the CLI's order: `--server`, `$DISCOBOX_SERVER`, the
/// primary in `servers.json`, then `$DISCOBOX_SERVER_ADDRESS` or this computer's own socket.
/// A value without `://` names a registered server. Returns the endpoint and its name, if any.
pub fn choose_server(flag: Option<&str>) -> Result<(Endpoint, Option<String>), String> {
    let servers = Servers::load()?;
    let named = |value: &str| -> Result<(Endpoint, Option<String>), String> {
        if value.contains("://") {
            let e = Endpoint::parse(value)?;
            let name = servers.find(&e).map(|s| s.name.clone());
            return Ok((e, name));
        }
        let s = servers
            .servers
            .iter()
            .find(|s| s.name == value)
            .ok_or_else(|| format!("no server is registered as {value:?}; see discobox admin remote ls"))?;
        Ok((Endpoint::parse(&s.address)?, Some(s.name.clone())))
    };
    if let Some(v) = flag.map(str::trim).filter(|v| !v.is_empty()) {
        return named(v);
    }
    if let Some(v) = std::env::var("DISCOBOX_SERVER").ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) {
        return named(&v);
    }
    if let Some(p) = servers.primary.as_deref().filter(|p| !p.is_empty()) {
        return named(p);
    }
    Ok((super::endpoint::default_local()?, None))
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

    #[test]
    fn identity_persists_as_pem() {
        let d = scratch("identity");
        let p = d.join("iroh").join("id_ed25519");
        let a = load_or_create_identity_at(&p).unwrap();
        let b = load_or_create_identity_at(&p).unwrap();
        assert_eq!(a.to_bytes(), b.to_bytes());
        assert!(std::fs::read_to_string(&p).unwrap().starts_with("-----BEGIN PRIVATE KEY-----"));
    }
}
