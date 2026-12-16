//! The New box sheet, drawn by `psycho/newbox/view.tsx`: the destination, repository, prompt,
//! manager access and secrets, and the footer's health, error and blocker.
//!
//! Rust keeps the draft and decides what is enabled and what blocks Create (`NewBox`); the script
//! lays it out. The modal sheet, the text fields (they edit text) and the Create button (the
//! sheet's default button) stay Rust and are placed by name (`slot`), and the five menus are Rust
//! popups that a press opens through `NewBoxAction::Menu`. Creating a box goes through `CreateBox`.

use crate::app::State;
use crate::features::new_box::{ManagerAccess, NewBox, SecretDraft, recent_repositories, repository_choice};
use crate::keys::{AppAction, display};
use rune::{PopupItem, PopupMenu, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use std::hash::{Hash, Hasher};

/// A menu button on the sheet. Each opens a Rust popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub enum NewBoxPicker {
    Computer,
    Pool,
    Harness,
    /// Recent repositories, beside the repository field.
    Repositories,
    Manager,
}

impl NewBoxPicker {
    /// The button's key, which is also the popup's.
    fn key(self) -> &'static str {
        match self {
            NewBoxPicker::Computer => "new-box-computer",
            NewBoxPicker::Pool => "new-box-pool",
            NewBoxPicker::Harness => "new-box-harness",
            NewBoxPicker::Repositories => "new-box-repositories",
            NewBoxPicker::Manager => "new-box-manager",
        }
    }
}

