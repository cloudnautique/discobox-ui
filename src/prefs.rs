//! What the app remembers between launches: discobox-ui's UserDefaults keys (UX-SPEC §4), kept
//! as one JSON file beside the CLI's configuration, `<config>/discobox/desktop.json`.
//! Unknown or broken values fall back to their defaults, field by field, rather than losing the
//! whole file.

use crate::keys::{AppShortcuts, CommandBindings};
use crate::net::paths;
use crate::theme::Appearance;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// A saved computer: a name and the address it is reached at. `This computer` is never saved;
/// it is always the first host.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionProfile {
    pub name: String,
    pub endpoint: String,
    /// Comma-separated HTTPS relay URLs, as discobox-ui stores them.
    #[serde(default, rename = "relayURLs")]
    pub relay_urls: String,
    #[serde(default)]
    pub direct_only: bool,
}

impl ConnectionProfile {
    pub fn relays(&self) -> Vec<String> {
        self.relay_urls.split(',').map(str::trim).filter(|r| !r.is_empty()).map(str::to_string).collect()
    }
}

/// Diagnostics › refresh policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RefreshPolicy {
    /// No scheduled reads at all; only what the person asks for.
    pub manual: bool,
    /// No terminal or service inventory reads.
    pub pause_details: bool,
    /// No harness usage reads.
    pub pause_usage: bool,
}

impl RefreshPolicy {
    pub fn is_normal(&self) -> bool {
        *self == RefreshPolicy::default()
    }
}

/// The sidebar's grouping, stored by name (`boxGrouping`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grouping {
    #[default]
    Repository,
    Parent,
    Harness,
    State,
    Tag,
    None,
}

impl Grouping {
    pub const ALL: [Grouping; 6] =
        [Grouping::Repository, Grouping::Parent, Grouping::Harness, Grouping::State, Grouping::Tag, Grouping::None];

    pub fn title(self) -> &'static str {
        match self {
            Grouping::Repository => "Repository",
            Grouping::Parent => "Parent box",
            Grouping::Harness => "Harness",
            Grouping::State => "State",
            Grouping::Tag => "Tag…",
            Grouping::None => "None",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Grouping::Repository => "repository",
            Grouping::Parent => "parent",
            Grouping::Harness => "harness",
            Grouping::State => "state",
            Grouping::Tag => "tag",
            Grouping::None => "none",
        }
    }
}

fn yes() -> bool {
    true
}
fn shelf_height() -> f64 {
    150.0
}

/// Read a field leniently: a value of the wrong shape is its default, not a failed load.
fn lenient<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    let v = serde_json::Value::deserialize(d)?;
    Ok(T::deserialize(v).unwrap_or_default())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    #[serde(deserialize_with = "lenient")]
    pub app_appearance: Appearance,
    pub confirm_shell_close: bool,
    pub inspector_compact_rail: bool,
    pub inspector_section: String,
    pub inspector_open: bool,
    pub sidebar_visible: bool,
    pub approval_notifications_enabled: bool,
    pub box_attention_notifications_enabled: bool,
    #[serde(deserialize_with = "lenient")]
    pub saved_connections: Vec<ConnectionProfile>,
    /// The local computer's display name; None is the system's name.
    pub computer_name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub discobox_refresh_policy: RefreshPolicy,
    pub disable_terminal_recovery: bool,
    pub disable_automatic_guest_reads: bool,
    #[serde(rename = "commandBindings.v1", deserialize_with = "lenient")]
    pub command_bindings: Option<CommandBindings>,
    #[serde(rename = "appShortcuts.v1", deserialize_with = "lenient")]
    pub app_shortcuts: Option<AppShortcuts>,
    #[serde(deserialize_with = "lenient")]
    pub box_grouping: Grouping,
    pub box_grouping_tag_key: Option<String>,
    pub sidebar_computers_expanded: bool,
    /// Keys `<computer|all>\n<grouping>\n<tagKey>\n<group>` of collapsed groups.
    #[serde(deserialize_with = "lenient")]
    pub collapsed_computer_repository_groups: Vec<String>,
    pub harness_usage_expanded: bool,
    #[serde(default = "shelf_height")]
    pub harness_usage_shelf_height: f64,
    /// Split fractions by key (`workspace.<computer>.<box>`, with `.horizontal`/`.vertical`).
    #[serde(deserialize_with = "lenient")]
    pub pane_fractions: BTreeMap<String, f64>,
    pub last_box_editor: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub editor_apps: BTreeMap<String, String>,
    pub editor_discobox_cli: Option<String>,
    pub editor_ssh_configured: bool,
    /// The computer scope the sidebar showed last (None is all computers).
    pub scope: Option<String>,
    /// The last box opened on each computer.
    #[serde(deserialize_with = "lenient")]
    pub last_box: BTreeMap<String, String>,
    #[serde(rename = "harnessLaunchDefaults.v1", deserialize_with = "lenient")]
    pub harness_launch_defaults: HarnessLaunchDefaults,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HarnessLaunchDefaults(BTreeMap<String, bool>);

impl HarnessLaunchDefaults {
    pub fn key(computer: &str, project: &str, harness: &str) -> String {
        serde_json::to_string(&[computer, project, harness]).expect("JSON")
    }

