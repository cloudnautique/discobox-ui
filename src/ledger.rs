//! What this desktop made, kept so that it only ever removes boxes it made itself.
//!
//! A tag on a box can be written by anyone (another desktop, an agent, the person), so a tag never
//! authorises removing a box. The ledger records the box ids this desktop created, for a purpose,
//! on a server. A server is known by its address (which holds a peer's ID for an `discobox://`
//! one), not by the connection's local id, so a renamed or re-added connection to another server
//! never inherits another server's entries.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// This desktop's own ID, kept in the state directory so a later run knows its earlier checks.
/// It is not a secret: it only tells this desktop's check boxes from another's.
pub(crate) fn desktop_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        use std::hash::{BuildHasher, Hasher};
        let fresh = || {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default() as u128);
            h.write_u32(std::process::id());
            format!("d{:016x}", h.finish())
        };
        // A test never reads or writes the person's state directory.
        if cfg!(test) {
            return fresh();
        }
        let path = dirs::state_dir().or_else(dirs::data_local_dir).map(|d| d.join("discobox").join("desktop-id"));
        let Some(path) = path else { return fresh() };
        if let Ok(text) = std::fs::read_to_string(&path)
            && let id = text.trim()
            && id.len() >= 8
            && id.chars().all(|c| c.is_ascii_alphanumeric())
        {
            return id.to_owned();
        }
        let id = fresh();
        let _ = path.parent().map(std::fs::create_dir_all);
        let _ = std::fs::write(&path, &id);
        id
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Purpose {
    Signin,
    /// A harness check's box.
    Check,
    /// A Getting started box this desktop made: the managers it creates are this desktop's.
    Onboarding,
    /// A manager this desktop made (from the sheet), or the person said to recognise.
    Manager,
}

/// The prefix of a key that identifies no server: the ledger holds nothing under it.
const UNVERIFIED: &str = "unverified:";

/// Who a server is, for the ledger. A `discobox://` address names the server's peer id (the part
/// after the scheme, without the `?addr=` hints, which a person may edit); any other address (a
/// socket, an HTTP URL) says only where to knock, so it is paired with the project id the server
/// named, and without one it identifies nothing.
pub fn server_key(address: &str, project: Option<&str>) -> String {
    let base = address.split(['?', '#']).next().unwrap_or(address);
    if base.starts_with("discobox://") || base.starts_with("demo://") {
        return base.to_owned();
    }
    match project.filter(|p| !p.is_empty()) {
        Some(project) => format!("{base}#{project}"),
        None => format!("{UNVERIFIED}{base}"),
    }
}

/// An entry written before the key named the server: a peer address keeps its peer id (the same
/// server, whatever hints it carried); one of any other address can't be tied to a server, so it
/// authorises nothing and is dropped.
fn migrate(server: &str) -> Option<String> {
    if server.contains('#') {
        return Some(server.to_owned());
    }
    server.starts_with("discobox://").then(|| server_key(server, None))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    server: String,
    id: String,
    purpose: Purpose,
}

/// The boxes this desktop made. In memory unless it was opened on a file.
#[derive(Default)]
pub struct Ledger {
    entries: Vec<Entry>,
    path: Option<PathBuf>,
}

fn file_path() -> Option<PathBuf> {
    dirs::state_dir().or_else(dirs::data_local_dir).map(|d| d.join("discobox").join("created-boxes.json"))
}

impl Ledger {
    /// The ledger kept in the state directory (empty when it can't be read).
    pub fn open() -> Ledger {
        let path = file_path();
        let entries = path
            .as_ref()
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let entries: Vec<Entry> = entries;
        let entries = entries.into_iter().filter_map(|e| Some(Entry { server: migrate(&e.server)?, ..e })).collect();
        Ledger { entries, path }
    }

    /// Notes that this desktop made box `id` on `server`. The offline demo's boxes aren't kept.
    pub fn record(&mut self, server: &str, id: &str, purpose: Purpose) {
        if server.starts_with(UNVERIFIED) || self.has(server, id, purpose) {
            return;
        }
        self.entries.push(Entry { server: server.to_owned(), id: id.to_owned(), purpose });
        self.save(server);
    }