/// A menu button: what it shows and whether it can be pressed.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NewBoxMenuButton {
    pub title: String,
    pub disabled: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NewBoxManager {
    pub menu: NewBoxMenuButton,
    /// The harness uses the legacy API, which can't grant API access at launch.
    pub legacy: bool,
    /// Creating the box also enables its Discobox API access.
    pub enabled: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NewBoxSecrets {
    /// The card is open.
    pub open: bool,
    /// The ids of the secret drafts, in order. Their fields are slots (`environment-<id>`,
    /// `host-<id>`, `token-<id>`).
    pub ids: Vec<u32>,
    pub can_add: bool,
}

/// The pool's readings under Details.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NewBoxReadings {
    pub memory: String,
    pub cpu: String,
    pub cpu_capacity: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NewBoxResources {
    /// The one-line health: `12.0 GiB data disk available`, `Pool cannot accept a new box`, …
    pub title: String,
    /// The health title is a warning, and each message follows it.
    pub messages: Vec<String>,
    /// Why the pool's reports couldn't be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub pool_error: Option<String>,
    pub open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub readings: Option<NewBoxReadings>,
    /// Manage Resources… can't open while the sheet loads or creates.
    pub manage_disabled: bool,
}

/// Why Create is unavailable, when the health line doesn't already say so.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NewBoxStatus {
    pub reason: String,
    /// Loading or creating: shown with a spinner.
    pub busy: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NewBoxModel {
    /// The window's height, which the form's height follows.
    pub window_height: u32,
    /// The New Box shortcut, as the keycap shows it.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub shortcut: Option<String>,
    pub computer: NewBoxMenuButton,
    pub pool: NewBoxMenuButton,
    pub harness: NewBoxMenuButton,
    /// Recent repositories: its title is fixed, so only whether it can be pressed.
    pub repositories_disabled: bool,
    /// The prompt's field has focus, which the box around it shows.
    pub prompt_focused: bool,
    pub manager: NewBoxManager,
    pub secrets: NewBoxSecrets,
    /// A box is being created: nothing on the form can change.
    pub creating: bool,
    pub resources: NewBoxResources,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub status: Option<NewBoxStatus>,
    /// What the text fields show (text, caret, focus), so typing renders again. A token's text is
    /// never hashed, only its length.
    #[cfg_attr(test, ts(skip))]
    #[serde(skip)]
    pub fields: u64,
    /// The Create button's title (Rust draws it: it is the sheet's default button).
    pub create_title: String,
    /// Nothing blocks creating the box.
    pub can_create: bool,
}

fn computers(s: &State) -> impl Iterator<Item = &crate::app::Host> {
    s.hosts.iter().filter(|h| h.connection().is_connected())
}

fn disabled(s: &State, d: &NewBox, picker: NewBoxPicker) -> bool {
    match picker {
        NewBoxPicker::Computer => computers(s).next().is_none() || d.creating,
        NewBoxPicker::Pool => d.loading || d.creating || d.catalog.pools.is_empty(),
        NewBoxPicker::Harness => d.loading || d.creating || d.catalog.harness_configs.is_empty(),
        NewBoxPicker::Repositories => d.creating,
        NewBoxPicker::Manager => d.harness().is_none() || d.harness().is_some_and(|h| h.legacy()) || d.creating,
    }
}

/// The Manager access choices, by id.
const MANAGER: [(&str, ManagerAccess); 3] =
    [("default", ManagerAccess::Default), ("off", ManagerAccess::Off), ("on", ManagerAccess::On)];

fn manager_title(s: &State, choice: &str) -> String {
    match choice {
        "off" => "Off for this task".into(),
        "on" => "Enable for this task".into(),
        _ if s.new_box_default_manager() => "Harness default · Enabled".into(),
        _ => "Harness default · Off".into(),
    }
}

fn harness_title(d: &NewBox, h: &crate::features::new_box::Harness) -> String {
    if Some(&h.id) == d.catalog.default_harness_id.as_ref() { format!("{} · Default", h.name) } else { h.name.clone() }
}

/// The menu a button opens.
fn choices(s: &State, d: &NewBox, picker: NewBoxPicker) -> Vec<PopupItem> {
    match picker {
        NewBoxPicker::Computer => computers(s)
            .map(|h| PopupItem::new(h.id().to_owned(), h.name().to_owned()).checked(d.host == h.id()))
            .collect(),
        NewBoxPicker::Pool => std::iter::once(PopupItem::new("", "Automatic placement").checked(d.pool.is_empty()))
            .chain(
                d.catalog
                    .pools
                    .iter()
                    .map(|pool| PopupItem::new(pool.id.clone(), pool.name.clone()).checked(d.pool == pool.id)),
            )
            .collect(),
        NewBoxPicker::Harness => d
            .catalog
            .harness_configs
            .iter()
            .map(|h| {
                let suffix = if Some(&h.id) == d.catalog.default_harness_id.as_ref() { " · Default" } else { "" };
                let unavailable = if h.configured() { "" } else { " — not configured" };
                PopupItem::new(h.id.clone(), format!("{}{suffix}{unavailable}", h.name))
                    .checked(d.harness == h.id)
                    .enabled(h.configured())
            })
            .collect(),
        NewBoxPicker::Repositories => {
            let current = s.selected_box().filter(|(h, _)| h.id() == d.host).and_then(|(_, b)| repository_choice(b));
            let mut choices = Vec::new();
            if let Some((source, title)) = &current {
                choices.push(PopupItem::new("current-heading", "Current repository").enabled(false));
                choices.push(PopupItem::new(*source, title.clone()).checked(d.repository.text == *source));
            }
            if let Some(h) = s.host(&d.host) {
                let recent: Vec<_> = recent_repositories(h)
                    .into_iter()
                    .filter(|(source, _)| current.as_ref().is_none_or(|(current, _)| current != source))
                    .collect();
                if !recent.is_empty() {
                    choices
                        .push(PopupItem::new("recent-heading", "Recent repositories on this computer").enabled(false));
                    choices.extend(
                        recent
                            .into_iter()
                            .map(|(source, title)| PopupItem::new(source, title).checked(d.repository.text == source)),
                    );
                }
            }
            if choices.is_empty() {
                choices.push(PopupItem::new("empty", "No recent repositories on this computer").enabled(false));
            }
            choices.push(PopupItem::new("", "No repository"));
            choices
        }
        NewBoxPicker::Manager => MANAGER
            .iter()
            .map(|(id, choice)| PopupItem::new(*id, manager_title(s, id)).checked(*choice == d.manager))
            .collect(),
    }
}

/// What a pick in a menu does. A draft that closed meanwhile ignores it.
fn pick(s: &mut State, picker: NewBoxPicker, id: &str, tx: &mut Tx) {
    match picker {
        NewBoxPicker::Computer => {
            if s.new_box.as_ref().is_some_and(|d| d.host != id) {
                s.choose_new_box_host(id);
                tx.focus(crate::ui::new_box::initial_field(s), false);
            }
        }
        NewBoxPicker::Pool => {
            if let Some(d) = &mut s.new_box {
                d.pool = id.into();
            }
        }
        NewBoxPicker::Harness => {
            if let Some(d) = &mut s.new_box {
                d.harness = id.into();
                d.manager = ManagerAccess::Default;
            }
        }
        NewBoxPicker::Repositories => {
            if let Some(d) = &mut s.new_box {
                d.repository = TextEdit::new(id);
                tx.focus("new-box-prompt", false);
            }
        }
        NewBoxPicker::Manager => {
            if let Some(d) = &mut s.new_box {
                d.manager = MANAGER.iter().find(|(choice, _)| *choice == id).map_or(ManagerAccess::Default, |m| m.1);
            }
        }
    }
}

/// The text a field shows, for the model's hash.
fn hash_edit(h: &mut impl Hasher, edit: &TextEdit) {
    (&edit.text, edit.anchor, edit.focus, edit.focused).hash(h);
}

/// A secret draft's fields. The token is never hashed, only how long it is.
fn hash_secret(h: &mut impl Hasher, secret: &SecretDraft) {
    hash_edit(h, &secret.environment);
    hash_edit(h, &secret.host);
    (secret.token.text.len(), secret.token.anchor, secret.token.focus, secret.token.focused).hash(h);
}

pub fn model(s: &State, d: &NewBox, window_height: f32) -> NewBoxModel {
    let blocker = s.new_box_blocker();
    let health = d.health();
    let legacy = d.harness().is_some_and(|h| h.legacy());
    let create_title = if s.new_box_manager() { "Create Manager Task" } else { "Create Task" };
    let can_create = blocker.is_none();
    let status = blocker
        .filter(|reason| !health.blocked || *reason != health.title)
        .map(|reason| NewBoxStatus { reason, busy: d.loading || d.creating });
    let readings = d.pool().filter(|_| d.show_resources).map(|pool| NewBoxReadings {
        memory: crate::resources::bytes(crate::resources::number(&pool.resources["memory"]["availableBytes"])),
        cpu: crate::resources::cpu(crate::resources::number(&pool.resources["total"]["cpuVcpus"])),
        cpu_capacity: crate::resources::cpu(pool.cpu_capacity()),
    });
    let mut fields = std::hash::DefaultHasher::new();
    hash_edit(&mut fields, &d.repository);
    hash_edit(&mut fields, &d.prompt);
    d.secrets.iter().for_each(|secret| hash_secret(&mut fields, secret));
    let button = |picker, title: String| NewBoxMenuButton { title, disabled: disabled(s, d, picker) };
    let default = manager_title(s, "default");
    NewBoxModel {
        window_height: window_height.max(0.0) as u32,
        shortcut: s.shortcuts.0.get(&AppAction::NewBox).filter(|v| !v.is_empty()).map(|spec| display(spec)),
        computer: button(NewBoxPicker::Computer, s.host(&d.host).map_or("Choose a computer", |h| h.name()).to_owned()),
        pool: button(
            NewBoxPicker::Pool,
            d.catalog.pools.iter().find(|pool| pool.id == d.pool).map_or("Automatic placement", |p| &p.name).to_owned(),
        ),
        harness: button(
            NewBoxPicker::Harness,
            d.harness().map_or_else(|| "Choose a harness".into(), |h| harness_title(d, h)),
        ),
        repositories_disabled: disabled(s, d, NewBoxPicker::Repositories),
        prompt_focused: d.prompt.focused,
        manager: NewBoxManager {
            menu: button(
                NewBoxPicker::Manager,
                MANAGER
                    .iter()
                    .find(|(_, choice)| *choice == d.manager)
                    .map_or(default.clone(), |(id, _)| manager_title(s, id)),
            ),
            legacy,
            enabled: s.new_box_manager(),
        },
        secrets: NewBoxSecrets {
            open: d.show_secrets,
            ids: d.secrets.iter().map(|secret| secret.id as u32).collect(),
            can_add: d.secrets.len() < 16,
        },
        creating: d.creating,
        resources: NewBoxResources {
            title: health.title,
            messages: health.messages,
            pool_error: d.catalog.pool_error.clone(),
            open: d.show_resources,
            readings,
            manage_disabled: d.creating || d.loading,
        },
        error: d.error.clone(),
        status,
        fields: fields.finish(),
        create_title: create_title.into(),
        can_create,
    }
}

/// What a script may ask of the New box sheet (`Action::NewBox`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/newBox.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum NewBoxAction {
    Close {},
    /// Opens one of the sheet's Rust menus (computer, pool, harness, recent repositories,
    /// manager access).
    Menu {
        picker: NewBoxPicker,
    },
    ToggleSecrets {},
    AddSecret {},
    RemoveSecret {
        id: u32,
    },
    ToggleResources {},
    ManageResources {},
}