    pub fn enabled(&self, key: &str) -> bool {
        self.0.get(key) == Some(&true)
    }

    pub fn set(&mut self, key: String, enabled: bool) {
        if enabled {
            self.0.insert(key, true);
        } else {
            self.0.remove(&key);
        }
    }
}

impl Default for Prefs {
    fn default() -> Prefs {
        Prefs {
            app_appearance: Appearance::System,
            confirm_shell_close: yes(),
            inspector_compact_rail: yes(),
            inspector_section: "services".into(),
            inspector_open: yes(),
            sidebar_visible: yes(),
            approval_notifications_enabled: yes(),
            box_attention_notifications_enabled: yes(),
            saved_connections: Vec::new(),
            computer_name: None,
            discobox_refresh_policy: RefreshPolicy::default(),
            disable_terminal_recovery: false,
            disable_automatic_guest_reads: false,
            command_bindings: None,
            app_shortcuts: None,
            box_grouping: Grouping::Repository,
            box_grouping_tag_key: None,
            sidebar_computers_expanded: yes(),
            collapsed_computer_repository_groups: Vec::new(),
            harness_usage_expanded: yes(),
            harness_usage_shelf_height: shelf_height(),
            pane_fractions: BTreeMap::new(),
            last_box_editor: None,
            editor_apps: BTreeMap::new(),
            editor_discobox_cli: None,
            editor_ssh_configured: false,
            scope: None,
            last_box: BTreeMap::new(),
            harness_launch_defaults: HarnessLaunchDefaults::default(),
        }
    }
}

pub fn path() -> PathBuf {
    std::env::var_os("DISCOBOX_DESKTOP_PREFS")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::config_dir().join("desktop.json"))
}

impl Prefs {
    pub fn load() -> Prefs {
        Prefs::load_from(&path())
    }

    pub fn load_from(path: &std::path::Path) -> Prefs {
        let Ok(data) = std::fs::read(path) else { return Prefs::default() };
        serde_json::from_slice(&data).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(&path())
    }

    pub fn save_to(&self, path: &std::path::Path) -> Result<(), String> {
        let mut data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        data.push(b'\n');
        paths::write_atomic(path, &data, false).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The name shown for this computer: the saved one, else the system's.
    pub fn local_name(&self) -> String {
        self.computer_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(system_computer_name)
    }

    pub fn shortcuts(&self) -> AppShortcuts {
        let mut shortcuts = self.app_shortcuts.clone().unwrap_or_default();
        for action in shortcuts.errors().into_keys() {
            shortcuts.0.insert(action, String::new());
        }
        shortcuts
    }

    pub fn bindings(&self) -> CommandBindings {
        self.command_bindings.clone().filter(|b| b.validate().is_ok()).unwrap_or_default()
    }

    pub fn pane_fraction(&self, key: &str) -> f64 {
        self.pane_fractions.get(key).copied().filter(|f| (0.05..=0.95).contains(f)).unwrap_or(0.55)
    }
}

/// This computer's name as the OS knows it, for "<name> (This computer)".
pub fn system_computer_name() -> String {
    #[cfg(windows)]
    if let Some(n) = std::env::var_os("COMPUTERNAME") {
        return n.to_string_lossy().to_string();
    }
    #[cfg(target_os = "macos")]
    if let Ok(out) = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output() {
        let n = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !n.is_empty() {
            return n;
        }
    }
    #[cfg(unix)]
    if let Ok(n) = std::fs::read_to_string("/etc/hostname") {
        let n = n.trim().to_string();
        if !n.is_empty() {
            return n;
        }
    }
    std::env::var("HOSTNAME").unwrap_or_else(|_| "This computer".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_survive_a_partial_or_broken_file() {
        let p: Prefs = serde_json::from_str(
            r#"{"appAppearance":"dark","boxGrouping":"sideways","savedConnections":7,"confirmShellClose":false}"#,
        )
        .unwrap();
        assert_eq!(p.app_appearance, Appearance::Dark);
        assert_eq!(p.box_grouping, Grouping::Repository);
        assert!(p.saved_connections.is_empty());
        assert!(!p.confirm_shell_close);
        assert!(p.inspector_compact_rail);
        assert_eq!(p.harness_usage_shelf_height, 150.0);
    }

    #[test]
    fn round_trips_through_its_file() {
        let dir = std::env::temp_dir().join(format!("discobox-rune-prefs-{}", std::process::id()));
        let file = dir.join("desktop.json");
        let mut p = Prefs::default();
        p.saved_connections.push(ConnectionProfile {
            name: "Lab".into(),
            endpoint: "discobox://x".into(),
            relay_urls: "https://r1, https://r2".into(),
            direct_only: false,
        });
        p.pane_fractions.insert("workspace.local.b1".into(), 0.4);
        p.save_to(&file).unwrap();
        let q = Prefs::load_from(&file);
        assert_eq!(q, p);
        assert_eq!(q.saved_connections[0].relays(), vec!["https://r1", "https://r2"]);
        assert_eq!(q.pane_fraction("workspace.local.b1"), 0.4);
        assert_eq!(q.pane_fraction("nope"), 0.55);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"relayURLs\"") && text.contains("\"discoboxRefreshPolicy\""));
    }
}
