//! The Harnesses page of the new shell (docs/design/new-shell/SPEC.md §6), drawn by
//! `psycho/harnesses/harnesses.tsx`: a card per harness a computer offers, with the one new
//! managers run, the check and its steps. Usage, the page's other tab, is `usage_page`.

use super::usage::Number;
use super::usage_card::resets;
use crate::app::State;
use crate::features::harness::{Outcome, STEPS};
use crate::features::shell::{HarnessTab, Page};
use crate::features::usage::card;
use serde::{Deserialize, Serialize};

/// One of the check's four steps.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CheckStep {
    pub title: String,
    /// `done`, `now`, `next` or `failed`.
    pub state: String,
    /// What the step saw, once it has.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessCard {
    pub host: String,
    pub id: String,
    pub name: String,
    /// Which agent it runs, for its icon.
    pub agent: crate::features::harness::AgentKind,
    /// The computer it is on, when more than one is in scope.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// *Not set up*, or how it is signed in (*Signed in (saved login)*, *Uses a credential*, *No
    /// sign-in needed*, *Not signed in*, *Sign-in unknown*) and where its check stands.
    pub status: String,
    /// There is a saved login to forget: *Sign out* shows only then.
    pub can_sign_out: bool,
    /// It has no sign-in yet: *Sign in* (*Set up*, for one that isn't set up).
    pub can_sign_in: bool,
    /// Its saved login is expired or was refused: the button says *Sign in again*.
    pub sign_in_again: bool,
    /// A sign-in for it is under way: the button goes back to it.
    pub signing_in: bool,
    pub is_default: bool,
    pub set_up: bool,
    /// The steps, once a check has been run.
    pub steps: Vec<CheckStep>,
    pub checking: bool,
    /// Why the last check failed, or what went wrong removing its box.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    pub making_default: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessesPageModel {
    pub tab: HarnessTab,
    /// The Usage tab's cards, when it is the open tab.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub usage: Option<UsagePageModel>,
    /// The harnesses are read.
    pub loaded: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// *Make default* didn't take.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_error: Option<String>,
    pub cards: Vec<HarnessCard>,
    /// Cards across: as many as fit at the window's width, so each row is even.
    pub columns: u32,
    /// A *Getting started* box is already there (tag `onboarding`): its name, to resume it instead
    /// of starting another.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
    pub animate: bool,
}

/// One quota window of a limit card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LimitWindow {
    /// *5-hour window*, *Weekly*, or the window's own title.
    pub title: String,
    /// Used, from 0 to 1.
    #[cfg_attr(test, ts(type = "number"))]
    pub used: Number,
    /// `38%`.
    pub percent: String,
    /// *resets in 3 hr*.
    pub reset: String,
    pub hot: bool,
}

/// One harness that reports usage.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LimitCard {
    pub name: String,
    /// Which agent it runs, for its icon.
    pub agent: crate::features::harness::AgentKind,
    /// The computer, when more than one is in scope, and how old the reading is.
    pub by: String,
    pub windows: Vec<LimitWindow>,
    /// *Close to its 5-hour limit*, *Close to its weekly limit* or *Fine*.
    pub verdict: String,
    pub close: bool,
}

/// A harness with nothing to show, and whether it still needs setting up.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NoUsage {
    pub name: String,
    pub set_up: bool,
    /// How it is signed in, in the Harnesses page's words (*Signed in (saved login)*, *Uses a
    /// credential*, *No sign-in needed*, *Not signed in*, *Sign-in unknown*): a harness is never
    /// called signed in because it has a config.
    pub sign_in: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsagePageModel {
    pub cards: Vec<LimitCard>,
    pub none: Vec<NoUsage>,
    /// A read is backing off: *Refresh delayed*, with its reason.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delayed: Option<String>,
}

/// The 5-hour window closes at 75%, the weekly one at 90% (SPEC §7).
fn verdict(windows: &[crate::features::usage::Window]) -> (String, bool) {
    let used = |title: &str| windows.iter().find(|w| w.title == title).map(|w| w.used);
    let session = used("5-hour window").or_else(|| windows.first().map(|w| w.used));
    let week = used("Weekly").or_else(|| windows.get(1).map(|w| w.used));
    if session.is_some_and(|u| card::is_close(card::FIVE_HOUR, u)) {
        ("Close to its 5-hour limit".into(), true)
    } else if week.is_some_and(|u| card::is_close("Weekly", u)) {
        ("Close to its weekly limit".into(), true)
    } else {
        ("Fine".into(), false)
    }
}

pub(super) fn usage_page(s: &State) -> UsagePageModel {
    let now = crate::features::usage::unix_now();
    let hosts: Vec<_> = s.scoped_hosts().filter(|h| h.connection().is_connected()).collect();
    let many = hosts.len() > 1;
    let mut cards = Vec::new();
    let mut none = Vec::new();
    let mut delayed = None;
    for h in hosts {
        let computer = s.usage.computers().get(h.id());
        delayed = delayed.or_else(|| computer.and_then(|c| c.error.clone()));
        let Some(configs) = s.harness.configs(h.id()).and_then(|c| c.configs().as_ref()) else { continue };
        for c in configs {
            let reading =
                computer.and_then(|computer| computer.snapshot.readings.get(&c.id)).filter(|r| !r.windows.is_empty());
            let Some(reading) = reading else {
                none.push(NoUsage {
                    name: if many { format!("{} · {}", c.name, h.name()) } else { c.name.clone() },
                    set_up: c.configured != Some(false),
                    sign_in: s.harness_login(h.id(), c).title().to_owned(),
                });
                continue;
            };
            let age = crate::ui::usage::reading_age(now.saturating_sub(reading.timestamp).max(0), false);
            let (verdict, close) = verdict(&reading.windows);
            cards.push(LimitCard {
                name: c.name.clone(),
                agent: crate::features::harness::AgentKind::of(c),
                by: if many { format!("{} · {age}", h.name()) } else { age },
                windows: reading
                    .windows
                    .iter()
                    .map(|w| LimitWindow {
                        title: w.title.clone(),
                        used: Number(f64::from((w.used / 100.0).clamp(0.0, 1.0) as f32)),
                        percent: format!("{:.0}%", w.used),
                        reset: resets(w.reset, now),
                        hot: card::is_close(&w.title, w.used),
                    })
                    .collect(),
                verdict,
                close,
            });
        }
    }
    UsagePageModel { cards, none, delayed }
}

