//! A worker's Activity tab (Act 4, board 11), drawn by `psycho/worker/activity.tsx`: what it did,
//! newest first, and a rail with who asked and the box's facts.
//!
//! The steps come from what the app already sees (option 1 of DESIGN.md): the requests waiting on
//! the box, what its agent reports it is doing, the feed's events about it, and when it was made.
//! Nothing here asks the server anything.

use super::boxes::{self, Avatar};
use crate::activity::{Activity, ActivityState};
use crate::app::{BoxRef, Host, State};
use crate::features::home::{FeedEntry, FeedKind};
use crate::model::Sandbox;
use crate::resources::{Sort, bytes};
use serde::{Deserialize, Serialize};

/// More steps than this and the oldest fold into *Show N earlier steps*.
pub const SHOWN: usize = 20;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/activity.ts"))]
#[serde(rename_all = "camelCase")]
pub struct StepRequest {
    pub host: String,
    pub kind: String,
    pub id: String,
    /// *to acme/web with your GitHub*: what the request is for.
    pub text: String,
    /// Allow once and Deny answer here (a repository-scoped GitHub request); else only Review.
    pub inline: bool,
    /// What the step shows (`home::card_fingerprint`): Allow once and Deny carry it back.
    pub shown: String,
    /// Key suffix of the step's controls (`ui::bound::suffix`).
    pub bind: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/activity.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// `done`, `waiting` or `working`.
    pub state: String,
    pub title: String,
    /// *2 min*; empty when the step has no time.
    pub when: String,
    /// What the agent said it is doing, for the step in progress.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub chips: Vec<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<StepRequest>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/activity.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Asked {
    pub avatar: Avatar,
    pub name: String,
    /// *5 min ago*.
    pub when: String,
    /// What the box is for, in the words it was made with; empty when it has none.
    pub quote: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/activity.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RailFact {
    pub key: String,
    pub value: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/activity.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ActivityModel {
    /// The steps showing, newest first.
    pub steps: Vec<Step>,
    /// Older steps folded into *Show N earlier steps*.
    pub earlier: usize,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked: Option<Asked>,
    pub facts: Vec<RailFact>,
    pub animate: bool,
}

fn step(state: &str, title: impl Into<String>, when: String) -> Step {
    Step { state: state.into(), title: title.into(), when, detail: None, chips: Vec::new(), request: None }
}

/// A feed line about a box, as a step: *Triage went to done* is *Finished*.
/// A feed entry about this box as a step, read from what kind of change it is, not from its line:
/// the line names the box as it was then, which a status or a rename changes.
fn from_feed(e: &FeedEntry, when: String) -> Step {
    let words = match &e.kind {
        FeedKind::Created => "Created".to_owned(),
        FeedKind::Archived => "Archived".to_owned(),
        FeedKind::Deleted => "Deleted".to_owned(),
        FeedKind::Report => format!("Wrote the report {}", e.title),
        FeedKind::State(state) => match state.as_str() {
            "working" => "Started working".to_owned(),
            "done" => "Finished its work".to_owned(),
            "idle" => "Went idle".to_owned(),
            "stopped" => "Stopped".to_owned(),
            "waiting" => "Waited for you".to_owned(),
            other => format!("went to {other}"),
        },
    };
    step("done", words, when)
}

pub fn model(s: &State, h: &Host, b: &Sandbox, animate: bool) -> ActivityModel {
    let wall = crate::activity::now();
    let target = BoxRef::new(h.id(), &b.id);
    let mut steps: Vec<Step> = Vec::new();

    // Requests waiting on it, then what it is doing now.
    for item in s.approvals.host_items(h.id()).filter(|i| i.sandbox() == b.id) {
        let key = item.key.clone();
        let mut waiting = step("waiting", format!("Wants to {}", super::home::action_phrase(item)), String::new());
        // The same words Home's card says for the same item.
        let text = super::home::request_words(&s.home, item);
        let shown = if item.answerable_inline() {
            super::home::card_fingerprint(&s.view(), &s.home, item)
        } else {
            String::new()
        };
        let bind = crate::ui::bound::suffix(&[&key.host, &key.kind, &key.id, &text, &shown]);
        waiting.request = Some(StepRequest {
            host: key.host.clone(),
            kind: key.kind.clone(),
            id: key.id.clone(),
            text,
            inline: item.answerable_inline(),
            shown: shown.clone(),
            bind,
            busy: s
                .approvals
                .inline()
                .as_ref()
                .filter(|i| i.key == key)
                .map(|i| if i.deny { "deny" } else { "allow" }.to_owned()),
            error: s.approvals.inline_error().as_ref().filter(|(k, _)| *k == key).map(|(_, m)| m.clone()),
        });
        steps.push(waiting);
    }
    let live = Activity::of(b, 0, h.connection().is_connected(), wall);
    match live.state {
        ActivityState::Working => {
            let mut now = step("working", live.label.clone(), "now".into());
            if !live.message.is_empty() {
                now.detail = Some(live.message.clone());
            }
            steps.push(now);
        }
        _ if live.needs_you() && !steps.iter().any(|st| st.state == "waiting") => {
            steps.push(step("waiting", live.label.clone(), "now".into()));
        }
        _ => {}
    }
    if b.tag("ready").is_some() {
        steps.push(step("done", "Said its work is ready", String::new()));
    }

    // What the feed saw happen to it, newest first.
    let mut events: Vec<&FeedEntry> =
        s.home.feed().iter().filter(|e| e.host == h.id() && e.box_id.as_deref() == Some(b.id.as_str())).collect();
    events.sort_by(|a, b| b.at.total_cmp(&a.at));
    let created = b
        .created_at
        .as_deref()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| t.timestamp() as f64);
    for e in events {
        let when = super::home::short_ago((wall - e.at).max(0.0) as i64);
        steps.push(from_feed(e, when));
    }
    // It was made, with where it works.
    let chips: Vec<String> = [b.repository(), b.branch()].into_iter().flatten().collect();
    if created.is_some() || !chips.is_empty() {
        steps.retain(|st| st.title != "Created");
        let mut made = step(
            "done",
            "Created",
            created.map_or_else(String::new, |at| super::home::short_ago((wall - at).max(0.0) as i64)),
        );
        made.chips = chips;
        steps.push(made);
    }

    let earlier = if s.shell.steps_open() == Some(&target) { 0 } else { steps.len().saturating_sub(SHOWN) };
    steps.truncate(steps.len() - earlier);

    // A manager is named, and lends its hue, only if this desktop made it (L9).
    let manager = super::home::recorded_manager(s, h, b);
    let asked = manager.map(|m| Asked {
        avatar: boxes::item(s, h, m).avatar,
        name: crate::activity::clean_text(m.title(), 60),
        when: created.map_or_else(String::new, |at| super::managers::ago((wall - at).max(0.0) as i64)),
        quote: crate::activity::clean_text(b.description().unwrap_or_default(), 400),
    });

    let mut facts = Vec::new();
    let mut fact = |key: &str, value: Option<String>| {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            facts.push(RailFact { key: key.into(), value });
        }
    };
    fact("Status", Some(b.lifecycle().title().to_owned()));
    fact("Harness", b.harness_name());
    fact("Repository", b.repository());
    fact("Branch", b.branch());
    fact("Memory", Sort::Memory.reading(b).map(|n| bytes(Some(n))));
    fact("Disk", Sort::Disk.reading(b).map(|n| bytes(Some(n))));

    ActivityModel { steps, earlier, asked, facts, animate }
}

/// What a script may ask of a worker's Activity (`Action::Activity`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/activity.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ActivityAction {
    Tab {
        tab: crate::features::shell::WorkerTab,
    },
    /// *Show N earlier steps*.
    ShowEarlier {},
}

pub fn apply(s: &mut State, action: ActivityAction) {
    match action {
        ActivityAction::Tab { tab } => s.set_worker_tab(tab),
        ActivityAction::ShowEarlier {} => s.shell.show_earlier_steps(s.selection.selected().cloned()),
    }
}
