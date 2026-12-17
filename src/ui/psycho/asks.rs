//! A request that waits on the person, as every surface draws it: what it is for and the controls
//! that answer it. The facts are `features::approvals::describe`'s; the buttons are
//! `psycho/asks/request.tsx`.

use crate::app::State;
use crate::features::approvals::{Item, Key, RequestFacts};
use crate::ui::bound::suffix;
use serde::Serialize;

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/approvals.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RequestCard {
    pub host: String,
    pub kind: String,
    pub id: String,
    /// *to acme/web with your GitHub*: what the request is for.
    pub text: String,
    /// Allow once and Deny answer here: a repository-scoped GitHub request. Anything else shows
    /// only *Review*, which opens its review on the Needs you page.
    pub inline: bool,
    /// What is shown (`RequestFacts::shown`): Allow once and Deny carry it back. Empty when they
    /// aren't offered.
    pub shown: String,
    /// Key suffix of the controls (`ui::bound::suffix`): another request, or the same one drawn
    /// with other content, gets other keys.
    pub bind: String,
    /// An answer is on its way: `allow` or `deny`.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<String>,
    /// Why the last answer didn't go through.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `item` as a card. `drawn` is what the surface draws around the controls: they get other keys
/// when any of it changes, or when what the answer would carry does.
pub fn request(s: &State, item: &Item, facts: &RequestFacts, drawn: &[&str]) -> RequestCard {
    let shown = if facts.inline { facts.shown.clone() } else { String::new() };
    let bind = suffix(&[drawn, &[&shown]].concat());
    let pending = s.approvals.inline().as_ref().filter(|i| i.key == item.key);
    let error = s.approvals.inline_error().as_ref().filter(|(key, _)| *key == item.key);
    RequestCard {
        text: facts.words.clone(),
        inline: facts.inline,
        shown,
        busy: pending.map(|i| if i.deny { "deny" } else { "allow" }.to_owned()),
        error: error.map(|(_, why)| why.clone()),
        ..review_only(item.key.clone(), bind)
    }
}

/// A card with only *Review*: the agent's proposal, which its own sheet answers.
pub fn review_only(key: Key, bind: String) -> RequestCard {
    let Key { host, kind, id } = key;
    RequestCard {
        host,
        kind,
        id,
        text: String::new(),
        inline: false,
        shown: String::new(),
        bind,
        busy: None,
        error: None,
    }
}
