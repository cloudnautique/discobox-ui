//! Home of the new shell (docs/design/new-shell/SPEC.md §5), drawn by `psycho/shell/home.tsx`:
//! where the harness stands first, then the managers, or, before the first, the way in. Home
//! has no actions of its own: its buttons are the sidebar's (`ShellNewManager`, `ShellInbox`,
//! `SelectBox`, `HarnessesTab`).

use super::boxes::BoxKey;
use crate::app::State;
use crate::app::harness_check::Outcome;
use crate::app::managers;
use crate::app::shell::{Health, Page};
use serde::Serialize;

/// A manager's card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeManager {
    pub key: BoxKey,
    pub name: String,
    pub initials: String,
    /// `managerSubtitle`.
    pub subtitle: String,
    /// `managerStatus`: *Stopped*, *Waiting for you* or *Watching*.
    pub status: String,
    pub attention: bool,
}

/// The harness new managers run.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeHarness {
    pub name: String,
    /// *Checked · runs new managers*, or *Signed in · not checked yet · runs new managers*.
    pub note: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeModel {
    /// `loading`, `unreadable` (this sign-in can't list harnesses), `firstRun` (no managers yet),
    /// `ready` or `noHarness` (managers, none set up).
    pub state: String,
    /// The harness that is set up, when one is.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<HomeHarness>,
    pub managers: Vec<HomeManager>,
    /// Requests waiting, across the computers in scope.
    pub needs: u32,
}

/// Home is the page showing: chosen from the sidebar, or what is left when no box is open.
pub fn shown(s: &State) -> bool {
    s.managers_shell() && matches!(s.shell.page, Page::Home | Page::Box) && s.selected_box().is_none()
}

/// The set-up harness new managers run: the default if it is set up, else the first that is.
fn harness(s: &State) -> Option<HomeHarness> {
    let mut first = None;
    for h in s.scoped_hosts().filter(|h| h.connection.is_connected()) {
        let Some(state) = s.shell.configs(&h.id) else { continue };
        for c in state.configs.iter().flatten().filter(|c| c.configured != Some(false)) {
            let is_default = state.default.as_deref() == Some(&c.id);
            let checked = s.harness_check(&h.id, &c.id).is_some_and(|c| c.outcome == Outcome::Passed);
            let note = format!(
                "{}{}",
                if checked { "Checked" } else { "Signed in \u{b7} not checked yet" },
                if is_default { " \u{b7} runs new managers" } else { "" }
            );
            let found = HomeHarness { name: c.name.clone(), note };
            if is_default {
                return Some(found);
            }
            first.get_or_insert(found);
        }
    }
    first
}

pub fn model(s: &State) -> HomeModel {
    let tree = managers::derive(s.scoped_hosts());
    let managers: Vec<HomeManager> = tree
        .managers
        .iter()
        .map(|m| {
            let header = super::managers::header(s, m.host, m.b);
            HomeManager {
                key: BoxKey::of(m.host, m.b),
                name: m.b.title().to_owned(),
                initials: super::workspace::initials(m.b.title()),
                subtitle: super::managers::subtitle(m.b),
                status: header.status,
                attention: header.attention,
            }
        })
        .collect();
    let harness = harness(s);
    let state = match (s.harness_health(), managers.is_empty()) {
        (Health::Loading, _) => "loading",
        (Health::Unreadable, _) => "unreadable",
        (_, true) => "firstRun",
        (Health::None, false) => "noHarness",
        (Health::Ready, false) => "ready",
    };
    HomeModel {
        state: state.into(),
        harness,
        managers,
        needs: s.scoped_hosts().map(|h| s.approvals.host_items(&h.id).count() as u32).sum(),
    }
}