/// Runs a New box request. Each one checks again what the view disables (a box being created,
/// a catalog still loading, a legacy harness) and does nothing when the sheet is closed.
pub fn apply(s: &mut State, action: NewBoxAction, tx: Option<&mut Tx>) {
    let Some(d) = &s.new_box else { return };
    let (creating, loading) = (d.creating, d.loading);
    match action {
        NewBoxAction::Close {} => s.close_new_box(),
        NewBoxAction::Menu { picker } => {
            if disabled(s, d, picker) {
                return;
            }
            let Some(tx) = tx else { return };
            let menu = choices(s, d, picker).into_iter().fold(PopupMenu::new(), PopupMenu::item);
            tx.popup_menu(menu, picker.key(), move |s: &mut State, picked, tx| {
                if let Some(id) = picked {
                    pick(s, picker, id, tx);
                }
            });
        }
        NewBoxAction::ToggleSecrets {} => {
            if !creating {
                edit(s, |d| d.show_secrets ^= true);
            }
        }
        NewBoxAction::AddSecret {} => {
            if d.show_secrets {
                edit(s, NewBox::add_secret);
            }
        }
        NewBoxAction::RemoveSecret { id } => {
            if !creating {
                edit(s, |d| d.secrets.retain(|secret| secret.id != u64::from(id)));
            }
        }
        NewBoxAction::ToggleResources {} => {
            if !creating {
                edit(s, |d| d.show_resources ^= true);
            }
        }
        NewBoxAction::ManageResources {} => {
            if !creating && !loading {
                s.open_new_box_resources();
            }
        }
    }
}

fn edit(s: &mut State, f: impl FnOnce(&mut NewBox)) {
    if let Some(d) = &mut s.new_box {
        f(d);
    }
}
