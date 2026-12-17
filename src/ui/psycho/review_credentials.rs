//! The review's credential list (Act 6 SPEC §5, *Choosing a credential*, board 28): every
//! credential the computer holds, with what it is, the App it came through, what it reaches and
//! whether it still signs in. Those that reach the whole request come first, then sign-ins that
//! ended, then the rest, dimmed with what they miss; a dimmed one can still be chosen, since its
//! routes can be out of date.

use crate::app::State;
use crate::features::approvals::{Item, Review, secret_hosts, signed_out, string};
use crate::features::github::accounts::{Kind, Status, account_of, app_through, is_github_host};
use serde::Serialize;
use serde_json::Value;

/// One credential in the list.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CredentialRow {
    pub id: String,
    pub name: String,
    /// The login's first letters; empty for a pasted token, drawn as a key.
    pub initials: String,
    /// *Your login · through discobox-acme · reaches acme*: what it is, the App it came through
    /// (when this desktop knows) and what it reaches.
    pub detail: String,
    /// *Refreshes itself*, *Sign-in ended* or *Needs a new app*; empty for a pasted token.
    pub status: String,
    /// `ok` or `warn`.
    pub tone: String,
    /// *Reconnect*: the sign-in ended.
    pub reconnect: bool,
    /// It reaches everything the request asks for (or its sign-in ended, which it says instead).
    /// Otherwise it is dimmed, and `misses` says why.
    pub fits: bool,
    /// *Doesn’t reach acme/ui*.
    pub misses: String,
    /// *Also sent to evil.example.com*: a credential for a GitHub request that also goes elsewhere.
    /// It can be chosen, but is never chosen for the person.
    pub also: String,
    /// *Needs a new app*: its App is gone from GitHub. Listed with the ended sign-ins.
    pub needs_app: bool,
    pub chosen: bool,
    /// Key suffix of the row (`ui::bound::suffix`): the request's answer and what the row says, so
    /// a press begun before its fit changed lands on nothing (REVIEW.md P3).
    pub bind: String,
}

/// The list, and what can be chosen besides a credential.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CredentialList {
    /// What is chosen: a credential's name, *Choose a credential*, *Selected credential
    /// unavailable*, *Use the server-configured credential* or *+ New credential…*.
    pub title: String,
    pub open: bool,
    /// Nothing can be chosen now (the context is being read, or an answer is out).
    pub disabled: bool,
    /// *Use the server-configured credential*, on a plain request: whether it is chosen.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub server: Option<bool>,
    pub rows: Vec<CredentialRow>,
    /// *New credential…*, on a plain request.
    pub new: bool,
    /// *Connect GitHub*, *Connect a bot login* and *Add a token*, on a GitHub request.
    pub github: bool,
    /// The computer the rows were drawn for (`Scope::key`), which *Reconnect* carries back.
    pub scope: String,
}

/// *Your login*, *Bot login* or *Pasted token*.
fn kind_words(kind: Kind) -> &'static str {
    match kind {
        Kind::User => "Your login",
        Kind::Bot => "Bot login",
        Kind::Token => "Pasted token",
    }
}

/// An owner, or an owner and repository, from a GitHub route's path.
fn target(path: &str) -> Option<String> {
    let path = path.trim_start_matches('/');
    let path = path.strip_prefix("repos/").or_else(|| path.strip_prefix("orgs/")).unwrap_or(path);
    let mut parts = path.split('/');
    let owner = parts.next().filter(|o| !o.is_empty() && !o.contains('*'))?;
    if matches!(owner, "graphql" | "user") {
        return None;
    }
    match parts.next().map(|r| r.trim_end_matches(".git")) {
        Some(repo) if !repo.is_empty() && !repo.contains('*') => Some(format!("{owner}/{repo}")),
        _ => Some(owner.to_owned()),
    }
}

