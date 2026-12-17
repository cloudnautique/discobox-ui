//! The harness window's body (`psycho/settings/harness.tsx`): a harness's saved login and
//! configuration, saving changes from a box, and the review of those changes. Part of the
//! `settings` area; the window's title, subtitle and footer buttons (Save changes, Discard, Check
//! again, Refresh saved state, Done) stay Rust (src/ui/settings/harness.rs).

use crate::harness_diff;
use crate::harness_management::Manager;
use crate::settings::Settings;
use rune::{PopupItem, PopupMenu, Tx};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Which body the window shows.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub enum HarnessPage {
    Overview,
    Review,
    Discard,
}

/// What the last save or discard came back as.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Receipt {
    Saved,
    Discarded,
    SavedHandoffPending,
    SavedHandoffSuperseded,
    Unknown,
}

/// A saved login's kind, which picks its status and description.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub enum LoginKind {
    RefreshableOauth,
    Oauth,
    Credential,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SavedLogin {
    /// Its disclosure's key, `binding-<id>`.
    pub key: String,
    /// The secret's name or id; none shows "Saved credential".
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub kind: LoginKind,
    pub env_var: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    pub expanded: bool,
}

/// One file of the configuration; its content only while it's expanded.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ConfigFile {
    pub key: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
}

/// Saved files, personal overrides or bundle defaults.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub enum FileGroupKind {
    ConfiguredFiles,
    FileOverrides,
    Files,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
pub struct FileGroup {
    pub group: FileGroupKind,
    pub files: Vec<ConfigFile>,
}

/// The harness's saved state, once its details have arrived.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessDetails {
    pub logins: Vec<SavedLogin>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
    pub groups: Vec<FileGroup>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bundle: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// New boxes get Discobox API access by default (this app's preference).
    pub manager_default: bool,
    /// Make Default shows, and whether it's pressable.
    pub show_make_default: bool,
    pub make_default_enabled: bool,
}

/// A login a save would share.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LoginChange {
    /// The account or variable; none shows "Shared login".
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Its type; `oauth` shows as "Refreshable OAuth".
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub env_name: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// The shared logins it replaces.
    pub replaces: Vec<String>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub enum FileFlag {
    Removed,
    RestoresBaseline,
    Added,
    Modified,
}

/// How a file is delivered, shown when it changed or the file is new.
#[derive(Clone, Copy, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Delivery {
    pub create_only: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub previous: Option<bool>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub enum LineChange {
    Same,
    Removed,
    Added,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
pub struct DiffLine {
    pub change: LineChange,
    pub text: String,
}

/// An expanded file's comparison: changed lines, or both versions whole when it's too large.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(tag = "diff", rename_all = "camelCase")]
pub enum Diff {
    Lines { lines: Vec<DiffLine> },
    Whole { before: String, after: String },
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct FileChange {
    pub key: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub flag: FileFlag,
    pub shadowed: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery: Option<Delivery>,
    pub expanded: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<Diff>,
}

/// The changes a box reported.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessReview {
    /// The server's state for them (`pending`, `saved-handoff-pending`, `unsupported`, …).
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    pub can_save: bool,
    pub can_discard: bool,
    pub logins: Vec<LoginChange>,
    pub files: Vec<FileChange>,
    pub diagnostics: Vec<String>,
    pub reviewed: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessModel {
    pub page: HarnessPage,
    pub name: String,
    pub computer: String,
    pub project: String,
    /// The chosen source box's name.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// Busy, or the computer reconnected: nothing in the body is pressable.
    pub blocked: bool,
    pub busy: bool,
    /// The computer disconnected or reconnected since the window opened.
    pub stale: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// A harness on an older server, which can't save from a box.
    pub legacy: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub receipt: Option<Receipt>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<HarnessDetails>,
    /// Running boxes to save from.
    pub has_sources: bool,
    /// The demo can create a box to sign in.
    pub demo: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<HarnessReview>,
}

fn entries<'a>(value: &'a Value, key: &str) -> &'a [Value] {
    value[key].as_array().map_or(&[], Vec::as_slice)
}

fn string(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().filter(|s| !s.is_empty()).map(str::to_owned)
}

/// The chosen source box's name.
pub fn source_name(m: &Manager) -> Option<&str> {
    m.source.as_ref().and_then(|id| m.sources.iter().find(|b| &b.0 == id)).map(|b| b.1.as_str())
}

