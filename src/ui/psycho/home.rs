//! Home of the new shell (docs/design/new-shell/SPEC.md §5), drawn by `psycho/shell/home.tsx`:
//! what needs you, each manager with its next job, latest report and workers, what changed since
//! you were here, and your computers; or, before the first manager, the way in.
//!
//! Its buttons are mostly the sidebar's (`ShellReview`, `SelectBox`, `HarnessesTab`,
//! `ShellNewManager`); `HomeReview` is its own.

use super::Action;
use super::boxes::{self, BoxItem, BoxKey};
use crate::activity::Activity;
use crate::app::State;
use crate::app::{BoxRef, Host};
use crate::features::harness::Health;
use crate::features::harness::Outcome;
use crate::features::home::{agent_state, totals};
use crate::features::managers;
use crate::model::Sandbox;
use crate::resources::{Sort, bytes};
use serde::Serialize;

/// One row under *Needs you*, with the button that deals with it.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeNeed {
    /// Unique among the rows, for keys.
    pub id: String,
    pub text: String,
    /// The box it's for, or what is wrong.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The button: *Review*, *Open*, *Harnesses*; none for a row only to read.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub button: Option<String>,
    /// What the button does.
    pub go: HomeGo,
    /// A second, quieter answer (*Not now*), for a question rather than a problem.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub later: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "to", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum HomeGo {
    /// The approval sheet, on that request.
    Request {
        host: String,
        kind: String,
        id: String,
    },
    /// Opens the box; opening a box starts nothing.
    Box {
        key: BoxKey,
    },
    Harnesses {},
    /// *Recognise them*: the one-time question about managers this desktop didn't make.
    Recognise {},
    Nothing {},
}

/// The newest request, as a card of its own (DESIGN.md, *Needs-you card*).
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NeedCard {
    pub id: String,
    /// The asking box's avatar.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<boxes::Avatar>,
    /// *Triage 4 new issues wants to open a pull request*.
    pub title: String,
    /// *to acme/web with your GitHub credential · asked 5 min ago by a worker of terraform-manager*.
    pub detail: String,
    /// The branch, when the box has one.
    pub chips: Vec<String>,
    /// What *Review* does.
    pub go: HomeGo,
    /// Allow once and Deny answer here: a repository-scoped GitHub request. Anything else shows
    /// only *Review*, which opens the sheet.
    pub inline: bool,
    /// An answer is on its way: `allow` or `deny`.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<String>,
    /// Why the last answer didn't go through.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// An answered card, for the moment it stays to say what happened.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AnsweredCard {
    pub title: String,
    /// *Allowed once* or *Denied*.
    pub result: String,
}

/// A worker under a manager's card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeWorker {
    pub key: BoxKey,
    pub name: String,
    /// For its light, drawn as the sidebar draws it.
    pub item: BoxItem,
    /// *working*, *done*, *idle*, *waiting*, *stopped*, …
    pub state: String,
    /// *ready* when it says its work is ready, else *—*: the listing carries no git state, so
    /// *+N −M*, *dirty* and *clean* have nothing to come from yet.
    pub diff: String,
    /// *8.6 GiB*, when the listing reports it.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk: Option<String>,
}

/// A manager's newest report.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeReport {
    pub title: String,
    /// Its first paragraph.
    pub summary: String,
    /// *Report · 5 min ago*.
    pub when: String,
}

/// A manager's card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeManager {
    pub key: BoxKey,
    pub name: String,
    pub item: BoxItem,
    /// *Next: today · 16:30 · Triage new issues*, from the soonest wake.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report: Option<HomeReport>,
    /// Its folders have been read, so no report means none was written.
    pub files_loaded: bool,
    /// Stopped: its folders aren't read, and what was last read shows.
    pub stopped: bool,
    pub workers: Vec<HomeWorker>,
    /// Events per hour over the last 24, oldest first, scaled so the busiest hour is 100. Events are
    /// the feed's, about this manager or its workers.
    pub activity: Vec<u8>,
    /// Their number, for the chart's accessible name.
    pub activity_events: usize,
}

