//! The sidebar's usage card (docs/design/act5/SPEC.md §1): every agent you are running, closest
//! to its limit first, in at most three lines. The agents, their windows and their order come from
//! `features::usage::card`; this writes the words.

use crate::app::State;
use crate::features::harness::AgentKind;
use crate::features::usage::Window;
use crate::features::usage::card::{Agent, FIVE_HOUR};
use serde::Serialize;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/usage.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageCard {
    pub rows: Vec<UsageCardRow>,
    /// With four agents or more: the ones after the first two.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rest: Option<UsageRest>,
    /// Every window of every agent and its reset: the card's help, and after *Usage.* its name.
    pub label: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/usage.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageRest {
    /// Up to three of the hidden agents, for their glyphs (initials for an agent without one).
    pub agents: Vec<UsageRestAgent>,
    /// *2 more, all fine*, *2 more, 1 close to its limit*.
    pub text: String,
    /// One of them is close: the words are semibold in `text`.
    pub close: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/usage.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageRestAgent {
    pub agent: AgentKind,
    pub name: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/usage.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UsageCardRow {
    pub agent: AgentKind,
    pub name: String,
    /// *81%*, or *—* when awaiting an update.
    pub percent: String,
    /// *5h*, *week*, or empty.
    pub window: String,
    /// From 0 to 1.
    #[cfg_attr(test, ts(type = "number"))]
    pub used: super::usage::Number,
    pub close: bool,
    /// *resets in 40 min* when close, *Awaiting update* when every reset has passed.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// *resets in 3 hr*, *resets Tomorrow 04:00*; the labels that aren't a time stay as they are.
pub(super) fn resets(at: Option<i64>, now: i64) -> String {
    let (label, _) = crate::ui::usage::reset_labels(at, now);
    match label.strip_prefix("Resets ") {
        Some(rest) => format!("resets {rest}"),
        None if label == "Awaiting update" || label == "Reset unknown" => label,
        None => format!("resets {label}"),
    }
}

/// *5h* and *week* on the card; the window's own words in its help.
fn short(title: &str) -> &'static str {
    match title {
        FIVE_HOUR => "5h",
        "Weekly" => "week",
        _ => "",
    }
}

fn long(title: &str) -> String {
    match title {
        FIVE_HOUR => FIVE_HOUR.to_owned(),
        "Weekly" => "week".to_owned(),
        other => other.to_lowercase(),
    }
}

/// *Codex: 81% of its 5-hour window, resets in 40 min. 24% of its week, resets Thu 09:00.*
fn help(a: &Agent, now: i64) -> String {
    let windows: Vec<String> = a
        .windows
        .iter()
        .map(|w: &Window| {
            let reset = resets(w.reset, now);
            let reset = if reset == "Awaiting update" { "awaiting an update".to_owned() } else { reset };
            format!("{:.0}% of its {}, {reset}.", w.used, long(&w.title))
        })
        .collect();
    format!("{}: {}", a.name, windows.join(" "))
}

fn row(a: &Agent, now: i64) -> UsageCardRow {
    let Some(w) = a.shown.map(|i| &a.windows[i]) else {
        return UsageCardRow {
            agent: a.agent,
            name: a.name.clone(),
            percent: "\u{2014}".into(),
            window: String::new(),
            used: super::usage::Number(0.0),
            close: false,
            note: Some("Awaiting update".into()),
        };
    };
    UsageCardRow {
        agent: a.agent,
        name: a.name.clone(),
        percent: format!("{:.0}%", w.used),
        window: short(&w.title).into(),
        used: super::usage::Number(f64::from((w.used / 100.0).clamp(0.0, 1.0) as f32)),
        close: a.close,
        note: a.close.then(|| resets(w.reset, now)),
    }
}

/// *2 more, all fine*, *2 more, 1 close to its limit*, *3 more, 2 close to their limits*.
fn rest_words(hidden: usize, close: usize) -> String {
    match close {
        0 => format!("{hidden} more, all fine"),
        1 => format!("{hidden} more, 1 close to its limit"),
        n => format!("{hidden} more, {n} close to their limits"),
    }
}

/// The card from the agents in the order to show: a row each for up to three, else the first two
/// and the rest line. None with no agent.
pub fn of(agents: &[Agent], now: i64) -> Option<UsageCard> {
    if agents.is_empty() {
        return None;
    }
    let (shown, hidden) = if agents.len() <= 3 { (agents, &agents[..0]) } else { agents.split_at(2) };
    let close = hidden.iter().filter(|a| a.close).count();
    Some(UsageCard {
        rows: shown.iter().map(|a| row(a, now)).collect(),
        rest: (!hidden.is_empty()).then(|| UsageRest {
            agents: hidden.iter().take(3).map(|a| UsageRestAgent { agent: a.agent, name: a.name.clone() }).collect(),
            text: rest_words(hidden.len(), close),
            close: close > 0,
        }),
        label: agents.iter().map(|a| help(a, now)).collect::<Vec<_>>().join(" "),
    })
}

pub fn card(s: &State) -> Option<UsageCard> {
    of(s.usage.card(), crate::features::usage::unix_now())
}

#[cfg(test)]
#[path = "usage_card_tests.rs"]
mod tests;