pub fn model(w: &Settings) -> Option<HarnessModel> {
    let m = w.harness_manager.current.as_ref()?;
    let page = if m.confirm_discard {
        HarnessPage::Discard
    } else if m.preview.is_some() {
        HarnessPage::Review
    } else {
        HarnessPage::Overview
    };
    let blocked = m.busy || !w.harness_current();
    let receipt = m.receipt.as_ref().map(|r| match r["state"].as_str() {
        Some("saved") => Receipt::Saved,
        Some("discarded") => Receipt::Discarded,
        Some("saved-handoff-pending") => Receipt::SavedHandoffPending,
        Some("saved-handoff-superseded") => Receipt::SavedHandoffSuperseded,
        _ => Receipt::Unknown,
    });
    Some(HarnessModel {
        page,
        name: m.name.clone(),
        computer: m.computer.clone(),
        project: m.project().to_owned(),
        source: source_name(m).map(str::to_owned),
        blocked,
        busy: m.busy,
        stale: !w.harness_current(),
        error: m.error.clone(),
        legacy: m.legacy(),
        receipt,
        details: (!m.details.is_null()).then(|| details(w, m, blocked)),
        has_sources: !m.sources.is_empty(),
        demo: w.catalog_project().is_some_and(|project| project.client.is_demo()),
        review: (page == HarnessPage::Review).then(|| review(m)),
    })
}

fn details(w: &Settings, m: &Manager, blocked: bool) -> HarnessDetails {
    let config = &m.details["harness"];
    let logins = entries(&m.details, "bindings")
        .iter()
        .map(|binding| {
            let secret = entries(&m.details, "secrets").iter().find(|candidate| candidate["id"] == binding["secretId"]);
            let oauth = secret.is_some_and(|secret| secret["type"] == "oauth");
            let refreshable = oauth && secret.is_some_and(|secret| secret["oauth"]["refreshable"] == true);
            let id = string(binding, "bindingId").or_else(|| string(binding, "envVar")).unwrap_or_default();
            let key = format!("binding-{id}");
            SavedLogin {
                expanded: m.expanded.as_deref() == Some(key.as_str()),
                key,
                name: string(binding, "secretName").or_else(|| string(binding, "secretId")),
                kind: if refreshable {
                    LoginKind::RefreshableOauth
                } else if oauth {
                    LoginKind::Oauth
                } else {
                    LoginKind::Credential
                },
                env_var: string(binding, "envVar").unwrap_or_default(),
                expires_at: string(binding, "expiresAt"),
            }
        })
        .collect();
    let groups = [
        (FileGroupKind::ConfiguredFiles, "configuredFiles"),
        (FileGroupKind::FileOverrides, "fileOverrides"),
        (FileGroupKind::Files, "files"),
    ]
    .into_iter()
    .map(|(group, name)| FileGroup {
        group,
        files: entries(config, name)
            .iter()
            .enumerate()
            .map(|(i, file)| {
                let key = format!("{name}-{i}");
                let expanded = m.expanded.as_deref() == Some(key.as_str());
                ConfigFile {
                    key,
                    path: string(file, "path"),
                    content: expanded.then(|| file["content"].as_str().unwrap_or_default().to_owned()),
                }
            })
            .collect(),
    })
    .collect();
    HarnessDetails {
        logins,
        notice: string(&m.details, "notice"),
        groups,
        bundle: string(config, "bundle"),
        extends: string(config, "extends"),
        image: string(config, "image"),
        manager_default: w.harness_default_enabled(),
        show_make_default: !w.harness_is_default(),
        make_default_enabled: !(blocked || w.catalog.busy || config["configured"] == false),
    }
}

fn review(m: &Manager) -> HarnessReview {
    let changes = m.changes();
    let logins = entries(changes, "credentials")
        .iter()
        .map(|credential| LoginChange {
            account: string(credential, "account").or_else(|| string(credential, "envName")),
            provider: string(credential, "provider"),
            kind: string(credential, "type"),
            env_name: string(credential, "envName"),
            expires_at: string(credential, "expiresAt"),
            replaces: entries(&m.details, "bindings")
                .iter()
                .filter(|b| b["envVar"] == credential["envName"])
                .filter_map(|b| string(b, "secretName"))
                .collect(),
        })
        .collect();
    let files = entries(changes, "files")
        .iter()
        .enumerate()
        .map(|(i, file)| {
            let key = format!("change-{i}");
            let expanded = m.expanded.as_deref() == Some(key.as_str());
            let flag = match (file["remove"] == true, file["previous"].is_null(), file["file"].is_null()) {
                (true, _, true) => FileFlag::Removed,
                (true, _, false) => FileFlag::RestoresBaseline,
                (false, true, _) => FileFlag::Added,
                _ => FileFlag::Modified,
            };
            let delivery = (file["previous"]["createOnly"] != file["file"]["createOnly"] || file["previous"].is_null())
                .then(|| Delivery {
                    create_only: file["file"]["createOnly"] == true,
                    previous: (!file["previous"].is_null()).then(|| file["previous"]["createOnly"] == true),
                });
            let diff = expanded.then(|| {
                let before = file["previous"]["content"].as_str().unwrap_or_default();
                let after = file["file"]["content"].as_str().unwrap_or_default();
                match harness_diff::compare(before, after) {
                    Some(lines) => Diff::Lines {
                        lines: lines
                            .into_iter()
                            .map(|(change, text)| DiffLine {
                                change: match change {
                                    harness_diff::Change::Same => LineChange::Same,
                                    harness_diff::Change::Removed => LineChange::Removed,
                                    harness_diff::Change::Added => LineChange::Added,
                                },
                                text: text.to_owned(),
                            })
                            .collect(),
                    },
                    None => Diff::Whole { before: before.to_owned(), after: after.to_owned() },
                }
            });
            FileChange {
                key,
                path: string(file, "path"),
                flag,
                shadowed: file["shadowed"] == true,
                delivery,
                expanded,
                diff,
            }
        })
        .collect();
    HarnessReview {
        state: changes["state"].as_str().map(str::to_owned),
        can_save: m.can_save(),
        can_discard: m.can_discard(),
        logins,
        files,
        diagnostics: entries(changes, "diagnostics").iter().filter_map(|d| string(d, "message")).collect(),
        reviewed: m.reviewed,
    }
}

