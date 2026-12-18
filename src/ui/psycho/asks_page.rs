//! The asks lane's area (Act 6): the Needs you page (SPEC §4, board 26), drawn by
//! `psycho/asks/page.tsx`. On the left, what waits on the person on every connected computer,
//! grouped by manager (`State::needs_you_groups`); on the right, the selected request's review
//! (`review.rs`, SPEC §5), or a task that needs you.

use super::boxes::{self, Avatar, BoxKey};
use super::home::{NeedCard, request_card};
use super::review::{self, ReviewModel, ReviewPicker, ReviewToggle};
use crate::app::{Host, State};
use crate::features::approvals::{Key, WHO_LIMIT, clip};
use crate::features::needs_you::{BOX, BoxNeed, Entry, Group, box_need};
use crate::model::Sandbox;
use serde::{Deserialize, Serialize};

/// One thing waiting, as a row of the list.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AskRow {
    pub host: String,
    /// A request's kind, `proposal`, or `box` for a task with a problem or waiting for input.
    pub kind: String,
    pub id: String,
    /// The row's glyph: `branch`, `key`, `globe`, `code`, `layers`, `refresh`, `sparkles`,
    /// `alert` or `clock`.
    pub icon: String,
    /// *Reproduce #409 wants to push a branch*.
    pub title: String,
    /// What it is for: *to acme/web with your GitHub*.
    pub detail: String,
    /// How long it has waited: *22 min*; empty when unknown.
    pub when: String,
    pub selected: bool,
}

/// A manager's items on one computer, or those of tasks without a manager.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AskGroup {
    /// The manager's name, cleaned and cut; empty for *Tasks without a manager*.
    pub name: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<Avatar>,
    /// The computer, when more than one is connected.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// What the header's link opens: the manager (*Open chat*), or the one task every row of a
    /// group without a manager is about (*Open task*).
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<BoxKey>,
    /// Stable across renders: the computer and the manager.
    pub key: String,
    pub rows: Vec<AskRow>,
}

/// The selected item, as the right side draws it. Questions from managers (slice 9) become a
/// second kind here.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(tag = "is", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Ask {
    /// A request being reviewed.
    Review { review: std::boxed::Box<ReviewModel> },
    /// GitHub setup, opened from the request's review, in its place.
    Setup { setup: std::boxed::Box<super::review_setup::SetupModel> },
    /// A request with no review open (its connection changed, or a card is answering it), or the
    /// agent's proposal: Home's card.
    Request { card: std::boxed::Box<NeedCard> },
    /// A task with a problem or waiting for input: what it is, and *Open*.
    Box { key: BoxKey, avatar: Avatar, title: String, detail: String },
}

/// What the Needs you page may show.
#[derive(Clone, Debug, Default, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AsksModel {
    /// Every computer has answered whether requests wait: until then *Nothing needs you* would be
    /// a guess.
    pub loaded: bool,
    /// A computer refused to list requests.
    pub unreadable: bool,
    /// How many items wait, over every group: the one count of what needs you.
    pub total: u32,
    /// How many of them are requests; the rest are tasks. Said beside the total when it has both,
    /// so it reads against *Approvals (N)*, which counts requests only.
    pub requests: u32,
    pub groups: Vec<AskGroup>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected: Option<Ask>,
    /// The selected request is no longer waiting: *Request approved* when this window answered it,
    /// else *This request has already been answered.* The page stays on it until *Next request*.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<String>,
    /// `answered` is a denial: no tick.
    pub denied: bool,
    /// The selected request isn't listed because its computer can't be reached, or its requests
    /// couldn't be read: it may still be waiting there, so it is never called answered.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub away: Option<String>,
    /// *Back to Getting started*, *Back to {task}*: where the page was opened from.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back: Option<String>,
    /// *Review approvals* on a task with nothing waiting: *Nothing from {task} is waiting.*
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nothing: Option<String>,
    /// Why the review closed under the person: the connection changed.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub interruption: Option<String>,
}

/// What the right side says of a selected item that isn't listed now.
enum Gone {
    Answered(String),
    Away(String),
}

