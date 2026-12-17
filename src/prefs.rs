//! What the app remembers between launches: discobox-ui's UserDefaults keys (UX-SPEC §4), kept
//! as one JSON file beside the CLI's configuration, `<config>/discobox/desktop.json`.
//! Unknown or broken values fall back to their defaults, field by field, rather than losing the
//! whole file.

use crate::keys::{AppShortcuts, CommandBindings};
use crate::net::paths;
use crate::theme::Appearance;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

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
    Repository,
    /// The managers with their workers, then the other boxes as a tree.
    #[default]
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
            Grouping::Parent => "Parent task",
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

/// Where a dropped floating panel sits (`panelPosition`): each axis is a fraction, 0 to 1, of the
/// room the panel has in the window, so it survives resizes and always stays inside.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PanelPosition {
    pub x: f64,
    pub y: f64,
}

/// Where the floating panel starts, until it is dragged (`panelCorner`, SPEC §12).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PanelCorner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

impl PanelCorner {
    pub const ALL: [PanelCorner; 4] = [Self::TopLeft, Self::TopRight, Self::BottomLeft, Self::BottomRight];

    pub fn from_index(i: u8) -> Option<Self> {
        Self::ALL.get(usize::from(i)).copied()
    }
}

/// The side panel's section as discobox-ui names it (`inspectorSection`): where *Toggle Inspector*
/// reopens it. `box` and `tags` are both the panel's Details.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InspectorSection {
    #[default]
    Services,
    #[serde(alias = "tags")]
    Box,
}

fn yes() -> bool {
    true
}

/// Read a field leniently: a value of the wrong shape is its default, not a failed load.
fn lenient<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    deserialize_or(d, T::default)
}

fn deserialize_or<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
    default: impl FnOnce() -> T,
) -> Result<T, D::Error> {
    let value = Value::deserialize(d)?;
    Ok(T::deserialize(value).unwrap_or_else(|_| default()))
}

fn lenient_yes<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    deserialize_or(d, yes)
}