/// Hourly event counts over the last 24 hours (oldest first) for a set of boxes, scaled to 0–100,
/// and how many events there were.
pub fn activity_bars(
    feed: &[crate::features::home::FeedEntry],
    host: &str,
    boxes: &[&str],
    wall: f64,
) -> (Vec<u8>, usize) {
    let mut counts = [0u32; 24];
    let mut total = 0;
    for e in feed.iter().filter(|e| e.host == host && e.box_id.as_deref().is_some_and(|b| boxes.contains(&b))) {
        let hours = ((wall - e.at).max(0.0) / 3_600.0) as usize;
        if hours < 24 {
            counts[23 - hours] += 1;
            total += 1;
        }
    }
    let busiest = counts.iter().copied().max().unwrap_or(0).max(1);
    (counts.iter().map(|c| (c * 100 / busiest) as u8).collect(), total)
}

/// One line of *Since you were here*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeFeedRow {
    pub text: String,
    /// *2 min*, *3 hr*.
    pub when: String,
    /// Newer than the last time Home was looked at.
    pub new: bool,
}

/// One computer under *Your computers*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeComputer {
    pub host: String,
    pub name: String,
    /// *3 running · 7 stopped*.
    pub counts: String,
    /// *48.0 GiB across 10 boxes*.
    pub disk: String,
    /// *3 stopped boxes hold 21.0 GiB*, when some do.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub held: Option<String>,
}

/// The harness new managers run.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeHarness {
    pub name: String,
    /// *Checked · runs new managers*, or the sign-in's state (`Login::title`) when not checked.
    pub note: String,
}

/// A run of the briefing sentence: the key facts are `strong`, the rest `text-secondary`.
#[derive(Clone, Debug, Hash, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BriefingRun {
    pub text: String,
    pub strong: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HomeModel {
    /// *Good morning.* before 12:00, *Good afternoon.* before 18:00, else *Good evening.*
    pub greeting: String,
    /// *Monday, 14 December*, from the local clock.
    pub date: String,
    /// At most two sentences, from fixed templates over what the feed holds; empty while loading.
    pub briefing: Vec<BriefingRun>,
    /// The feed's heading: *Since yesterday* when the last visit was yesterday.
    pub feed_title: String,
    /// `loading`, `unreadable` (this sign-in can't list harnesses), `firstRun` (no managers yet),
    /// `ready` or `noHarness` (managers, none set up).
    pub state: String,
    /// The harness that is set up, when one is.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub harness: Option<HomeHarness>,
    pub needs: Vec<HomeNeed>,
    /// The newest request, as a card.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<NeedCard>,
    /// The card just answered, for two seconds.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub answered: Option<AnsweredCard>,
    /// Requests besides the card: *N more need you*.
    pub more: usize,
    pub managers: Vec<HomeManager>,
    /// Newest first.
    pub feed: Vec<HomeFeedRow>,
    pub computers: Vec<HomeComputer>,
    /// A Getting started box already exists (found on the server): *Continue in Getting started*,
    /// not a new run through step 1.
    pub resume: bool,
    /// The feed and the computers sit side by side.
    pub wide: bool,
    /// Status lights may spin.
    pub animate: bool,
}

pub fn greeting(hour: u32) -> &'static str {
    match hour {
        0..=11 => "Good morning.",
        12..=17 => "Good afternoon.",
        _ => "Good evening.",
    }
}

fn run(text: impl Into<String>, strong: bool) -> BriefingRun {
    BriefingRun { text: text.into(), strong }
}

fn waiting_sentence(waiting: usize) -> Vec<BriefingRun> {
    match waiting {
        0 => vec![run(" Nothing needs you.", false)],
        1 => vec![run(" ", false), run("One thing", true), run(" is waiting on you.", false)],
        n => vec![run(" ", false), run(format!("{n} things"), true), run(" are waiting on you.", false)],
    }
}

