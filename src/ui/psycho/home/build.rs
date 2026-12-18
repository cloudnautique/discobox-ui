//! Building Home's model from the state.

use super::super::asks;
use super::super::boxes::{self, BoxKey};
use super::*;
use crate::activity::Activity;
use crate::app::Host;
use crate::app::State;
use crate::features::approvals::{WHO_LIMIT, clip};
use crate::features::harness::Health;
use crate::features::harness::Outcome;
use crate::features::home::FeedKind;
use crate::features::managers;
use crate::features::needs_you::BoxNeed;
use crate::model::Sandbox;

/// Home is the page showing: chosen from the sidebar, or what is left when no box is open.
pub fn shown(s: &State) -> bool {
    s.home_showing()
}

/// The set-up harness new managers run: the default if it is set up, else the first that is.
pub(super) fn harness(s: &State) -> Option<HomeHarness> {
    let mut first = None;
    for h in s.scoped_hosts().filter(|h| h.connection().is_connected()) {
        let Some(state) = s.harness.configs(h.id()) else { continue };
        for c in state.configs().iter().flatten().filter(|c| c.configured != Some(false)) {
            let is_default = state.default().as_deref() == Some(&c.id);
            let checked = s.harness_check(h.id(), &c.id).is_some_and(|c| c.outcome() == Outcome::Passed);
            let note = format!(
                "{}{}",
                if checked { "Checked" } else { s.harness_login(h.id(), c).title() },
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

pub(super) fn needs(s: &State, state: &str, wall: f64) -> Vec<HomeNeed> {
    let mut out = Vec::new();
    match state {
        "noHarness" => out.push(HomeNeed {
            id: "harness".into(),
            text: "No harness is ready".into(),
            detail: Some(
                "Every manager and task runs a harness. Sign one in and run its check before you ask for another manager.".into(),
            ),
            button: Some("Harnesses".into()),
            go: HomeGo::Harnesses {},
            later: None,
            rows: Vec::new(),
            bind: String::new(),
        }),
        "unreadable" => out.push(HomeNeed {
            id: "harness".into(),
            text: "Harnesses can\u{2019}t be read with this sign-in, so their state isn\u{2019}t shown.".into(),
            detail: None,
            button: None,
            go: HomeGo::Nothing {},
            later: None,
            rows: Vec::new(),
            bind: String::new(),
        }),
        _ => {}
    }
    // *Nothing needs you* would be a guess.
    if s.approvals.error().is_some() {
        out.push(HomeNeed {
            id: "requests".into(),
            text: "Couldn\u{2019}t read requests.".into(),
            detail: None,
            button: None,
            go: HomeGo::Nothing {},
            later: None,
            rows: Vec::new(),
            bind: String::new(),
        });
    }
    if let Some(need) = super::super::shell::proposal_need(s) {
        out.push(HomeNeed {
            id: format!("request-{}-{}-{}", need.host, need.kind, need.id),
            text: need.short,
            detail: Some(need.box_name),
            button: Some("Review".into()),
            go: HomeGo::Request { host: need.host, kind: need.kind, id: need.id },
            later: None,
            rows: Vec::new(),
            bind: String::new(),
        });
    }
    for h in s.scoped_hosts() {
        for item in s.approvals.host_items(h.id()) {
            let need = super::super::shell::need_of(h, item);
            out.push(HomeNeed {
                id: format!("request-{}-{}-{}", need.host, need.kind, need.id),
                text: need.short,
                detail: Some(need.box_name),
                button: Some("Review".into()),
                go: HomeGo::Request { host: need.host, kind: need.kind, id: need.id },
                later: None,
                rows: Vec::new(),
                bind: String::new(),
            });
        }
    }
    let listed = s.managers_to_recognise();
    if !listed.is_empty() {
        let unlisted = s.managers_unrecorded().saturating_sub(listed.len());
        let mut detail = if listed.len() + unlisted == 1 {
            "A manager on your computers wasn\u{2019}t made by Discobox on this desktop, so approval cards show it without a colour. Recognise it if it is yours.".to_owned()
        } else {
            "These managers on your computers weren\u{2019}t made by Discobox on this desktop, so approval cards show them without a colour. Tick the ones that are yours.".to_owned()
        };
        if unlisted > 0 {
            detail.push_str(&format!(" {unlisted} more aren\u{2019}t listed and stay as they are."));
        }
        out.push(HomeNeed {
            id: "recognise".into(),
            text: "Recognise existing managers?".into(),
            detail: Some(detail),
            button: Some("Recognise".into()),
            go: HomeGo::Recognise {},
            later: Some("Not now".into()),
            bind: {
                // The count that isn't listed is on the card too (cx5:t16).
                let hidden = unlisted.to_string();
                let mut parts: Vec<&str> = vec![hidden.as_str()];
                for c in &listed {
                    parts.extend([
                        c.host.as_str(),
                        c.id.as_str(),
                        c.name.as_str(),
                        c.computer.as_str(),
                        if c.ticked { "1" } else { "0" },
                    ]);
                }
                crate::ui::bound::suffix(&parts)
            },
            rows: listed
                .into_iter()
                .map(|c| RecogniseRow {
                    key: BoxKey { host: c.host, id: c.id },
                    name: c.name,
                    computer: c.computer,
                    ticked: c.ticked,
                })
                .collect(),
        });
    }
    let several = s.scoped_hosts().filter(|h| h.connection().is_connected()).count() > 1;
    for h in s.scoped_hosts().filter(|h| h.connection().is_connected()) {
        // With more than one computer, a row says which.
        let on = |detail: Option<String>| match (several, detail) {
            (false, detail) => detail,
            (true, Some(d)) => Some(format!("{} \u{b7} {d}", h.name())),
            (true, None) => Some(h.name().to_owned()),
        };
        for b in h.boxes().iter().filter(|b| !b.is_archived()) {
            let key = BoxKey::of(h, b);
            let open = |id: String, text: String, detail: Option<String>| HomeNeed {
                id,
                text,
                detail,
                button: Some("Open".into()),
                go: HomeGo::Box { key: key.clone() },
                later: None,
                rows: Vec::new(),
                bind: String::new(),
            };
            let need = crate::features::needs_you::box_need(b, s.approvals.count_for_box(h.id(), &b.id), wall);
            if need == Some(BoxNeed::Problem) {
                let detail = b.runtime.error_message.clone().filter(|m| !m.is_empty()).or_else(|| b.repair_tooltip());
                out.push(open(
                    format!("error-{}-{}", h.id(), b.id),
                    format!("{} has a problem", crate::features::boxes::names::shown(&b.title()).name),
                    on(detail),
                ));
            } else if need == Some(BoxNeed::Waiting) {
                let label = Activity::of(b, 0, true, wall).label;
                out.push(open(
                    format!("input-{}-{}", h.id(), b.id),
                    format!("{} is waiting for you", crate::features::boxes::names::shown(&b.title()).name),
                    on(Some(label)),
                ));
            }
        }
    }
    out
}

/// The manager a box's request is asked on behalf of, only if this desktop made that manager: a
/// box can tag itself `manager` and copy another's hue (L9).
pub fn recorded_manager<'a>(s: &State, h: &'a Host, b: &'a Sandbox) -> Option<&'a Sandbox> {
    managers::manager_or_self(h, b).filter(|m| managers::recorded(&s.ledger, h, m))
}

/// The newest request as a card.
pub(super) fn card(s: &State, needs: &[HomeNeed], wall: f64) -> Option<NeedCard> {
    let newest = needs.iter().rfind(|n| matches!(n.go, HomeGo::Request { .. }))?;
    let HomeGo::Request { host, kind, id } = &newest.go else { return None };
    let key = crate::features::approvals::Key { host: host.clone(), kind: kind.clone(), id: id.clone() };
    Some(request_card(s, &key, &newest.id, &newest.text, newest.detail.as_deref(), wall))
}

/// The request `key` as Home's card draws it: who asks, what for and of what, and what answers it.
/// `id` keys the card; `text` and `detail` are what the agent's proposal, which has only its
/// sheet, says instead.
pub fn request_card(
    s: &State,
    key: &crate::features::approvals::Key,
    id: &str,
    text: &str,
    detail: Option<&str>,
    wall: f64,
) -> NeedCard {
    let go = HomeGo::Request { host: key.host.clone(), kind: key.kind.clone(), id: key.id.clone() };
    let Some(item) = s.approvals.rows().find(|row| row.key == *key) else {
        // The agent's proposal: a request with only its sheet.
        return NeedCard {
            id: id.to_owned(),
            avatar: None,
            title: text.to_owned(),
            detail: detail.unwrap_or_default().to_owned(),
            chips: Vec::new(),
            go,
            request: asks::review_only(key.clone(), crate::ui::bound::suffix(&[id, text])),
        };
    };
    item_card(s, item, id, wall)
}

/// [`request_card`] for `item` as given: the review draws its header from its own copy of the
/// request, never from the queue, so the header and what an answer sends are the same request.
pub fn item_card(s: &State, item: &crate::features::approvals::Item, id: &str, wall: f64) -> NeedCard {
    let key = &item.key;
    let go = HomeGo::Request { host: key.host.clone(), kind: key.kind.clone(), id: key.id.clone() };
    let h = s.host(&key.host);
    let asking = h.and_then(|h| h.find(item.sandbox()));
    let facts = s.describe_request(item);
    let request = asks::request(s, item, &facts, &[id, &facts.title, &facts.words]);
    let mut detail = facts.words;
    let when = item.data["createdAt"]
        .as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| super::super::managers::ago((wall - t.timestamp() as f64).max(0.0) as i64));
    // A manager is named, and lends its hue, only if this desktop made it: a box can tag itself
    // `manager` and copy another's hue (L9). It is named as the asker when it asked itself.
    let manager = h
        .zip(asking)
        .and_then(|(h, b)| recorded_manager(s, h, b).map(|m| (m, m.id == b.id)))
        .map(|(m, itself)| (clip(&crate::features::boxes::names::shown(&m.title()).name, WHO_LIMIT), itself));
    let by = match (&when, &manager) {
        (Some(w), Some((m, true))) => format!("asked {w} by {m}"),
        (Some(w), Some((m, false))) => format!("asked {w} by a task for {m}"),
        (Some(w), None) => format!("asked {w}"),
        (None, Some((m, true))) => format!("asked by {m}"),
        (None, Some((m, false))) => format!("asked by a task for {m}"),
        (None, None) => String::new(),
    };
    if !by.is_empty() {
        detail = if detail.is_empty() { by } else { format!("{detail} \u{b7} {by}") };
    }
    NeedCard {
        id: id.to_owned(),
        avatar: asking.zip(h).map(|(b, h)| {
            let mut avatar = boxes::item(s, h, b).avatar;
            if manager.is_none() {
                avatar.hue.clear();
                "box".clone_into(&mut avatar.kind);
            }
            avatar
        }),
        title: facts.title,
        detail,
        chips: asking.and_then(|b| b.branch()).map(|b| clip(&b, WHO_LIMIT)).into_iter().collect(),
        go,
        request,
    }
}

/// Home's width, beside the sidebar, from which it has two columns: a 1100 px window with the
/// sidebar showing.
pub const TWO_COLUMNS: f32 = 860.0;

/// Home's width from which the right column is 400 and manager cards go two across.
pub const WIDE: f32 = 1280.0;

/// `one`, `two` or `wide` (Act 5 SPEC, rule 6).
pub fn columns(width: f32) -> &'static str {
    if width >= WIDE {
        "wide"
    } else if width >= TWO_COLUMNS {
        "two"
    } else {
        "one"
    }
}

pub fn model(s: &State, width: f32, animate: bool) -> HomeModel {
    let wall = crate::activity::now();
    let managers = super::cards::managers(s, wall);
    let state = match (s.harness_health(), managers.is_empty()) {
        (Health::Loading, _) => "loading",
        (Health::Unreadable, _) => "unreadable",
        (_, true) => "firstRun",
        (Health::None, false) => "noHarness",
        (Health::Ready, false) => "ready",
    };
    let needs = needs(s, state, wall);
    let card = card(s, &needs, wall);
    let answered = s
        .approvals
        .answered()
        .as_ref()
        .filter(|a| a.until > wall)
        .map(|a| AnsweredCard { title: a.title.clone(), result: a.result.clone() });
    let now = chrono::Local::now();
    let day = 86_400.0;
    let (mut done, mut reports) = (0, 0);
    for e in s.home.feed().iter().filter(|e| e.at >= wall - day && s.scoped_hosts().any(|h| h.id() == e.host)) {
        if e.kind == FeedKind::State("done".into()) {
            done += 1;
        } else if e.kind == FeedKind::Report {
            reports += 1;
        }
    }
    // One count of what needs you: everything the Needs you page lists, as the sidebar says. The
    // harness and *Recognise* rows are Home's own setup, not on that page, and not counted.
    let waiting = s.needs_you_count();
    let more = if card.is_some() { waiting.saturating_sub(1) } else { 0 };
    let who = match managers.as_slice() {
        [only] => only.name.clone(),
        _ => "Your managers".to_owned(),
    };
    let yesterday = s.home.since().is_some_and(|at| wall - at >= day * 0.5 && wall - at < day * 2.0);
    HomeModel {
        greeting: greeting(chrono::Timelike::hour(&now)).into(),
        date: now.format("%A, %-d %B").to_string(),
        briefing: briefing(state, &who, done, reports, waiting),
        feed_title: if yesterday { "Since yesterday" } else { "Since you were here" }.into(),
        state: state.into(),
        harness: harness(s),
        needs,
        card,
        answered,
        more,
        managers,
        feed: super::feed::rows(s, wall),
        feed_shown: if width >= TWO_COLUMNS { 6 } else { 3 },
        feed_open: s.home.feed_open(),
        computers: super::cards::computers(s),
        computers_open: s.home.computers_open(),
        resume: s.onboarding_box().is_some(),
        columns: columns(width).into(),
        animate,
    }
}

/// Home's own buttons.
pub fn apply(s: &mut State, action: HomeAction) {
    match action {
        HomeAction::Review { host } => s.review_held_boxes(&host),
        HomeAction::FeedMore {} => s.home.open_feed(),
        HomeAction::ComputersMore {} => s.home.open_computers(),
        HomeAction::Recognise { ids } => s.recognise_managers(ids.into_iter().map(|k| (k.host, k.id)).collect()),
        HomeAction::RecogniseToggle { key } => s.toggle_recognise_manager(key.host, key.id),
    }
}