fn saved_connections<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<ConnectionProfile>, D::Error> {
    let entries: Vec<Value> = lenient(d)?;
    Ok(entries.into_iter().filter(Value::is_object).filter_map(|entry| serde_json::from_value(entry).ok()).collect())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Prefs {
    #[serde(deserialize_with = "lenient")]
    pub app_appearance: Appearance,
    #[serde(deserialize_with = "lenient_yes")]
    pub confirm_shell_close: bool,
    /// While the side panel is collapsed, the services rail stands in its place.
    #[serde(deserialize_with = "lenient_yes")]
    pub inspector_compact_rail: bool,
    #[serde(deserialize_with = "lenient")]
    pub inspector_section: InspectorSection,
    #[serde(deserialize_with = "lenient_yes")]
    pub sidebar_visible: bool,
    #[serde(deserialize_with = "lenient_yes")]
    pub approval_notifications_enabled: bool,
    #[serde(deserialize_with = "lenient_yes")]
    pub box_attention_notifications_enabled: bool,
    #[serde(deserialize_with = "saved_connections")]
    pub saved_connections: Vec<ConnectionProfile>,
    /// The local computer's display name; None is the system's name.
    #[serde(deserialize_with = "lenient")]
    pub computer_name: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub discobox_refresh_policy: RefreshPolicy,
    #[serde(deserialize_with = "lenient")]
    pub disable_terminal_recovery: bool,
    #[serde(deserialize_with = "lenient")]
    pub disable_automatic_guest_reads: bool,
    #[serde(rename = "commandBindings.v1", deserialize_with = "lenient")]
    pub command_bindings: Option<CommandBindings>,
    #[serde(rename = "appShortcuts.v1", deserialize_with = "lenient")]
    pub app_shortcuts: Option<AppShortcuts>,
    /// How the sidebar groups boxes (`boxGrouping`).
    #[serde(deserialize_with = "lenient")]
    pub box_grouping: Grouping,
    /// The person chose the grouping themselves. The classic window wrote `repository`, its
    /// default, into every file, so a `repository` without this is nobody's choice.
    #[serde(deserialize_with = "lenient")]
    pub box_grouping_chosen: bool,
    /// The tag to group by, for `Grouping::Tag`.
    #[serde(deserialize_with = "lenient")]
    pub box_grouping_tag_key: Option<String>,
    /// Keys `<computer|all>\n<grouping>\n<tagKey>\n<group>` of collapsed groups; the tag key is
    /// empty unless the grouping is by tag.
    #[serde(deserialize_with = "lenient")]
    pub collapsed_computer_repository_groups: Vec<String>,
    /// The new shell's sidebar width as the person dragged it; None is its default. Read through
    /// `ui::shell_sidebar::width`, which keeps it between the bounds the window allows.
    #[serde(deserialize_with = "lenient")]
    pub shell_sidebar_width: Option<f64>,
    /// Split fractions by key (`workspace.<computer>.<box>`, with `.horizontal`/`.vertical`).
    #[serde(deserialize_with = "lenient")]
    pub pane_fractions: BTreeMap<String, f64>,
    #[serde(deserialize_with = "lenient")]
    pub last_box_editor: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub editor_apps: BTreeMap<String, String>,
    #[serde(deserialize_with = "lenient")]
    pub editor_discobox_cli: Option<String>,
    #[serde(deserialize_with = "lenient")]
    pub editor_ssh_configured: bool,
    /// The computer scope the sidebar showed last (None is all computers).
    #[serde(deserialize_with = "lenient")]
    pub scope: Option<String>,
    /// The last box opened on each computer.
    #[serde(deserialize_with = "lenient")]
    pub last_box: BTreeMap<String, String>,
    /// The Getting started box made on each computer, so a restart finds it by id.
    #[serde(deserialize_with = "lenient")]
    pub onboarding_box: BTreeMap<String, String>,
    /// The one-time *Recognise existing managers* question has been answered (either way).
    #[serde(deserialize_with = "lenient")]
    pub managers_recognised_asked: bool,
    /// The computer the last new manager was set up on, so *New manager* starts there next time.
    #[serde(deserialize_with = "lenient")]
    pub shell_onboarding_computer: Option<String>,
    /// Sidebar sections the person collapsed: `managers`. (`boxes` and `workers:<host>/<box>`,
    /// from before Act 6 moved tasks to their own page, may still be saved; nothing reads them.)
    #[serde(deserialize_with = "lenient")]
    pub sidebar_collapsed: Vec<String>,
    /// The Archived section, on the Tasks page since Act 6, is open (it starts collapsed).
    #[serde(deserialize_with = "lenient")]
    pub shell_archived_open: bool,
    #[serde(rename = "harnessLaunchDefaults.v1", deserialize_with = "lenient")]
    pub harness_launch_defaults: HarnessLaunchDefaults,
    /// The panel is docked beside the terminal, window-wide (`panelDocked`).
    #[serde(deserialize_with = "lenient")]
    pub panel_docked: bool,
    #[serde(deserialize_with = "lenient")]
    pub panel_corner: PanelCorner,
    /// Where it was last dropped (`panelPosition`); none until it has been dragged.
    #[serde(deserialize_with = "lenient")]
    pub panel_position: Option<PanelPosition>,
    /// When Home was last looked at, in seconds since the epoch (`homeLastViewedAt`): newer
    /// entries under *Since you were here* are marked new.
    #[serde(deserialize_with = "lenient")]
    pub home_last_viewed_at: Option<f64>,
    /// The person's GitHub Apps (`github_apps`), one per owner: the client IDs are public.
    #[serde(deserialize_with = "lenient")]
    pub github_apps: Vec<GithubApp>,
    /// Secrets (`github-<login>`) that were made through an App that was since removed here:
    /// they are shown as such, never as coming through another App.
    #[serde(deserialize_with = "lenient")]
    pub github_removed_logins: Vec<String>,
    /// The single App older versions kept (`github_app`). It is moved into `github_apps` when
    /// preferences are read and never written back.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Option::is_none")]
    pub github_app: Option<GithubApp>,
}

/// The GitHub App that signs logins in. Only the public client ID is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GithubApp {
    pub client_id: String,
    pub slug: String,
    pub name: String,
    /// How far setup got: `device` (turn on Device Flow), `install`, then `ready`.
    pub stage: String,
    /// Who owns the App on GitHub: an org's login, or empty for the person's own account.
    pub owner: String,
    /// GitHub no longer knows this client ID: the App was deleted there.
    pub missing: bool,
    /// Any account can install it. Off (private) is the default: only its owner can.
    pub public: bool,
    /// The secrets (`github-<login>`) that were signed in through this App, since the server
    /// never says which client ID a login holds.
    pub logins: Vec<String>,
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
            inspector_section: InspectorSection::Services,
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
            box_grouping: Grouping::Parent,
            box_grouping_chosen: false,
            box_grouping_tag_key: None,
            collapsed_computer_repository_groups: Vec::new(),
            shell_sidebar_width: None,
            pane_fractions: BTreeMap::new(),
            last_box_editor: None,
            editor_apps: BTreeMap::new(),
            editor_discobox_cli: None,
            editor_ssh_configured: false,
            scope: None,
            last_box: BTreeMap::new(),
            onboarding_box: BTreeMap::new(),
            managers_recognised_asked: false,
            shell_onboarding_computer: None,
            sidebar_collapsed: Vec::new(),
            shell_archived_open: false,
            harness_launch_defaults: HarnessLaunchDefaults::default(),
            panel_docked: false,
            panel_corner: PanelCorner::TopRight,
            panel_position: None,
            home_last_viewed_at: None,
            github_apps: Vec::new(),
            github_removed_logins: Vec::new(),
            github_app: None,
        }
    }
}