/// The briefing, from fixed templates: who did what since yesterday (`done` workers finished,
/// `reports` written), then what is waiting on you.
pub fn briefing(state: &str, who: &str, done: usize, reports: usize, waiting: usize) -> Vec<BriefingRun> {
    match state {
        "firstRun" => vec![run("Let\u{2019}s set up your first manager.", true)],
        "noHarness" => vec![run("A harness needs setting up", true), run(" before your managers can work.", false)],
        "ready" => {
            let mut out = Vec::new();
            if done == 0 && reports == 0 {
                out.push(run("All quiet since yesterday.", false));
                if waiting == 0 {
                    return out;
                }
            } else {
                let mut did = Vec::new();
                if done > 0 {
                    did.push(format!("finished {}", plural(done, "job", "jobs")));
                }
                if reports > 0 {
                    did.push(format!("wrote {}", plural(reports, "report", "reports")));
                }
                out.push(run(who, true));
                out.push(run(format!(" {}.", did.join(" and ")), false));
            }
            out.extend(waiting_sentence(waiting));
            out
        }
        _ => Vec::new(),
    }
}

/// Home is the page showing: chosen from the sidebar, or what is left when no box is open.
pub fn shown(s: &State) -> bool {
    s.home_showing()
}

/// The set-up harness new managers run: the default if it is set up, else the first that is.
fn harness(s: &State) -> Option<HomeHarness> {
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

/// *2 min*, *3 hr*, *1 day*: the feed's short form of `ago`.
pub fn short_ago(seconds: i64) -> String {
    match seconds {
        ..=59 => "now".into(),
        60..=3_599 => format!("{} min", seconds / 60),
        3_600..=86_399 => format!("{} hr", seconds / 3_600),
        86_400..=172_799 => "1 day".into(),
        _ => format!("{} days", seconds / 86_400),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn needs(s: &State, state: &str, wall: f64) -> Vec<HomeNeed> {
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
        }),
        "unreadable" => out.push(HomeNeed {
            id: "harness".into(),
            text: "Harnesses can\u{2019}t be read with this sign-in, so their state isn\u{2019}t shown.".into(),
            detail: None,
            button: None,
            go: HomeGo::Nothing {},
            later: None,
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
        });
    }
    if let Some(need) = super::shell::proposal_need(s) {
        out.push(HomeNeed {
            id: format!("request-{}-{}-{}", need.host, need.kind, need.id),
            text: need.short,
            detail: Some(need.box_name),
            button: Some("Review".into()),
            go: HomeGo::Request { host: need.host, kind: need.kind, id: need.id },
            later: None,
        });
    }
    for h in s.scoped_hosts() {
        for item in s.approvals.host_items(h.id()) {
            let need = super::shell::need_of(h, item);
            out.push(HomeNeed {
                id: format!("request-{}-{}-{}", need.host, need.kind, need.id),
                text: need.short,
                detail: Some(need.box_name),
                button: Some("Review".into()),
                go: HomeGo::Request { host: need.host, kind: need.kind, id: need.id },
                later: None,
            });
        }
    }
    let unknown = s.managers_to_recognise();
    if unknown > 0 {
        let detail = if unknown == 1 {
            "A manager on your computers wasn\u{2019}t made by Discobox on this desktop, so approval cards show it without a colour. Recognise it if it is yours.".to_owned()
        } else {
            format!(
                "{unknown} managers on your computers weren\u{2019}t made by Discobox on this desktop, so approval cards show them without a colour. Recognise them if they are yours."
            )
        };
        out.push(HomeNeed {
            id: "recognise".into(),
            text: "Recognise existing managers?".into(),
            detail: Some(detail),
            button: Some("Recognise".into()),
            go: HomeGo::Recognise {},
            later: Some("Not now".into()),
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
            };
            if b.needs_attention() || b.needs_repair() {
                let detail = b.runtime.error_message.clone().filter(|m| !m.is_empty()).or_else(|| b.repair_tooltip());
                out.push(open(
                    format!("error-{}-{}", h.id(), b.id),
                    format!("{} has a problem", b.title()),
                    on(detail),
                ));
            } else if agent_state(b, wall) == "waiting" && s.approvals.count_for_box(h.id(), &b.id) == 0 {
                let label = Activity::of(b, 0, true, wall).label;
                out.push(open(
                    format!("input-{}-{}", h.id(), b.id),
                    format!("{} is waiting for you", b.title()),
                    on(Some(label)),
                ));
            }
        }
    }
    out
}