/// What a script may ask of the Needs you page (`Action::Asks`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum AsksAction {
    /// The sidebar's *Needs you*, and Home's *N more need you*: the page, on its first item.
    Open {},
    /// A row: shows it on the right. Only an item still listed.
    Select { host: String, kind: String, id: String },
    /// *Next request*: the first item still waiting.
    Next {},
    /// *Later*, and Esc: the request stays waiting, and the page goes on to the next item.
    Later {},
    /// One of the review's pickers (a Rust popup).
    Menu { picker: ReviewPicker },
    /// One of the review's switches or disclosures.
    Toggle { toggle: ReviewToggle },
    /// A row of the credential list (`""` the server-configured credential, `+` a new one), drawn
    /// with `bound`.
    Choose { id: String, bound: String },
    /// *Deny* (or *Dismiss request*) or the approve button, drawn with `bound`
    /// (`ReviewModel::bound`): refused unless that is still what an answer would send.
    Answer { deny: bool, bound: String },
    /// *Keep existing access and add requested use*, drawn with `bound`.
    KeepExisting { bound: String },
    /// *Create credential*, drawn with `bound` (`Review::secret_bound`).
    CreateSecret { bound: String },
    /// *Reload*: the request's context, read again.
    Reload {},
    /// *GitHub accounts…*: Settings ▸ Credentials.
    GithubAccounts {},
    /// *Connect GitHub*, *Connect a bot login*, *Reconnect* or *Add a token* in the credential
    /// list: the setup in the review's place.
    Setup { start: crate::features::github::in_review::SetupStart },
    /// A press inside that setup: Settings' own actions.
    Identity { action: crate::features::github::accounts::IdentityAction },
    /// *Back to it*, *Back to the request*, and (`cancel`) the setup's *Cancel*.
    LeaveSetup { cancel: bool },
    /// *Back to …*: where the page was opened from.
    Back {},
    /// *Refresh*: every computer's requests, read again.
    Refresh {},
}

pub fn apply(s: &mut State, action: AsksAction, tx: Option<&mut rune::Tx>) {
    match action {
        AsksAction::Open {} => s.open_needs_you(),
        AsksAction::Select { host, kind, id } => s.select_need(Key { host, kind, id }),
        AsksAction::Next {} => s.next_need(),
        AsksAction::Later {} => s.review_later(),
        AsksAction::Menu { picker } => {
            let Some(r) = s.approvals.review() else { return };
            let Some(tx) = tx else { return };
            if review::picker_disabled(r, picker) {
                return;
            }
            let menu = review::choices(r, picker)
                .iter()
                .fold(rune::PopupMenu::new(), |m, (id, title)| m.item(rune::PopupItem::new(id, title)));
            // The pick lands only on the review the menu was opened for.
            let key = r.item().key.clone();
            tx.popup_menu(menu, picker.key(), move |s: &mut State, picked, _| {
                if let Some(id) = picked
                    && s.approvals.review().as_ref().is_some_and(|r| r.item().key == key && !r.busy())
                {
                    s.approvals.edit(review::pick(picker, id.to_owned()));
                }
            });
        }
        AsksAction::Toggle { toggle } => review::toggle(s, toggle),
        AsksAction::Choose { id, bound } => {
            review::choose(s, id, &bound);
        }
        AsksAction::Answer { deny, bound } => {
            let Some(r) = s.approvals.review() else { return };
            let off = if deny { r.busy() || r.loading() } else { review::approve_off(r) };
            if !off && r.bound() == bound {
                s.answer_approval(deny);
            }
        }
        AsksAction::KeepExisting { bound } => {
            if s.approvals.review().as_ref().is_some_and(|r| !r.busy() && r.bound() == bound) {
                s.approvals.edit(crate::features::approvals::ReviewEdit::KeepExisting);
            }
        }
        AsksAction::CreateSecret { bound } => {
            let ready = s.approvals.review().as_ref().is_some_and(|r| r.creating() && !r.busy());
            if ready && s.approvals.review().as_ref().is_some_and(|r| r.secret_bound() == bound) {
                s.create_approval_secret();
            }
        }
        AsksAction::Reload {} => {
            if s.approvals
                .review()
                .as_ref()
                .is_some_and(|r| (r.item().scoped() || r.changed()) && !r.loading() && !r.busy())
            {
                s.reload_approval();
            }
        }
        AsksAction::Back {} => s.back_from_needs_you(),
        AsksAction::Refresh {} => s.refresh_approvals(),
        AsksAction::Setup { start } => s.open_github_setup(start),
        AsksAction::Identity { action } => s.act_github_setup(action),
        AsksAction::LeaveSetup { cancel } => s.leave_github_setup(cancel),
        AsksAction::GithubAccounts {} => {
            if s.approvals.review().is_some() {
                crate::settings::open(s, Some(crate::settings::Tab::Credentials));
            }
        }
    }
}

/// The review's text fields: Enter in one of them approves.
const REVIEW_FIELDS: [&str; 3] = ["review-token", "review-seconds", "review-secret-name"];

