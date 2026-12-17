//! What a script may ask each window to do, by area.
//!
//! An area owns its actions: the enum sits beside the area's model and its `apply`, which matches
//! every variant. This file only names the areas, once per window, so an action of the Settings
//! window can't be decoded in the main one. To add an action, edit its area; to add an area, add
//! its line to the window's enum and to its `apply` here.
//!
//! In tests `ts-rs` writes every action and model to TypeScript, so `tsc -p psycho` checks the
//! scripts against the Rust definitions, and CI fails when the committed files and the Rust types
//! disagree. Requests are decoded with serde, which enforces the same types at run time.

use super::*;
use crate::app::State;
use crate::features::approvals::ApprovalsAction;
use crate::features::github::GithubAction;
use crate::features::github::settings::IdentityAction;
use crate::features::harness::HarnessAction;
use crate::features::onboarding::OnboardingAction;
use crate::settings::Settings;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

/// Everything a window's scripts may ask it to do, and the window that does it.
pub trait RootAction: DeserializeOwned + 'static {
    type Window: 'static;

    fn psycho(w: &Self::Window) -> &PsychoUi<Self>;

    /// Runs the action against the window's state.
    fn apply(self, w: &mut Self::Window, tx: Option<&mut Tx>);

    /// Called after each poll of the scripts.
    fn polled(_: &mut Self::Window) {}

    /// Decodes what a script passed to `dispatch`.
    fn decode(data: &Data) -> Result<Self, String> {
        data.decode().map_err(|e| format!("dispatch: {e}"))
    }
}

/// Everything a script may ask the main window to do: `dispatch({ type: "…", action: { op: "…" } })`.
/// Anything that doesn't decode into one of these is refused with a `TypeError`. Variants without
/// data are empty structs, because serde lets a unit variant of an internally tagged enum ignore
/// extra fields.
///
/// A script's `disabled` is presentation, not permission: each area's `apply` checks again what
/// the Rust view would have disabled.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/actions.ts"))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Activity { action: activity::ActivityAction },
    Approvals { action: ApprovalsAction },
    Asks { action: asks_page::AsksAction },
    Boxes { action: boxes::BoxesAction },
    Chat { action: chat::ChatAction },
    Commands { action: commands::CommandsAction },
    Github { action: GithubAction },
    Harness { action: HarnessAction },
    Harnesses { action: harnesses::HarnessesAction },
    Home { action: home::HomeAction },
    Managers { action: managers::ManagersAction },
    NewBox { action: new_box::NewBoxAction },
    Onboarding { action: OnboardingAction },
    Pane { action: pane::PaneAction },
    Panel { action: panel::PanelAction },
    Pool { action: pool::PoolAction },
    Rail { action: rail::RailAction },
    Services { action: inspector::ServicesAction },
    Shell { action: shell::ShellAction },
    StatusBar { action: statusbar::StatusBarAction },
    Taskboard { action: taskboard::TaskboardAction },
    Tasks { action: tasks::TasksAction },
    Work { action: work::WorkAction },
    Workspace { action: workspace::WorkspaceAction },
}

/// Runs one action from a script against `State`.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    match action {
        Action::Activity { action } => activity::apply(s, action),
        Action::Approvals { action } => s.act_approvals(action),
        Action::Asks { action } => asks_page::apply(s, action, tx),
        Action::Boxes { action } => boxes::apply(s, action, tx),
        Action::Chat { action } => chat::apply(s, action),
        Action::Commands { action } => commands::apply(s, action, tx),
        Action::Github { action } => s.act_github(action),
        Action::Harness { action } => s.act_harness(action),
        Action::Harnesses { action } => harnesses::apply(s, action),
        Action::Home { action } => home::apply(s, action),
        Action::Managers { action } => managers::apply(s, action),
        Action::NewBox { action } => new_box::apply(s, action, tx),
        Action::Onboarding { action } => s.act_onboarding(action),
        Action::Pane { action } => pane::apply(s, action, tx),
        Action::Panel { action } => panel::apply(s, action, tx),
        Action::Pool { action } => pool::apply(s, action, tx),
        Action::Rail { action } => rail::apply(s, action, tx),
        Action::Services { action } => inspector::apply(s, action, tx),
        Action::Shell { action } => shell::apply(s, action, tx),
        Action::StatusBar { action } => statusbar::apply(s, action),
        Action::Taskboard { action } => taskboard::apply(s, action, tx),
        Action::Tasks { action } => tasks::apply(s, action, tx),
        Action::Work { action } => work::apply(s, action),
        Action::Workspace { action } => workspace::apply(s, action, tx),
    }
}

impl RootAction for Action {
    type Window = State;

    fn psycho(s: &State) -> &PsychoUi<Action> {
        &s.psycho
    }

    fn apply(self, s: &mut State, tx: Option<&mut Tx>) {
        apply(s, self, tx);
    }

    #[cfg(feature = "psycho-dev")]
    fn polled(s: &mut State) {
        if let Some(notice) = dev::check(&s.psycho.script) {
            s.notice = Some(notice);
        }
    }
}

/// [`Action`] for the Settings and harness windows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/actions.ts"))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum SettingsAction {
    Catalog { action: settings::CatalogAction },
    Connections { action: settings::ConnectionsAction },
    HarnessWindow { action: harness::HarnessWindowAction },
    Identity { action: IdentityAction },
    Keybindings { action: settings::KeybindingsAction },
    Page { action: settings::PageAction },
}

/// Runs one action from a script in the Settings or harness window.
pub fn apply_settings(w: &mut Settings, action: SettingsAction, tx: Option<&mut Tx>) {
    match action {
        SettingsAction::Catalog { action } => settings::apply_catalog(w, action, tx),
        SettingsAction::Connections { action } => settings::apply_connections(w, action, tx),
        SettingsAction::HarnessWindow { action } => harness::apply(w, action, tx),
        SettingsAction::Identity { action } => w.act_identity(action),
        SettingsAction::Keybindings { action } => settings::apply_keybindings(w, action, tx),
        SettingsAction::Page { action } => settings::apply_page(w, action, tx),
    }
}

impl RootAction for SettingsAction {
    type Window = Settings;

    fn psycho(w: &Settings) -> &PsychoUi<SettingsAction> {
        &w.psycho
    }

    fn apply(self, w: &mut Settings, tx: Option<&mut Tx>) {
        apply_settings(w, self, tx);
    }
}