pub fn path() -> PathBuf {
    // A test never finds the person's file, and never takes one from the environment either: an
    // ambient DISCOBOX_DESKTOP_PREFS could be the real one (sec3:t5, sec4:N5). It names its own
    // file and calls `load_from` / `save_to`.
    if cfg!(test) {
        panic!("a test reached the real preferences path; give it a file of its own");
    }
    std::env::var_os("DISCOBOX_DESKTOP_PREFS")
        .map(PathBuf::from)
        .unwrap_or_else(|| paths::config_dir().join("desktop.json"))
}

impl Prefs {
    pub fn load() -> Prefs {
        if cfg!(test) {
            panic!("a test reached the real preferences file; give it a file of its own");
        }
        fs::read(path()).ok().and_then(|data| Self::parse(&data).ok()).unwrap_or_default()
    }

    /// For tests of the saved form, which reads what a file holds.
    #[cfg(test)]
    pub fn load_from_bytes(data: &[u8]) -> serde_json::Result<Prefs> {
        Self::parse(data)
    }

    fn parse(data: &[u8]) -> serde_json::Result<Prefs> {
        let object: serde_json::Map<String, Value> = serde_json::from_slice(data)?;
        let mut prefs: Prefs = serde_json::from_value(Value::Object(object))?;
        if let Some(app) = prefs.github_app.take()
            && !app.client_id.is_empty()
            && !prefs.github_apps.iter().any(|a| a.client_id == app.client_id)
        {
            // The one App older versions made was always created public.
            prefs.github_apps.insert(0, GithubApp { public: true, ..app });
        }
        if prefs.box_grouping == Grouping::Repository && !prefs.box_grouping_chosen {
            prefs.box_grouping = Grouping::default();
        }
        Ok(prefs)
    }

    pub fn load_from(path: &Path) -> Result<Prefs, String> {
        let data = match fs::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Prefs::default()),
            Err(e) => {
                return Err(format!("Settings won’t be saved. Couldn’t read {}: {e}.", path.display()));
            }
        };
        Self::parse(&data).map_err(|e| {
            let backup = match backup_invalid_file(path, &data) {
                Ok(backup) => format!("A backup is at {}.", backup.display()),
                Err(e) => format!("Couldn’t create a backup: {e}."),
            };
            format!("Settings won’t be saved. {backup} Couldn’t parse settings at {}: {e}.", path.display())
        })
    }

    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        // Recheck in case the file was replaced or damaged since launch.
        Self::load_from(path)?;
        let mut data = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        data.push(b'\n');
        paths::write_atomic(path, &data, false).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The name shown for this computer: the saved one, else the system's.
    pub fn local_name(&self) -> String {
        self.computer_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| system_computer_name().to_owned())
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

/// Keep the unreadable bytes beside the original without replacing an earlier backup.
fn backup_invalid_file(path: &Path, data: &[u8]) -> io::Result<PathBuf> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    temp.write_all(data)?;
    let mut index = 0;
    loop {
        let mut name = path.as_os_str().to_os_string();
        if index == 0 {
            name.push(".bak");
        } else {
            name.push(format!(".{index}.bak"));
        }
        let backup = PathBuf::from(name);
        match temp.persist_noclobber(&backup) {
            Ok(_) => return Ok(backup),
            Err(e) if e.error.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read(&backup).is_ok_and(|existing| existing == data) {
                    return Ok(backup);
                }
                temp = e.file;
                index += 1;
            }
            Err(e) => return Err(e.error),
        }
    }
}

/// This computer's name as the OS knows it, for "<name> (This computer)".
pub fn system_computer_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(detect_computer_name)
}

