//! Building Home's model from the state.

use super::super::Action;
use super::super::boxes::{self, BoxKey};
use super::*;
use crate::activity::Activity;
use crate::app::State;
use crate::app::{BoxRef, Host};
use crate::features::harness::Health;
use crate::features::harness::Outcome;
use crate::features::home::{FeedKind, agent_state, totals};
use crate::features::managers;
use crate::model::Sandbox;
use crate::resources::{Sort, bytes};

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
                "Every box runs a harness. Sign one in and run its check before you ask for another manager.".into(),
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
            if b.needs_attention() || b.needs_repair() {
                let detail = b.runtime.error_message.clone().filter(|m| !m.is_empty()).or_else(|| b.repair_tooltip());
                out.push(open(
                    format!("error-{}-{}", h.id(), b.id),
                    format!("{} has a problem", crate::features::boxes::names::shown(b.title()).name),
                    on(detail),
                ));
            } else if agent_state(b, wall) == "waiting" && s.approvals.count_for_box(h.id(), &b.id) == 0 {
                let label = Activity::of(b, 0, true, wall).label;
                out.push(open(
                    format!("input-{}-{}", h.id(), b.id),
                    format!("{} is waiting for you", crate::features::boxes::names::shown(b.title()).name),
                    on(Some(label)),
                ));
            }
        }
    }
    out
}

/// The manager a box's request is asked on behalf of, only if this desktop made that manager: a
/// box can tag itself `manager` and copy another's hue (L9).
pub fn recorded_manager<'a>(s: &'a State, h: &Host, b: &'a Sandbox) -> Option<&'a Sandbox> {
    managers::manager_of(&s.hosts, h.id(), b).filter(|m| crate::features::managers::recorded(&s.ledger, h, m))
}

/// The newest request as a card, and how many more wait behind it.
pub(super) fn card(s: &State, needs: &[HomeNeed], wall: f64) -> (Option<NeedCard>, usize) {
    let requests: Vec<&HomeNeed> = needs.iter().filter(|n| matches!(n.go, HomeGo::Request { .. })).collect();
    let Some(newest) = requests.last().copied() else { return (None, 0) };
    let more = requests.len() - 1;
    let HomeGo::Request { host, kind, id } = &newest.go else { return (None, 0) };
    let key = crate::features::approvals::Key { host: host.clone(), kind: kind.clone(), id: id.clone() };
    let item = s.approvals.rows().find(|row| row.key == key);
    let Some(item) = item else {
        // The agent's proposal: a request with only its sheet.
        let card = NeedCard {
            id: newest.id.clone(),
            avatar: None,
            title: newest.text.clone(),
            detail: newest.detail.clone().unwrap_or_default(),
            chips: Vec::new(),
            go: newest.go.clone(),
            inline: false,
            shown: String::new(),
            bind: crate::ui::bound::suffix(&[&newest.id, &newest.text]),
            busy: None,
            error: None,
        };
        return (Some(card), more);
    };
    let h = s.host(host);
    let asking = h.and_then(|h| h.find(item.sandbox()));
    let title = request_title(&s.view(), item);
    let mut detail = request_words(&s.home, item);
    let when = item.data["createdAt"]
        .as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .map(|t| super::super::managers::ago((wall - t.timestamp() as f64).max(0.0) as i64));
    // A manager is named, and lends its hue, only if this desktop made it: a box can tag itself
    // `manager` and copy another's hue (L9).
    let recorded = |m: &Sandbox| h.is_some_and(|h| crate::features::managers::recorded(&s.ledger, h, m));
    let manager = asking
        .and_then(|b| managers::manager_of(&s.hosts, host, b))
        .filter(|m| recorded(m))
        .map(|m| clip(&crate::features::boxes::names::shown(m.title()).name, WHO_LIMIT));
    let hue_recorded =
        asking.and_then(|b| crate::features::managers::manager_of(&s.hosts, host, b)).is_some_and(recorded);
    let by = match (&when, &manager) {
        (Some(w), Some(m)) => format!("asked {w} by a worker of {m}"),
        (Some(w), None) => format!("asked {w}"),
        (None, Some(m)) => format!("asked by a worker of {m}"),
        (None, None) => String::new(),
    };
    if !by.is_empty() {
        detail = if detail.is_empty() { by } else { format!("{detail} \u{b7} {by}") };
    }
    let inline = item.answerable_inline();
    let pending = s.approvals.inline().as_ref().filter(|i| i.key == key).map(|i| if i.deny { "deny" } else { "allow" });
    let error = s.approvals.inline_error().as_ref().filter(|(k, _)| *k == key).map(|(_, m)| m.clone());
    let shown = if inline { super::words::card_fingerprint(&s.view(), &s.home, item) } else { String::new() };
    let bind = crate::ui::bound::suffix(&[&newest.id, &title, &request_words(&s.home, item), &shown]);
    let card = NeedCard {
        id: newest.id.clone(),
        avatar: asking.zip(h).map(|(b, h)| {
            let mut avatar = boxes::item(s, h, b).avatar;
            if !hue_recorded {
                avatar.hue.clear();
                "box".clone_into(&mut avatar.kind);
            }
            avatar
        }),
        title,
        detail,
        chips: asking.and_then(|b| b.branch()).map(|b| clip(&b, WHO_LIMIT)).into_iter().collect(),
        go: newest.go.clone(),
        inline,
        shown,
        bind,
        busy: pending.map(str::to_owned),
        error,
    };
    (Some(card), more)
}