/// What the request would let the box do, as a verb phrase: *open a pull request*.
pub fn action_phrase(item: &crate::features::approvals::Item) -> String {
    use crate::features::approvals::RouteKind;
    let routes: Vec<&str> = ["use", "delegate"]
        .iter()
        .flat_map(|part| item.data[*part]["routes"].as_array().into_iter().flatten())
        .filter_map(|r| r.as_str())
        .collect();
    // One kind of route names the request whole; anything mixed or wider is just "use <name>".
    let mut kinds: Vec<Option<RouteKind>> = routes.iter().map(|r| RouteKind::of(r)).collect();
    kinds.sort_unstable();
    kinds.dedup();
    // The phrase names *the* repository only when the whole grant is within one: a profile or
    // organisation read, or reads of several repositories, are not "the repository".
    let kind = match kinds.as_slice() {
        [Some(kind)] if item.github_repo().is_some() => Some(*kind),
        _ => None,
    };
    let name = crate::features::approvals::string(
        &item.data,
        "name",
        crate::features::approvals::string(&item.data, "wellKnownId", "a credential"),
    );
    match item.kind() {
        "trust" => format!("trust {}", crate::features::approvals::string(&item.data, "host", "a host")),
        "apiAccess" => "use the Discobox API".into(),
        "adoption" => "lead another box".into(),
        "credential" if kind == Some(RouteKind::PullRequest) => "open a pull request".into(),
        "credential" if kind == Some(RouteKind::Push) => "push a branch".into(),
        "credential" if kind == Some(RouteKind::Read) => "read the repository".into(),
        "credential" if routes.is_empty() && item.github_repo().is_some() && item.policy_action().is_some() => {
            let (verb, noun) = item.policy_action().expect("checked above");
            format!("{verb} {noun}")
        }
        _ => format!("use {name}"),
    }
}

/// The name of the one credential the computer holds that is GitHub's and reaches every host the
/// request does: what Allow once would bind. `None` when none or several do.
pub fn credential_name(home: &crate::features::home::Home, item: &crate::features::approvals::Item) -> Option<String> {
    let known = home.credentials(&item.key.host).map(Vec::as_slice).unwrap_or_default();
    let wanted = item.requested_hosts();
    let mut fitting = known.iter().filter(|c| {
        c.well_known == "github" && !wanted.is_empty() && crate::features::approvals::covers(&c.hosts, &wanted)
    });
    match (fitting.next(), fitting.next()) {
        (Some(only), None) => Some(only.name.clone()),
        _ => None,
    }
}

/// The credential a request would use, as a phrase after *with your*: *GitHub token github-acme*
/// when exactly one of the computer's own credentials is GitHub's and reaches every host the
/// request does, else just *GitHub*. The name the box gave the request never chooses or names it.
pub fn credential_phrase(home: &crate::features::home::Home, item: &crate::features::approvals::Item) -> String {
    match credential_name(home, item) {
        Some(name) if name.to_lowercase().contains("token") => name,
        Some(name) => format!("GitHub token {name}"),
        None => "GitHub".to_owned(),
    }
}

/// What a request would do and with which credential, in our words: *to acme/web with your GitHub
/// token github-acme*, or, with no repository, the box's justification cleaned and cut short. The
/// one place both Home's card and the Activity tab take it from, so they can never say different
/// things for the same item.
pub fn request_words(home: &crate::features::home::Home, item: &crate::features::approvals::Item) -> String {
    let action = action_phrase(item);
    match item.github_repo() {
        Some(repo) => {
            let prep = if action.starts_with("push") || action.starts_with("open") { "to" } else { "in" };
            format!("{prep} {repo} with your {}", credential_phrase(home, item))
        }
        None => clip(crate::features::approvals::string(&item.data, "justification", ""), WORDS_LIMIT),
    }
}