/// Enter and Esc with a review showing (SPEC §5). Enter approves only from the review's own text
/// fields, never from a message box beside it; a focused button keeps Enter for itself. Esc is
/// *Later*, unless another text field outside the review has the keyboard. Whether it was used.
pub fn key(s: &mut State, ev: &rune::KeyEvent, focused: Option<&str>, text_focused: bool) -> bool {
    let Some(r) = reviewing(s) else { return false };
    // ⇧↩, ⌘↩ and the like are a field's own (a new line, a shortcut), never an answer.
    if ev.mods != rune::Mods::default() {
        return false;
    }
    // The GitHub setup in the review's place: Esc goes back to the request, keeping the setup;
    // Enter in its fields is theirs and answers nothing.
    if s.github_setup.open() == Some(&r.item().key) {
        if ev.key == rune::Key::Escape && (!text_focused || focused.is_some_and(|k| k.starts_with("github-"))) {
            s.leave_github_setup(false);
            return true;
        }
        return false;
    }
    let inside = focused.is_some_and(|k| k.starts_with("review-"));
    match &ev.key {
        rune::Key::Enter if focused.is_some_and(|k| REVIEW_FIELDS.contains(&k)) => {
            // Making a credential is its own button's: Enter in its fields approves nothing. Nor
            // does Enter send again an answer it sent already (a held key repeats).
            let bound = r.bound();
            if !r.creating() && !review::approve_off(r) && s.needs_you.enter(bound) {
                s.answer_approval(false);
            }
            true
        }
        rune::Key::Escape if inside || !text_focused => {
            s.review_later();
            true
        }
        _ => false,
    }
}

/// The request being reviewed on the page, when the page shows it.
pub fn reviewing(s: &State) -> Option<&crate::features::approvals::Review> {
    s.needs_you_reviewing()
}

/// The page is showing.
pub fn shown(s: &State) -> bool {
    s.needs_you_shown()
}

/// *22 min*: how long something has waited, without *ago*.
fn waited(at: Option<f64>, wall: f64) -> String {
    at.map(|at| super::managers::ago((wall - at).max(0.0) as i64))
        .map(|ago| ago.trim_end_matches(" ago").to_owned())
        .unwrap_or_default()
}

fn shown_name(b: &Sandbox) -> String {
    clip(&crate::features::boxes::names::shown(&b.title()).name, WHO_LIMIT)
}

/// A box's own words about why it needs you: Home's.
fn box_words(s: &State, h: &Host, b: &Sandbox, wall: f64) -> Option<(String, String, &'static str)> {
    match box_need(b, s.approvals.count_for_box(h.id(), &b.id), wall)? {
        BoxNeed::Problem => {
            let detail = b.runtime.error_message.clone().filter(|m| !m.is_empty()).or_else(|| b.repair_tooltip());
            Some((format!("{} has a problem", shown_name(b)), detail.unwrap_or_default(), "alert"))
        }
        BoxNeed::Waiting => Some((
            format!("{} is waiting for you", shown_name(b)),
            crate::activity::Activity::of(b, 0, true, wall).label,
            "clock",
        )),
    }
}

fn row(s: &State, e: &Entry, selected: Option<&Key>, wall: f64) -> Option<AskRow> {
    let h = s.host(&e.key.host)?;
    let (title, detail, icon) = match e.key.kind.as_str() {
        BOX => box_words(s, h, h.find(&e.box_id)?, wall)?,
        "proposal" => {
            let need = super::shell::proposal_need(s)?;
            (need.short, need.box_name, "sparkles")
        }
        kind => {
            let item = s.approvals.host_items(h.id()).find(|i| i.key == e.key)?;
            let facts = s.describe_request(item);
            let icon = match kind {
                "credential" if item.github_repo().is_some() => "branch",
                "credential" => "key",
                "trust" => "globe",
                "apiAccess" => "code",
                "adoption" => "layers",
                "refresh" => "refresh",
                _ => "alert",
            };
            (facts.title, facts.words, icon)
        }
    };
    let Key { host, kind, id } = e.key.clone();
    Some(AskRow {
        selected: selected == Some(&e.key),
        host,
        kind,
        id,
        icon: icon.into(),
        title,
        detail,
        when: waited(e.at, wall),
    })
}

fn group(s: &State, g: &Group, selected: Option<&Key>, several: bool, wall: f64) -> Option<AskGroup> {
    let h = s.host(&g.host)?;
    let rows: Vec<AskRow> = g.entries.iter().filter_map(|e| row(s, e, selected, wall)).collect();
    if rows.is_empty() {
        return None;
    }
    let manager = g.manager.as_deref().and_then(|id| h.find(id));
    let open = match manager {
        Some(m) => Some(BoxKey::of(h, m)),
        // One task asks for everything here: the link opens it.
        None => match g.entries.split_first() {
            Some((first, rest)) if rest.iter().all(|e| e.box_id == first.box_id) => {
                h.find(&first.box_id).map(|b| BoxKey::of(h, b))
            }
            _ => None,
        },
    };
    Some(AskGroup {
        name: manager.map(shown_name).unwrap_or_default(),
        avatar: manager.map(|m| boxes::item(s, h, m).avatar),
        computer: several.then(|| h.name().to_owned()),
        open,
        key: format!("{}-{}", g.host, g.manager.as_deref().unwrap_or("")),
        rows,
    })
}