    pub fn has(&self, server: &str, id: &str, purpose: Purpose) -> bool {
        !server.starts_with(UNVERIFIED)
            && self.entries.iter().any(|e| e.server == server && e.id == id && e.purpose == purpose)
    }

    /// The ids held for a server and purpose (tests).
    #[cfg(test)]
    pub fn ids(&self, server: &str, purpose: Purpose) -> Vec<String> {
        self.entries.iter().filter(|e| e.server == server && e.purpose == purpose).map(|e| e.id.clone()).collect()
    }

    pub fn forget(&mut self, server: &str, id: &str) {
        let before = self.entries.len();
        self.entries.retain(|e| !(e.server == server && e.id == id));
        if self.entries.len() != before {
            self.save(server);
        }
    }

    fn save(&self, server: &str) {
        let Some(path) = self.path.as_ref().filter(|_| !server.starts_with("demo://")) else { return };
        let kept: Vec<&Entry> = self.entries.iter().filter(|e| !e.server.starts_with("demo://")).collect();
        let Ok(bytes) = serde_json::to_vec(&kept) else { return };
        let _ = path.parent().map(std::fs::create_dir_all);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        if let Ok(mut file) = options.open(path) {
            let _ = std::io::Write::write_all(&mut file, &bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_ours_only_on_the_server_it_was_recorded_for() {
        let mut l = Ledger::default();
        l.record("discobox://d1-aaa", "sbx_1", Purpose::Signin);
        assert!(l.has("discobox://d1-aaa", "sbx_1", Purpose::Signin));
        assert!(!l.has("discobox://d1-bbb", "sbx_1", Purpose::Signin), "another server's box with the same id");
        assert!(!l.has("discobox://d1-aaa", "sbx_2", Purpose::Signin));
        l.forget("discobox://d1-aaa", "sbx_1");
        assert!(!l.has("discobox://d1-aaa", "sbx_1", Purpose::Signin));
    }

    #[test]
    fn a_ledger_on_a_file_keeps_entries_with_private_permissions_and_not_the_demos() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("created-boxes.json");
        let mut l = Ledger { entries: Vec::new(), path: Some(path.clone()) };
        l.record("demo://", "d1", Purpose::Signin);
        assert!(!path.exists(), "the demo's boxes are never written");
        l.record("https://x", "sbx_1", Purpose::Signin);
        let again: Vec<Entry> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(again.len(), 1, "only the real server's box");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn a_replacement_server_at_the_same_address_inherits_nothing() {
        // https and socket addresses are told apart by the project the server names.
        let (old, new) =
            (server_key("https://box.example", Some("prj_old")), server_key("https://box.example", Some("prj_new")));
        let mut l = Ledger::default();
        l.record(&old, "sbx_1", Purpose::Check);
        assert!(l.has(&old, "sbx_1", Purpose::Check));
        assert!(!l.has(&new, "sbx_1", Purpose::Check), "the same id on another server");
        // With no project the address alone identifies nothing: nothing is recorded or believed.
        let unknown = server_key("https://box.example", None);
        l.record(&unknown, "sbx_2", Purpose::Check);
        assert!(!l.has(&unknown, "sbx_2", Purpose::Check));
        // A peer address is the peer, whatever hints it carries.
        assert_eq!(server_key("discobox://d1-abc?addr=1.2.3.4:5", None), server_key("discobox://d1-abc", None));
    }

    #[test]
    fn entries_from_before_the_key_named_the_server_keep_a_peer_and_drop_the_rest() {
        assert_eq!(migrate("discobox://d1-abc?addr=1.2.3.4:5").as_deref(), Some("discobox://d1-abc"));
        assert_eq!(migrate("https://box.example#prj"), Some("https://box.example#prj".to_owned()));
        assert_eq!(migrate("https://box.example"), None, "an address alone is no server");
        assert_eq!(migrate("unix:///run/d.sock"), None);
    }
}