/// The manager a box's request is asked on behalf of, only if this desktop made that manager: a
/// box can tag itself `manager` and copy another's hue (L9).
pub fn recorded_manager<'a>(s: &'a State, h: &Host, b: &'a Sandbox) -> Option<&'a Sandbox> {
    managers::manager_of(&s.hosts, h.id(), b).filter(|m| crate::features::managers::recorded(&s.ledger, h, m))
}

/// How much of a name or sentence a box wrote is shown on a card.
const WHO_LIMIT: usize = 60;
const WORDS_LIMIT: usize = 200;

/// Text a box wrote, without control or invisible characters, cut at `limit` with an ellipsis.
fn clip(text: &str, limit: usize) -> String {
    let clean = crate::activity::clean_text(text, usize::MAX);
    if clean.chars().count() <= limit {
        clean
    } else {
        format!("{}\u{2026}", clean.chars().take(limit).collect::<String>().trim_end())
    }
}

/// *Triage 4 new issues wants to open a pull request*.
pub fn request_title(s: &crate::cx::View, item: &crate::features::approvals::Item) -> String {
    let asking = s.host(&item.key.host).and_then(|h| h.find(item.sandbox()));
    // The box's name is its own words: cleaned and cut short so it can never push out or imitate
    // what the request is for, which is ours.
    let who = clip(asking.map_or(item.sandbox(), |b| b.title()), WHO_LIMIT);
    format!("{who} wants to {}", action_phrase(item))
}

/// The newest request as a card, and how many more wait behind it.
fn card(s: &State, needs: &[HomeNeed], wall: f64) -> (Option<NeedCard>, usize) {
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
        .map(|t| super::managers::ago((wall - t.timestamp() as f64).max(0.0) as i64));
    // A manager is named, and lends its hue, only if this desktop made it: a box can tag itself
    // `manager` and copy another's hue (L9).
    let recorded = |m: &Sandbox| h.is_some_and(|h| crate::features::managers::recorded(&s.ledger, h, m));
    let manager = asking
        .and_then(|b| managers::manager_of(&s.hosts, host, b))
        .filter(|m| recorded(m))
        .map(|m| clip(m.title(), WHO_LIMIT));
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
        busy: pending.map(str::to_owned),
        error,
    };
    (Some(card), more)
}

fn worker(s: &State, h: &Host, b: &Sandbox, wall: f64) -> HomeWorker {
    HomeWorker {
        key: BoxKey::of(h, b),
        name: b.title().to_owned(),
        item: boxes::item(s, h, b),
        state: agent_state(b, wall).into(),
        diff: if b.tag("ready").is_some() { "ready".into() } else { "\u{2014}".into() },
        disk: Sort::Disk.reading(b).map(|n| bytes(Some(n))),
    }
}

