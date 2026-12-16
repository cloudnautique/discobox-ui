//! The sentences Home says: the briefing, a request in words, and how long ago.

use super::*;

pub fn greeting(hour: u32) -> &'static str {
    match hour {
        0..=11 => "Good morning.",
        12..=17 => "Good afternoon.",
        _ => "Good evening.",
    }
}

pub(super) fn run(text: impl Into<String>, strong: bool) -> BriefingRun {
    BriefingRun { text: text.into(), strong }
}

pub(super) fn waiting_sentence(waiting: usize) -> Vec<BriefingRun> {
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
                    did.push(format!("finished {}", plural(done, "task", "tasks")));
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

pub(super) fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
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
        "trust" => {
            format!("trust {}", clip(crate::features::approvals::string(&item.data, "host", "a host"), WHO_LIMIT))
        }
        "apiAccess" => "use the Discobox API".into(),
        "adoption" => "lead another task".into(),
        "credential" if kind == Some(RouteKind::PullRequest) => "open a pull request".into(),
        "credential" if kind == Some(RouteKind::Push) => "push a branch".into(),
        "credential" if kind == Some(RouteKind::Read) => "read the repository".into(),
        "credential" if routes.is_empty() && item.github_repo().is_some() && item.policy_action().is_some() => {
            let (verb, noun) = item.policy_action().expect("checked above");
            format!("{verb} {noun}")
        }
        _ => format!("use {}", clip(name, WHO_LIMIT)),
    }
}

/// The one credential the computer holds that is GitHub's and reaches every host the request
/// does, as its id and name: what Allow once would bind. `None` when none or several do.
pub fn credential_binding(
    home: &crate::features::home::Home,
    item: &crate::features::approvals::Item,
) -> Option<(String, String)> {
    let known = home.credentials(&item.key.host).map(Vec::as_slice).unwrap_or_default();
    let wanted = item.requested_hosts();
    let mut fitting = known.iter().filter(|c| {
        c.well_known == "github"
            && !wanted.is_empty()
            && c.hosts.iter().all(|h| crate::features::github::accounts::is_github_secret("", h))
            && crate::features::approvals::covers(&c.hosts, &wanted)
    });
    match (fitting.next(), fitting.next()) {
        (Some(only), None) => Some((only.id.clone(), only.name.clone())),
        _ => None,
    }
}

/// The name of that credential, for the words.
pub fn credential_name(home: &crate::features::home::Home, item: &crate::features::approvals::Item) -> Option<String> {
    credential_binding(home, item).map(|(_, name)| name)
}

/// What a card for `item` shows, as one string: the request, who gets the credential, the words
/// and the credential itself (id and name). An answer carries it, and is refused if what would be
/// drawn now is not the same (P1: it acts on what the person saw).
pub fn card_fingerprint(
    s: &crate::cx::View,
    home: &crate::features::home::Home,
    item: &crate::features::approvals::Item,
) -> String {
    format!(
        "{}|title={}|words={}|credential={:?}",
        item.as_shown(),
        request_title(s, item),
        request_words(home, item),
        credential_binding(home, item)
    )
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

/// How much of a name or sentence a box wrote is shown on a card.
pub(super) const WHO_LIMIT: usize = 60;

pub(super) const WORDS_LIMIT: usize = 200;

/// Text a box wrote, without control or invisible characters, cut at `limit` with an ellipsis.
pub(super) fn clip(text: &str, limit: usize) -> String {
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
    let who = clip(
        &asking.map_or_else(|| item.sandbox().to_owned(), |b| crate::features::boxes::names::shown(b.title()).name),
        WHO_LIMIT,
    );
    format!("{who} wants to {}", action_phrase(item))
}
