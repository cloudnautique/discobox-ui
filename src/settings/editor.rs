//! The connection editor: what a computer's form holds and how it is checked.

use super::*;

// ---- the connection editor ------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts", rename = "ConnectionKind"))]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Remote,
    Socket,
    Http,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Remote, Kind::Socket, Kind::Http];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Remote => "Remote computer",
            Kind::Socket => "Custom local socket",
            Kind::Http => "HTTP/S server",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Kind::Remote => "Remote computer",
            Kind::Socket => "Local socket",
            Kind::Http => "HTTP/S server",
        }
    }

    pub fn placeholder(self) -> &'static str {
        match self {
            Kind::Remote => "Paste a discobox:// address",
            Kind::Socket => "unix:///path/server.sock",
            Kind::Http => "https://server.example.com",
        }
    }
}

/// The kind an address names, by its prefix; None when the prefix says nothing yet.
fn detect_kind(address: &str) -> Option<Kind> {
    let a = address.trim().to_ascii_lowercase();
    if a.starts_with("unix:") || a.starts_with("npipe:") {
        Some(Kind::Socket)
    } else if a.starts_with("http:") || a.starts_with("https:") {
        Some(Kind::Http)
    } else if a.starts_with("discobox:") || a.starts_with("iroh:") {
        Some(Kind::Remote)
    } else {
        None
    }
}

pub(super) fn kind_of(address: &str) -> Kind {
    detect_kind(address).unwrap_or(Kind::Remote)
}

/// discobox-ui's `ConnectionProfiles.validated`, with its messages.
pub fn validated(name: &str, endpoint: &str, relays: &str, direct_only: bool) -> Result<ConnectionProfile, String> {
    let name = name.trim();
    let raw = endpoint.trim();
    let (scheme, rest) = raw.split_once("://").unwrap_or(("", raw));
    let scheme = scheme.to_ascii_lowercase();
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if raw.contains('#') || authority.contains('@') {
        return Err("Server addresses must not contain credentials or a fragment.".into());
    }
    if name.is_empty() {
        return Err("Give this connection a name.".into());
    }
    let schemes: &[&str] = if cfg!(windows) {
        &["unix", "npipe", "discobox", "iroh", "http", "https"]
    } else {
        &["unix", "discobox", "iroh", "http", "https"]
    };
    if !schemes.contains(&scheme.as_str()) {
        return Err("Use a Discobox address, an absolute unix:/// socket address, or an HTTP/S URL.".into());
    }
    if ["unix", "npipe", "http", "https"].contains(&scheme.as_str()) && raw.contains('?') {
        return Err("Socket and HTTP/S server addresses must not contain a query.".into());
    }
    if scheme == "unix" && !(rest.is_empty() || rest.starts_with('/')) {
        return Err("Use an absolute socket address, such as unix:///path/server.sock.".into());
    }
    if authority.is_empty() && !["unix", "npipe"].contains(&scheme.as_str()) {
        return Err("The server address is missing its host or peer ID.".into());
    }
    let parsed = Endpoint::parse(raw).map_err(|e| {
        if ["discobox", "iroh"].contains(&scheme.as_str()) {
            "Use the server’s peer address, with only optional ?addr=IP:port hints.".to_string()
        } else {
            e
        }
    })?;
    let remote = matches!(parsed, Endpoint::Iroh { .. } | Endpoint::Named { .. });
    let relays = if remote { relays.trim().to_string() } else { String::new() };
    let profile = ConnectionProfile {
        name: name.into(),
        endpoint: raw.into(),
        relay_urls: relays,
        direct_only: remote && direct_only,
    };
    if !profile.direct_only {
        for r in profile.relays() {
            validate_relay(&r).map_err(|e| e.message)?;
        }
    }
    Ok(profile)
}

/// discobox-ui's `ComputerIdentity.enrollmentCommand`: what to run on the remote computer.
pub fn enrollment_command(peer: &str, name: &str) -> String {
    let quote = |v: &str| format!("'{}'", v.replace('\'', "'\\''"));
    format!("discobox admin peer add {} --name {}", quote(peer), quote(name))
}

pub struct Editor {
    /// The endpoint of the saved profile being edited; None adds one.
    pub original: Option<String>,
    pub name: TextEdit,
    pub address: TextEdit,
    pub kind: Kind,
    pub relays: TextEdit,
    pub direct_only: bool,
    pub enrollment: bool,
    pub advanced: bool,
    pub peer_id: Option<String>,
    pub loading_identity: bool,
    /// The in-flight test for this draft.
    pub(super) test_id: Option<u64>,
    /// The name of the profile a test verified.
    pub tested: Option<String>,
    pub error: Option<String>,
    /// The draft the last test or error belongs to; editing it clears them.
    seen: (String, String, String, bool, Option<Kind>),
}

impl Editor {
    pub fn new(profile: Option<&ConnectionProfile>) -> Editor {
        let p = profile.cloned().unwrap_or_default();
        let mut e = Editor {
            original: profile.map(|p| p.endpoint.clone()),
            name: TextEdit::new(p.name.clone()),
            address: TextEdit::new(p.endpoint.clone()),
            kind: if profile.is_some() { kind_of(&p.endpoint) } else { Kind::Remote },
            relays: TextEdit::new(p.relay_urls.clone()),
            direct_only: p.direct_only,
            enrollment: false,
            advanced: false,
            peer_id: None,
            loading_identity: false,
            test_id: None,
            tested: None,
            error: None,
            seen: Default::default(),
        };
        e.seen = e.draft_key();
        e
    }

    fn draft_key(&self) -> (String, String, String, bool, Option<Kind>) {
        (self.name.text.clone(), self.address.text.clone(), self.relays.text.clone(), self.direct_only, Some(self.kind))
    }

    pub fn testing(&self) -> bool {
        self.test_id.is_some()
    }

    pub fn fields_empty(&self) -> bool {
        self.name.text.trim().is_empty() || self.address.text.trim().is_empty()
    }

    pub fn profile(&self) -> Result<ConnectionProfile, String> {
        let remote = self.kind == Kind::Remote;
        validated(
            &self.name.text,
            &self.address.text,
            if remote { &self.relays.text } else { "" },
            remote && self.direct_only,
        )
    }

    /// Follow edits: the kind follows the address's prefix, and a changed draft drops the last
    /// test result and error.
    pub(super) fn observe(&mut self) -> bool {
        let mut key = self.draft_key();
        if key == self.seen {
            return false;
        }
        if key.1 != self.seen.1
            && let Some(kind) = detect_kind(&key.1)
        {
            self.kind = kind;
            key.4 = Some(kind);
        }
        self.seen = key;
        self.test_id = None;
        self.tested = None;
        self.error = None;
        true
    }
}