/// The selected item for the right side, or what became of it.
fn selected(s: &State, groups: &[Group], wall: f64) -> (Option<Ask>, Option<Gone>) {
    let Some(key) = s.needs_you.selected() else { return (None, None) };
    // The GitHub setup opened from this request stays, answered elsewhere or not: it can finish.
    if let Some(r) = reviewing(s).filter(|r| s.github_setup.open() == Some(&r.item().key)) {
        let avatar = review::model(s, r).avatar;
        let setup = super::review_setup::model(s, r, avatar, s.animates_lights(false));
        return (Some(Ask::Setup { setup: setup.into() }), None);
    }
    let Some(entry) = groups.iter().flat_map(|g| &g.entries).find(|e| e.key == *key) else {
        return (None, gone(s, key));
    };
    let Some(h) = s.host(&key.host) else { return (None, None) };
    if key.kind == BOX {
        let Some(b) = h.find(&entry.box_id) else { return (None, None) };
        let Some((title, detail, _)) = box_words(s, h, b, wall) else { return (None, None) };
        let ask = Ask::Box { key: BoxKey::of(h, b), avatar: boxes::item(s, h, b).avatar, title, detail };
        return (Some(ask), None);
    }
    if let Some(r) = reviewing(s) {
        return (Some(Ask::Review { review: review::model(s, r).into() }), None);
    }
    let id = format!("request-{}-{}-{}", key.host, key.kind, key.id);
    let card = match key.kind.as_str() {
        "proposal" => {
            let need = super::shell::proposal_need(s);
            let (text, detail) = need.map(|n| (n.short, n.box_name)).unwrap_or_default();
            request_card(s, key, &id, &text, Some(&detail), wall)
        }
        _ => request_card(s, key, &id, "", None, wall),
    };
    (Some(Ask::Request { card: card.into() }), None)
}

/// What became of a selected item the page no longer lists. *Answered* only when that is known:
/// this window answered it, or its computer is connected and read its requests without it.
fn gone(s: &State, key: &Key) -> Option<Gone> {
    if key.kind == BOX || key.kind == "proposal" {
        // A task that no longer needs you, or a proposal made or dismissed, was never answered
        // here: nothing to say about it.
        return None;
    }
    // A late reply that says the server took the answer outranks *couldn't be confirmed*.
    if let Some((k, receipt)) = s.approvals.last_answer()
        && k == key
    {
        return Some(Gone::Answered((*receipt).to_owned()));
    }
    if s.approvals.interruption().is_some() {
        return None;
    }
    let Some(h) = s.host(&key.host) else {
        return Some(Gone::Away("This computer isn’t connected. The request may still be waiting there.".into()));
    };
    if !h.connection().is_connected() {
        let state = h.connection().badge(false);
        return Some(Gone::Away(format!("{}: {state} The request is still waiting there.", h.name())));
    }
    if s.approvals.host_error(&key.host).is_some() {
        return Some(Gone::Away(format!(
            "Couldn’t read {}’s requests. The request may still be waiting there.",
            h.name()
        )));
    }
    Some(Gone::Answered("This request has already been answered.".into()))
}

/// The Needs you page's model.
pub fn model(s: &State) -> AsksModel {
    let wall = crate::activity::now();
    let listed = s.needs_you_groups();
    let several = s.hosts.iter().filter(|h| h.connection().is_connected()).count() > 1;
    let picked = s.needs_you.selected();
    let groups: Vec<AskGroup> = listed.iter().filter_map(|g| group(s, g, picked, several, wall)).collect();
    let (selected, gone) = selected(s, &listed, wall);
    let (answered, away) = match gone {
        Some(Gone::Answered(text)) => (Some(text), None),
        Some(Gone::Away(text)) => (None, Some(text)),
        None => (None, None),
    };
    AsksModel {
        loaded: !s.approvals.unread(),
        unreadable: s.approvals.error().is_some(),
        total: groups.iter().map(|g| g.rows.len() as u32).sum(),
        requests: groups.iter().flat_map(|g| &g.rows).filter(|r| r.kind != BOX).count() as u32,
        groups,
        selected,
        denied: answered.as_deref() == Some("Request denied"),
        answered,
        away,
        back: s.needs_you.origin().map(|o| o.back()),
        nothing: s.needs_you.nothing_from_name().map(|name| format!("Nothing from {name} is waiting.")),
        interruption: s
            .approvals
            .interruption()
            .filter(|_| !s.approvals.last_answer().is_some_and(|(k, _)| s.needs_you.selected() == Some(k)))
            .map(str::to_owned),
    }
}
