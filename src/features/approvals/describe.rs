//! What a request says, in our words: the one description every surface that shows a request
//! draws from, and the one an answer is checked against.

use super::{Item, RouteKind, covers, string};
use crate::cx::View;
use crate::features::home::Credential;

/// How much of a name or sentence a box wrote is shown on a card.
pub(crate) const WHO_LIMIT: usize = 60;

const WORDS_LIMIT: usize = 200;

/// A request as a person is shown it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestFacts {
    /// What it would let the box do, as a verb phrase: *open a pull request*.
    pub action: String,
    /// *Triage 4 new issues wants to open a pull request*.
    pub title: String,
    /// What it is for and with which credential: *to acme/web with your GitHub token github-acme*,
    /// or, with no repository, the box's justification cleaned and cut short.
    pub words: String,
    /// The id and name of the one credential *Allow once* would bind, when the words name one.
    pub credential: Option<(String, String)>,
    /// *Allow once* and *Deny* can answer it ([`Item::answerable_inline`]).
    pub inline: bool,
    /// All of the above and the request itself, as one string: who gets the credential, the words
    /// and the credential (id and name). An answer carries it, and is refused if what would be
    /// drawn now is not the same (P1: it acts on what the person saw).
    pub shown: String,
}

/// Describes `item`. `known` is what its computer's credentials are known to be.
pub fn describe(v: &View, known: &[Credential], item: &Item) -> RequestFacts {
    let action = action_phrase(item);
    let credential = credential_binding(known, item);
    let words = match item.github_repo() {
        Some(repo) => {
            let prep = if action.starts_with("push") || action.starts_with("open") { "to" } else { "in" };
            format!("{prep} {repo} with your {}", credential_phrase(credential.as_ref()))
        }
        None => clip(string(&item.data, "justification", ""), WORDS_LIMIT),
    };
    let asking = v.host(&item.key.host).and_then(|h| h.find(item.sandbox()));
    // The box's name is its own words: cleaned and cut short so it can never push out or imitate
    // what the request is for, which is ours.
    let who = clip(
        &asking.map_or_else(|| item.sandbox().to_owned(), |b| crate::features::boxes::names::shown(&b.title()).name),
        WHO_LIMIT,
    );
    let title = format!("{who} wants to {action}");
    let shown = format!("{}|title={title}|words={words}|credential={credential:?}", item.as_shown());
    RequestFacts { action, title, words, credential, inline: item.answerable_inline(), shown }
}

fn action_phrase(item: &Item) -> String {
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
    let name = string(&item.data, "name", string(&item.data, "wellKnownId", "a credential"));
    match item.kind() {
        "trust" => format!("trust {}", clip(string(&item.data, "host", "a host"), WHO_LIMIT)),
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
fn credential_binding(known: &[Credential], item: &Item) -> Option<(String, String)> {
    let wanted = item.requested_hosts();
    let mut fitting = known.iter().filter(|c| {
        c.well_known == "github"
            && !wanted.is_empty()
            && c.hosts.iter().all(|h| crate::features::github::accounts::is_github_secret("", h))
            && covers(&c.hosts, &wanted)
    });
    match (fitting.next(), fitting.next()) {
        (Some(only), None) => Some((only.id.clone(), only.name.clone())),
        _ => None,
    }
}

/// The credential a request would use, as a phrase after *with your*: *GitHub token github-acme*
/// when one is bound, else just *GitHub*. The name the box gave the request never chooses or
/// names it.
fn credential_phrase(binding: Option<&(String, String)>) -> String {
    match binding {
        Some((_, name)) if name.to_lowercase().contains("token") => name.clone(),
        Some((_, name)) => format!("GitHub token {name}"),
        None => "GitHub".to_owned(),
    }
}

/// Text a box wrote, without control or invisible characters, cut at `limit` with an ellipsis.
pub(crate) fn clip(text: &str, limit: usize) -> String {
    let clean = crate::activity::clean_text(text, usize::MAX);
    if clean.chars().count() <= limit {
        clean
    } else {
        format!("{}\u{2026}", clean.chars().take(limit).collect::<String>().trim_end())
    }
}