fn detect_computer_name() -> String {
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

    /// The one App older versions kept becomes the first of the list, once, and is not written back.
    #[test]
    fn the_single_github_app_of_an_older_version_joins_the_list() {
        let p = Prefs::parse(br#"{"githubApp":{"clientId":"Iv1","slug":"d","name":"d","stage":"ready"}}"#).unwrap();
        assert_eq!(p.github_apps.len(), 1);
        assert_eq!((p.github_apps[0].client_id.as_str(), p.github_apps[0].owner.as_str()), ("Iv1", ""));
        assert!(!p.github_apps[0].missing);
        assert!(p.github_apps[0].public, "the old app was made public, and says so");
        let written = serde_json::to_string(&p).unwrap();
        assert!(!written.contains("\"githubApp\""), "{written}");
        let again = Prefs::parse(written.as_bytes()).unwrap();
        assert_eq!(again.github_apps, p.github_apps);
        // Both keys present (a file written by both versions): no duplicate.
        let both =
            Prefs::parse(br#"{"githubApp":{"clientId":"Iv1"},"githubApps":[{"clientId":"Iv1","owner":"acme"}]}"#)
                .unwrap();
        assert_eq!(both.github_apps.len(), 1);
        assert_eq!(both.github_apps[0].owner, "acme");
    }

    #[test]
    fn defaults_survive_a_partial_or_broken_file() {
        let p = Prefs::parse(
            br#"{
                "appAppearance":"dark", "boxGrouping":"sideways", "inspectorCompactRail":"no", "savedConnections":7,
                "confirmShellClose":false, "sidebarVisible":"true", "inspectorSection":42,
                "harnessUsageShelfHeight":null, "computerName":[], "disableTerminalRecovery":{}
            }"#,
        )
        .unwrap();
        assert_eq!(p.app_appearance, Appearance::Dark);
        assert_eq!(p.box_grouping, Grouping::Parent);
        assert!(p.saved_connections.is_empty());
        assert!(!p.confirm_shell_close);
        assert!(p.inspector_compact_rail);
        assert_eq!(p.inspector_section, InspectorSection::Services);
        assert!(p.sidebar_visible);
        assert_eq!(p.computer_name, None);
        assert!(!p.disable_terminal_recovery);
    }

    /// discobox-ui's names: its Box and Tags sections are both the panel's Details.
    #[test]
    fn the_inspector_keys_are_discobox_uis() {
        let p = Prefs::parse(br#"{"inspectorCompactRail":false,"inspectorSection":"tags"}"#).unwrap();
        assert!(!p.inspector_compact_rail);
        assert_eq!(p.inspector_section, InspectorSection::Box);
        let saved = serde_json::to_value(&p).unwrap();
        assert_eq!(saved["inspectorCompactRail"], false);
        assert_eq!(saved["inspectorSection"], "box");
    }

    /// The classic window saved `repository`, its default, in every file: that opens the managers'
    /// tree. Any other grouping was picked by a person, and so is a `repository` picked since.
    #[test]
    fn a_repository_grouping_nobody_chose_opens_the_managers_tree() {
        let grouping = |file: &str| Prefs::parse(file.as_bytes()).unwrap().box_grouping;
        assert_eq!(grouping(r#"{"boxGrouping":"repository"}"#), Grouping::Parent);
        assert_eq!(grouping(r#"{"boxGrouping":"state"}"#), Grouping::State);
        let chosen = Prefs { box_grouping: Grouping::Repository, box_grouping_chosen: true, ..Prefs::default() };
        let saved = serde_json::to_string(&chosen).unwrap();
        assert_eq!(grouping(&saved), Grouping::Repository, "{saved}");
    }

    /// The classic window is gone: files written while it existed still say `shellLayout`, and
    /// the keys are ignored (and not written back) while everything else in the file is kept.
    #[test]
    fn an_old_file_with_the_retired_layout_keys_still_loads_and_drops_them() {
        // What the classic window wrote: the layout pair, and the four keys only it used, each with a
        // value of the right type. Its three grouping keys are the sidebar's now, and are kept.
        let retired = r#""shellLayoutChosen":true,"inspectorOpen":false,"sidebarComputersExpanded":false,
            "harnessUsageExpanded":false,"harnessUsageShelfHeight":220.5,
            "boxGrouping":"tag","boxGroupingTagKey":"team",
            "collapsedComputerRepositoryGroups":["all\ntag\nteam\nweb"]"#;
        for layout in [r#""classic""#, r#""managers""#, r#""sideways""#, "7"] {
            let file = format!(r#"{{"shellLayout":{layout},{retired},"sidebarVisible":false,"panelDocked":true}}"#);
            let prefs = Prefs::parse(file.as_bytes()).unwrap();
            assert!(!prefs.sidebar_visible, "{layout}: the rest of the file is kept");
            assert!(prefs.panel_docked, "{layout}: the rest of the file is kept");
            let saved = String::from_utf8(serde_json::to_vec(&prefs).unwrap()).unwrap();
            for key in [
                "shellLayout",
                "shellLayoutChosen",
                "inspectorOpen",
                "sidebarComputersExpanded",
                "harnessUsageExpanded",
                "harnessUsageShelfHeight",
            ] {
                assert!(!saved.contains(key), "{layout}: {key} is not written back");
            }
            let again = Prefs::parse(saved.as_bytes()).unwrap();
            assert!(again.panel_docked);
            assert_eq!(again.box_grouping, Grouping::Tag, "{layout}");
            assert_eq!(again.box_grouping_tag_key.as_deref(), Some("team"), "{layout}");
            assert_eq!(again.collapsed_computer_repository_groups, ["all\ntag\nteam\nweb"], "{layout}");
        }
    }

    #[test]
    fn the_panels_dropped_position_is_read_leniently() {
        assert_eq!(Prefs::default().panel_position, None);
        let p = Prefs::parse(br#"{"panelPosition":{"x":0.25,"y":1}}"#).unwrap();
        assert_eq!(p.panel_position, Some(PanelPosition { x: 0.25, y: 1.0 }));
        assert_eq!(Prefs::parse(br#"{"panelPosition":"left"}"#).unwrap().panel_position, None);
    }

    #[test]
    fn the_panel_is_floating_at_the_top_right_unless_the_file_says_otherwise() {
        let d = Prefs::default();
        assert!(!d.panel_docked);
        assert_eq!(d.panel_corner, PanelCorner::TopRight);
        let p = Prefs::parse(br#"{"panelDocked":true,"panelCorner":"bottomLeft"}"#).unwrap();
        assert!(p.panel_docked);
        assert_eq!(p.panel_corner, PanelCorner::BottomLeft);
        let p = Prefs::parse(br#"{"panelDocked":"yes","panelCorner":"middle"}"#).unwrap();
        assert!(!p.panel_docked);
        assert_eq!(p.panel_corner, PanelCorner::TopRight);
    }

    #[test]
    fn saved_connections_load_in_order_around_bad_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        fs::write(
            &path,
            br#"{
            "sidebarVisible":false, "savedConnections":[
                {"name":"Home","endpoint":"discobox://home"},
                null,
                {"name":"Missing endpoint"},
                {"name":"Bad relay","endpoint":"discobox://bad","relayURLs":1},
                {"name":"Work","endpoint":"discobox://work","directOnly":true}
            ]
        }"#,
        )
        .unwrap();
        let prefs = Prefs::load_from(&path).unwrap();
        assert!(!prefs.sidebar_visible);
        let names: Vec<_> = prefs.saved_connections.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["Home", "Work"]);
        assert!(prefs.saved_connections[1].direct_only);
        prefs.save_to(&path).unwrap();
        assert_eq!(Prefs::load_from(&path).unwrap(), prefs);
    }

    #[test]
    fn unreadable_settings_are_backed_up_and_block_saves() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("desktop.json");
        let backup = dir.path().join("desktop.json.bak");
        let truncated = br#"{"savedConnections":["#;
        fs::write(&path, truncated).unwrap();
        let error = Prefs::load_from(&path).unwrap_err();
        assert!(error.contains("Couldn’t parse settings"));
        assert!(error.contains("Settings won’t be saved"));
        assert!(error.contains(&backup.display().to_string()));
        assert!(Prefs::default().save_to(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), truncated);
        assert_eq!(fs::read(&backup).unwrap(), truncated);

        // A later corruption gets its own backup, and a non-object root also blocks writes.
        fs::write(&path, b"[]").unwrap();
        assert!(Prefs::default().save_to(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"[]");
        assert_eq!(fs::read(&backup).unwrap(), truncated);
        assert_eq!(fs::read(dir.path().join("desktop.json.1.bak")).unwrap(), b"[]");
    }

    #[test]
    fn round_trips_through_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("desktop.json");
        let mut p = Prefs::default();
        p.saved_connections.push(ConnectionProfile {
            name: "Lab".into(),
            endpoint: "discobox://x".into(),
            relay_urls: "https://r1, https://r2".into(),
            direct_only: false,
        });
        p.pane_fractions.insert("workspace.local.b1".into(), 0.4);
        p.save_to(&file).unwrap();
        let q = Prefs::load_from(&file).unwrap();
        assert_eq!(q, p);
        assert_eq!(q.saved_connections[0].relays(), vec!["https://r1", "https://r2"]);
        assert_eq!(q.pane_fraction("workspace.local.b1"), 0.4);
        assert_eq!(q.pane_fraction("nope"), 0.55);
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"relayURLs\"") && text.contains("\"discoboxRefreshPolicy\""));
    }
}