/// *reaches acme*, or *acme/web only*: what Discobox lets the credential reach. GitHub may still
/// limit its App to some repositories, so it never says *can open*.
fn reach(secret: &Value) -> String {
    let mut targets: Vec<String> = Vec::new();
    for route in secret["routes"].as_array().into_iter().flatten() {
        for path in route["paths"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if let Some(t) = target(path).filter(|t| !targets.contains(t)) {
                targets.push(t);
            }
        }
    }
    // An owner covers its repositories.
    let owners: Vec<&String> = targets.iter().filter(|t| !t.contains('/')).collect();
    let repos: Vec<&String> =
        targets.iter().filter(|t| t.split_once('/').is_some_and(|(o, _)| !owners.iter().any(|w| *w == o))).collect();
    if !owners.is_empty() {
        let mut all: Vec<&str> = owners.iter().map(|s| s.as_str()).collect();
        all.extend(repos.iter().map(|s| s.as_str()));
        return format!("reaches {}", all.join(", "));
    }
    if !repos.is_empty() {
        return format!("{} only", repos.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "));
    }
    let hosts = secret_hosts(secret);
    let mut hosts: Vec<&str> = hosts.iter().map(String::as_str).collect();
    hosts.dedup();
    if hosts.is_empty() { String::new() } else { format!("reaches {}", hosts.join(", ")) }
}

/// What a route or host the request asks for is, in a few words: *acme/ui*, or its host.
fn wanted_words(wanted: &str) -> String {
    let route = wanted.rsplit(' ').next().unwrap_or(wanted);
    let (host, path) = route.split_once('/').map_or((route, ""), |(h, p)| (h, p));
    let github = host.split(',').any(|h| h.eq_ignore_ascii_case("github.com") || h.ends_with(".github.com"));
    if github && let Some(t) = target(path) {
        return t;
    }
    host.to_owned()
}

/// *Doesn’t reach acme/ui*, *Doesn’t reach acme/ui and 2 more*.
pub(super) fn misses_words(item: &Item, secret: &Value) -> String {
    let mut missed: Vec<String> = Vec::new();
    for w in item.secret_misses(secret) {
        let words = wanted_words(&w);
        if !missed.contains(&words) {
            missed.push(words);
        }
    }
    match missed.as_slice() {
        [] => "Doesn’t reach what it asks for".into(),
        [one] => format!("Doesn’t reach {one}"),
        [one, rest @ ..] => format!("Doesn’t reach {one} and {} more", rest.len()),
    }
}

fn row(s: &State, review: &Review, secret: &Value) -> Option<CredentialRow> {
    let id = secret["id"].as_str()?.to_owned();
    let item = review.item();
    let account = account_of(secret);
    // A login by its GitHub login (*bill*), a token by its name.
    let name = match &account {
        Some(a) if a.kind != Kind::Token => a.login.clone(),
        _ => string(secret, "name", "Credential").to_owned(),
    };
    let app = account
        .as_ref()
        .filter(|a| a.kind != Kind::Token)
        .and_then(|a| app_through(&s.prefs.github_apps, &s.prefs.github_removed_logins, &item.key.host, a));
    let mut detail: Vec<String> = Vec::new();
    if let Some(a) = &account {
        detail.push(kind_words(a.kind).into());
    }
    if let Some(app) = app.filter(|a| !a.name.is_empty()) {
        detail.push(format!("through {}", app.name));
    }
    let reaches = reach(secret);
    if !reaches.is_empty() {
        detail.push(reaches);
    }
    let ended =
        signed_out(secret) || review.refused(secret) || account.as_ref().is_some_and(|a| a.status == Status::Ended);
    let needs_app = app.is_some_and(|a| a.missing);
    let (status, tone) = if ended {
        ("Sign-in ended", "warn")
    } else if needs_app {
        ("Needs a new app", "warn")
    } else if account.as_ref().is_some_and(|a| a.status == Status::Refreshes) {
        ("Refreshes itself", "ok")
    } else {
        ("", "")
    };
    // An ended sign-in says so, and offers *Reconnect*, rather than what it misses.
    let fits = ended || item.secret_covers(secret);
    let misses = if fits { String::new() } else { misses_words(item, secret) };
    let also = if github_request(item) { also_sent_to(secret) } else { String::new() };
    let bind = crate::ui::bound::suffix(&[&review.bound(), &id, &fits.to_string(), &misses, status, &also]);
    Some(CredentialRow {
        chosen: !review.creating() && *review.secret_id() == id,
        misses,
        also,
        needs_app,
        bind,
        id,
        initials: account
            .as_ref()
            .filter(|a| a.kind != Kind::Token)
            .map(|a| a.login.chars().filter(|c| c.is_alphanumeric()).take(2).collect::<String>().to_lowercase())
            .unwrap_or_default(),
        name,
        detail: detail.join(" · "),
        status: status.into(),
        tone: tone.into(),
        reconnect: ended,
        fits,
    })
}

/// A request for GitHub: its kind says so, or its name does.
fn github_request(item: &Item) -> bool {
    item.data["wellKnownId"] == "github"
        || item.data["name"].as_str().is_some_and(|n| n.to_ascii_lowercase().contains("github"))
}

/// *Also sent to evil.example.com*: the hosts beside GitHub's a credential goes to.
pub(super) fn also_sent_to(secret: &Value) -> String {
    let mut other: Vec<String> = secret_hosts(secret).into_iter().filter(|h| !is_github_host(h)).collect();
    other.dedup();
    match other.as_slice() {
        [] => String::new(),
        [one] => format!("Also sent to {one}"),
        [one, rest @ ..] => format!("Also sent to {one} and {} more", rest.len()),
    }
}

/// The review's credential list.
pub fn list(s: &State, review: &Review) -> CredentialList {
    let item = review.item();
    let mut rows: Vec<CredentialRow> = review.secrets().filter_map(|secret| row(s, review, secret)).collect();
    // Those that reach it all and still work, then ended sign-ins and logins whose App is gone,
    // then the rest; stable within.
    rows.sort_by_key(|r| {
        if r.reconnect || r.needs_app {
            1
        } else if r.fits {
            0
        } else {
            2
        }
    });
    // The title names the chosen login as its row does.
    let chosen = rows.iter().find(|r| r.chosen).map(|r| r.name.clone());
    let title = if review.creating() {
        "+ New credential…".to_owned()
    } else if let Some(name) = chosen {
        name
    } else if !review.secret_id().is_empty() {
        "Selected credential unavailable".to_owned()
    } else if item.scoped() {
        "Choose a credential".to_owned()
    } else {
        "Use the server-configured credential".to_owned()
    };
    let github = github_request(item);
    CredentialList {
        title,
        open: review.list_open(),
        disabled: review.busy() || review.loading(),
        server: (!item.scoped()).then(|| !review.creating() && review.secret_id().is_empty()),
        rows,
        new: !item.scoped(),
        github,
        scope: s.github_scope(&item.key.host).map(|p| p.key()).unwrap_or_default(),
    }
}
