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
        Ledger { entries, path }
    }

    /// Notes that this desktop made box `id` on `server`. The offline demo's boxes aren't kept.
    pub fn record(&mut self, server: &str, id: &str, purpose: Purpose) {
        if self.has(server, id, purpose) {
            return;
        }
        self.entries.push(Entry { server: server.to_owned(), id: id.to_owned(), purpose });
        self.save(server);
    }

    pub fn has(&self, server: &str, id: &str, purpose: Purpose) -> bool {
        self.entries.iter().any(|e| e.server == server && e.id == id && e.purpose == purpose)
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
}