/// The keys of the disclosures the body shows.
fn sections(model: &HarnessModel) -> Vec<&str> {
    let mut keys = Vec::new();
    if let Some(d) = &model.details {
        keys.extend(d.logins.iter().map(|l| l.key.as_str()));
        keys.extend(d.groups.iter().flat_map(|g| g.files.iter().map(|f| f.key.as_str())));
    }
    if let Some(r) = &model.review {
        keys.extend(r.files.iter().map(|f| f.key.as_str()));
    }
    keys
}

/// What a script may ask of the harness window's body (`SettingsAction::HarnessWindow`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnessWindow.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum HarnessWindowAction {
    ToggleSection {
        key: String,
    },
    ToggleManagerDefault {},
    MakeDefault {},
    SourceMenu {},
    OpenSource {},
    /// Review changes, or Check box update after a save whose box update is pending.
    Review {},
    NewBox {},
    ToggleReviewed {},
}

/// Runs a harness window action, re-checked against what the body shows.
pub fn apply(w: &mut Settings, action: HarnessWindowAction, tx: Option<&mut Tx>) {
    let Some(model) = model(w) else { return };
    let overview = model.page == HarnessPage::Overview;
    let ready = !model.blocked && model.source.is_some();
    match action {
        HarnessWindowAction::ToggleSection { key } => {
            if sections(&model).contains(&key.as_str()) {
                let m = w.harness_manager.current.as_mut().expect("a harness is open");
                m.expanded = (m.expanded.as_deref() != Some(key.as_str())).then_some(key);
            }
        }
        // `toggle_harness_manager_default` also refuses a legacy harness, busy or stale.
        HarnessWindowAction::ToggleManagerDefault {} => {
            if overview && !model.blocked {
                w.toggle_harness_manager_default();
            }
        }
        HarnessWindowAction::MakeDefault {} => {
            if overview && model.details.as_ref().is_some_and(|d| d.show_make_default && d.make_default_enabled) {
                let id = w.harness_manager.current.as_ref().expect("a harness is open").id.clone();
                w.make_default_harness(id);
            }
        }
        HarnessWindowAction::SourceMenu {} => {
            if overview
                && !model.blocked
                && model.has_sources
                && let Some(tx) = tx
            {
                source_menu(w, tx);
            }
        }
        HarnessWindowAction::OpenSource {} => {
            let enabled = if overview { ready } else { model.page == HarnessPage::Review && !model.blocked };
            if enabled {
                w.open_harness_source();
            }
        }
        HarnessWindowAction::Review {} => {
            let pending = model.receipt == Some(Receipt::SavedHandoffPending);
            if overview && !model.blocked && (ready && !model.legacy || pending) {
                w.review_harness();
            }
        }
        // `new_box_for_managed_harness` also refuses anything but the demo.
        HarnessWindowAction::NewBox {} => {
            if overview && !model.blocked && !model.legacy {
                w.new_box_for_managed_harness();
            }
        }
        HarnessWindowAction::ToggleReviewed {} => {
            if !model.blocked && model.review.as_ref().is_some_and(|r| r.can_save) {
                let m = w.harness_manager.current.as_mut().expect("a harness is open");
                m.reviewed = !m.reviewed;
            }
        }
    }
}

/// The running boxes to save from, the chosen one checked.
fn source_menu(w: &Settings, tx: &mut Tx) {
    let Some(m) = w.harness_manager.current.as_ref() else { return };
    let mut menu = PopupMenu::new();
    for (id, name) in &m.sources {
        menu = menu.item(PopupItem::new(id.clone(), name.clone()).checked(m.source.as_ref() == Some(id)));
    }
    tx.popup_menu(menu, "harness-source", |w: &mut Settings, pick, _| {
        if let Some(id) = pick {
            w.choose_harness_source(id.to_owned());
        }
    });
}