fn manager(s: &State, m: &managers::Manager, wall: f64) -> HomeManager {
    let files = s.manager_files(&BoxRef::new(m.host.id(), &m.b.id));
    let next = files.and_then(|f| {
        let w = f.wakes.iter().find(|w| w.modified.is_some_and(|at| at >= wall)).or_else(|| f.wakes.first())?;
        Some(match w.modified {
            Some(at) if at >= wall => format!("Next: {} \u{b7} {}", super::managers::wake_when(at, wall), w.title),
            Some(at) => format!("Due {} \u{b7} {}", super::managers::ago((wall - at) as i64), w.title),
            None => format!("Next: {}", w.title),
        })
    });
    let report = files.and_then(|f| {
        let r = f.reports.first()?;
        let text = f.latest.as_deref().unwrap_or("");
        let when = r.modified.map_or_else(
            || "Report".to_owned(),
            |at| format!("Report \u{b7} {}", super::managers::ago((wall - at).max(0.0) as i64)),
        );
        Some(HomeReport {
            title: super::managers::report_title(text, &r.name),
            summary: super::managers::report_summary(text),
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
        name: m.b.title().to_owned(),
        item: boxes::item(s, m.host, m.b),
        next,
        report,
        files_loaded: files.is_some_and(|f| f.loaded),
        stopped: !m.b.has_running_runtime(),
        workers: m.workers.iter().map(|w| worker(s, w.host, w.b, wall)).collect(),
    }
}

fn computers(s: &State) -> Vec<HomeComputer> {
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

fn feed(s: &State, wall: f64) -> Vec<HomeFeedRow> {
    let since = s.home.since();
    s.home
        .feed()
        .iter()
        .filter(|e| s.scoped_hosts().any(|h| h.id() == e.host))
        .map(|e| HomeFeedRow {
            text: e.text.clone(),
            when: short_ago((wall - e.at).max(0.0) as i64),
            new: since.is_none_or(|since| e.at > since),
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
        if e.text.ends_with(" went to done") {
            done += 1;
        } else if e.text.starts_with("Report: ") {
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
        feed: feed(s, wall),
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
        Action::HomeRecognise { all } => s.recognise_managers(all),
        _ => {}
    }
}

#[cfg(test)]
mod briefing_tests {
    use super::*;

    fn text(runs: &[BriefingRun]) -> String {
        runs.iter().map(|r| r.text.as_str()).collect()
    }

    #[test]
    fn the_greeting_follows_the_hour() {
        assert_eq!(greeting(0), "Good morning.");
        assert_eq!(greeting(11), "Good morning.");
        assert_eq!(greeting(12), "Good afternoon.");
        assert_eq!(greeting(17), "Good afternoon.");
        assert_eq!(greeting(18), "Good evening.");
    }

    #[test]
    fn the_briefing_says_what_was_done_and_what_waits() {
        let b = briefing("ready", "terraform-manager", 2, 1, 0);
        assert_eq!(text(&b), "terraform-manager finished 2 jobs and wrote 1 report. Nothing needs you.");
        assert!(b[0].strong && b[0].text == "terraform-manager");
        let b = briefing("ready", "Your managers", 1, 0, 1);
        assert_eq!(text(&b), "Your managers finished 1 job. One thing is waiting on you.");
        let b = briefing("ready", "m", 0, 2, 3);
        assert_eq!(text(&b), "m wrote 2 reports. 3 things are waiting on you.");
    }

    #[test]
    fn a_quiet_day_is_all_quiet() {
        assert_eq!(text(&briefing("ready", "m", 0, 0, 0)), "All quiet since yesterday.");
        assert_eq!(text(&briefing("ready", "m", 0, 0, 2)), "All quiet since yesterday. 2 things are waiting on you.");
    }

    #[test]
    fn first_run_and_no_harness_have_their_own_lines() {
        assert_eq!(text(&briefing("firstRun", "", 0, 0, 0)), "Let\u{2019}s set up your first manager.");
        assert!(text(&briefing("noHarness", "", 0, 0, 1)).starts_with("A harness needs setting up"));
        assert!(briefing("loading", "", 0, 0, 0).is_empty());
    }
}

#[cfg(test)]
mod activity_tests {
    use super::*;
    use crate::features::home::FeedEntry;

    fn at(hours_ago: f64, host: &str, box_id: &str) -> FeedEntry {
        FeedEntry {
            at: 100_000.0 - hours_ago * 3_600.0,
            host: host.into(),
            text: String::new(),
            box_id: Some(box_id.into()),
        }
    }

    #[test]
    fn the_bars_count_a_managers_own_and_its_workers_events_by_hour() {
        let feed = vec![
            at(0.1, "h", "m"),
            at(0.5, "h", "w"),
            at(0.9, "h", "w"),
            at(2.5, "h", "m"),
            at(23.5, "h", "w"),
            at(30.0, "h", "w"),
            at(0.2, "h", "other"),
            at(0.2, "elsewhere", "m"),
        ];
        let (bars, total) = activity_bars(&feed, "h", &["m", "w"], 100_000.0);
        assert_eq!(bars.len(), 24);
        assert_eq!(total, 5, "older than a day, another box or another computer don't count");
        assert_eq!(bars[23], 100, "the busiest hour is the last one");
        assert_eq!(bars[21], 33);
        assert_eq!(bars[0], 33);
        assert_eq!(bars[10], 0);
    }

    #[test]
    fn no_events_is_a_flat_chart() {
        let (bars, total) = activity_bars(&[], "h", &["m"], 0.0);
        assert!(bars.iter().all(|b| *b == 0) && total == 0);
    }
}