pub fn shown(s: &State) -> Option<HarnessTab> {
    match s.shell.page() {
        Page::Harnesses(tab) => Some(tab),
        _ => None,
    }
}

pub(super) fn steps(check: &crate::features::harness::Check) -> Vec<CheckStep> {
    STEPS
        .iter()
        .enumerate()
        .map(|(i, title)| {
            let state = if check.failure().as_ref().is_some_and(|(at, _)| *at == i) {
                "failed"
            } else if i < check.seen().len() {
                "done"
            } else if check.now() == Some(i) {
                "now"
            } else {
                "next"
            };
            CheckStep { title: (*title).into(), state: state.into(), result: check.seen().get(i).cloned() }
        })
        .collect()
}

/// The page's own padding, either side; `width` is the workspace beside the sidebar.
const PAGE_CHROME: f32 = 80.0;
/// The narrowest a card is drawn, and the gap between cards.
const CARD_MIN: f32 = 440.0;
const CARD_GAP: f32 = 14.0;

/// Cards across at a window width: one in a narrow window, up to three in a wide one.
pub fn columns(width: f32) -> u32 {
    let room = (width - PAGE_CHROME).min(1500.0);
    (((room + CARD_GAP) / (CARD_MIN + CARD_GAP)).floor() as u32).clamp(1, 3)
}

pub fn model(s: &State, tab: HarnessTab, animate: bool, width: f32) -> HarnessesPageModel {
    let hosts: Vec<_> = s.scoped_hosts().filter(|h| h.connection().is_connected()).collect();
    let many = hosts.len() > 1;
    let mut loaded = false;
    let mut error = None;
    let mut default_error = None;
    let mut cards = Vec::new();
    for h in hosts {
        let Some(state) = s.harness.configs(h.id()) else { continue };
        error = error.or_else(|| state.error().clone());
        default_error = default_error.or_else(|| state.default_error().clone());
        let Some(configs) = &state.configs() else { continue };
        loaded = true;
        for c in configs {
            let check = s.harness_check(h.id(), &c.id);
            let set_up = c.configured != Some(false);
            let login = s.harness_login(h.id(), c);
            let status = match (set_up, check.map(|c| c.outcome())) {
                (false, _) => "Not set up".to_owned(),
                (true, Some(Outcome::Running)) => "Running its check…".to_owned(),
                (true, Some(Outcome::Passed)) => format!("{} \u{b7} checked", login.title()),
                (true, Some(Outcome::Failed)) => format!("{} \u{b7} its check failed", login.title()),
                (true, None) => format!("{} \u{b7} not checked yet", login.title()),
            };
            let problem =
                check.and_then(|c| c.failure().as_ref().map(|(_, why)| why.clone()).or_else(|| c.cleanup().clone()));
            cards.push(HarnessCard {
                host: h.id().to_owned(),
                id: c.id.clone(),
                name: c.name.clone(),
                agent: crate::features::harness::AgentKind::of(c),
                computer: many.then(|| h.name().to_owned()),
                status,
                can_sign_out: set_up && login.has_saved_login(),
                can_sign_in: !set_up || login.needs_sign_in(),
                sign_in_again: set_up && login.again(),
                signing_in: s.signing_in(h.id(), &c.id),
                is_default: state.default().as_deref() == Some(&c.id),
                set_up,
                steps: check.map(steps).unwrap_or_default(),
                checking: check.is_some_and(|c| c.outcome() == Outcome::Running),
                problem,
                making_default: state.making_default().as_deref() == Some(&c.id),
            });
        }
    }
    HarnessesPageModel {
        tab,
        usage: (tab == HarnessTab::Usage).then(|| usage_page(s)),
        loaded,
        error,
        default_error,
        cards,
        columns: columns(width),
        resume: s.onboarding_box().map(|(_, name)| name),
        animate,
    }
}

/// What a script may ask of the Harnesses page (`Action::Harnesses`). A check or a sign-in is the
/// feature's own (`Action::Harness`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harnesses.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum HarnessesAction {
    Tab {
        tab: HarnessTab,
    },
    /// *Make default* on a harness card.
    MakeDefault {
        host: String,
        id: String,
    },
    /// *Set up* and *Sign out*: harness management, where a harness signs out.
    Manage {},
    /// *Settings…* on a harness card: harness management for that harness on that computer.
    Settings {
        host: String,
        id: String,
    },
}

pub fn apply(s: &mut State, action: HarnessesAction) {
    match action {
        HarnessesAction::Tab { tab } => {
            s.open_harnesses(tab);
        }
        HarnessesAction::MakeDefault { host, id } => s.make_default_harness(&host, &id),
        // Signing in and out is harness management's: a box of its own, then review and save.
        HarnessesAction::Settings { host, id } => crate::settings::open_harness_settings(s, &host, &id),
        HarnessesAction::Manage {} => crate::settings::open(s, Some(crate::settings::Tab::Harnesses)),
    }
}