pub(super) fn worker(s: &State, h: &Host, b: &Sandbox, wall: f64) -> HomeWorker {
    HomeWorker {
        key: BoxKey::of(h, b),
        name: crate::features::boxes::names::shown(b.title()).name,
        // A stopped worker is doing nothing, whatever its name last said.
        doing: crate::features::boxes::names::shown(b.title()).doing.filter(|_| b.has_running_runtime()),
        item: boxes::item(s, h, b),
        state: agent_state(b, wall).into(),
        diff: if b.tag("ready").is_some() { "ready".into() } else { "\u{2014}".into() },
        disk: Sort::Disk.reading(b).map(|n| bytes(Some(n))),
    }
}

pub(super) fn manager(s: &State, m: &managers::Manager, wall: f64) -> HomeManager {
    let files = s.manager_files(&BoxRef::new(m.host.id(), &m.b.id));
    let next = files.and_then(|f| {
        let w = f.wakes.iter().find(|w| w.modified.is_some_and(|at| at >= wall)).or_else(|| f.wakes.first())?;
        Some(match w.modified {
            Some(at) if at >= wall => {
                format!("Next: {} \u{b7} {}", super::super::managers::wake_when(at, wall), w.title)
            }
            Some(at) => format!("Due {} \u{b7} {}", super::super::managers::ago((wall - at) as i64), w.title),
            None => format!("Next: {}", w.title),
        })
    });
    let report = files.and_then(|f| {
        let r = f.reports.first()?;
        let text = f.latest.as_deref().unwrap_or("");
        let when = r.modified.map_or_else(
            || "Report".to_owned(),
            |at| format!("Report \u{b7} {}", super::super::managers::ago((wall - at).max(0.0) as i64)),
        );
        Some(HomeReport {
            title: super::super::managers::report_title(text, &r.name),
            summary: super::super::managers::report_summary(text),
            when,
        })
    });
    let feed: Vec<_> = s.home.feed().iter().cloned().collect();
    let ids: Vec<&str> = std::iter::once(m.b.id.as_str()).chain(m.workers.iter().map(|w| w.b.id.as_str())).collect();
    let (activity, activity_events) = activity_bars(&feed, m.host.id(), &ids, wall);
    HomeManager {
        activity,
        activity_events,
        key: BoxKey::of(m.host, m.b),
        name: crate::features::boxes::names::shown(m.b.title()).name,
        item: boxes::item(s, m.host, m.b),
        next,
        report,
        files_loaded: files.is_some_and(|f| f.loaded),
        stopped: !m.b.has_running_runtime(),
        workers: m.workers.iter().map(|w| worker(s, w.host, w.b, wall)).collect(),
    }
}

pub(super) fn computers(s: &State) -> Vec<HomeComputer> {
    s.scoped_hosts()
        .filter(|h| h.connection().is_connected() && h.loaded())
        .map(|h| {
            let t = totals(h);
            HomeComputer {
                host: h.id().to_owned(),
                name: h.name().to_owned(),
                counts: format!("{} running \u{b7} {} stopped", t.running, t.stopped),
                disk: format!("{} across {}", bytes(Some(t.disk)), plural(t.boxes as usize, "box", "boxes")),
                held: (!t.held.is_empty()).then(|| {
                    format!(
                        "{} {} {}",
                        plural(t.held.len(), "stopped box", "stopped boxes"),
                        if t.held.len() == 1 { "holds" } else { "hold" },
                        bytes(Some(t.held_disk))
                    )
                }),
            }
        })
        .collect()
}

/// Home's width, beside the sidebar, at which the feed and the computers sit side by side: a
/// 1100 px window with the sidebar showing.
pub const WIDE: f32 = 860.0;

pub fn model(s: &State, width: f32, animate: bool) -> HomeModel {
    let wall = crate::activity::now();
    let tree = managers::derive(s.scoped_hosts());
    let managers: Vec<HomeManager> = tree.managers.iter().map(|m| manager(s, m, wall)).collect();
    let state = match (s.harness_health(), managers.is_empty()) {
        (Health::Loading, _) => "loading",
        (Health::Unreadable, _) => "unreadable",
        (_, true) => "firstRun",
        (Health::None, false) => "noHarness",
        (Health::Ready, false) => "ready",
    };
    let needs = needs(s, state, wall);
    let (card, more) = card(s, &needs, wall);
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
    let waiting = needs.iter().filter(|n| !matches!(n.go, HomeGo::Nothing {})).count();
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
        feed_shown: if width >= WIDE { 6 } else { 3 },
        feed_open: s.home.feed_open(),
        computers: computers(s),
        resume: s.onboarding_box().is_some(),
        wide: width >= WIDE,
        animate,
    }
}

/// Home's own buttons.
pub fn apply(s: &mut State, action: Action) {
    match action {
        Action::HomeReview { host } => s.review_held_boxes(&host),
        Action::HomeFeedMore {} => s.home.open_feed(),
        Action::HomeRecognise { ids } => s.recognise_managers(ids.into_iter().map(|k| (k.host, k.id)).collect()),
        Action::HomeRecogniseToggle { key } => s.toggle_recognise_manager(key.host, key.id),
        _ => {}
    }
}
