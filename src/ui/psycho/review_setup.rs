//! GitHub setup inside a review (Act 6 SPEC §5, boards 29 and 30): Settings ▸ Credentials' setup
//! (`github.rs`, drawn by `psycho/settings/github.tsx`) in the review's place, under the request it
//! was opened for. `psycho/asks/setup.tsx` draws it.

use super::boxes::Avatar;
use super::github::{GithubModel, SetupView, model_of};
use crate::app::{BoxRef, State};
use crate::features::approvals::{Review, signed_out};
use crate::features::github::accounts::Flow;
use serde::Serialize;

/// The setup, as the right side of the Needs you page draws it.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SetupModel {
    /// Who asked.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avatar: Option<Avatar>,
    /// *web-manager’s request is waiting*, or *This request has already been answered.*
    pub waiting: String,
    pub github: GithubModel,
    /// *Connected as {login}*, once a login was connected for this request.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connected: Option<SetupConnected>,
    /// The footer's words beside *Cancel*: what comes after the App's setup.
    pub then: String,
    /// Under *Add a token*, when it may be used from a whole owner: *This reaches all of acme.
    /// The request asks for acme/web, acme/ui and acme/docs.*
    pub token_reach: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/asks.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SetupConnected {
    pub login: String,
    /// *Picked for web-manager’s request. Nothing is approved yet.*, or why it wasn't.
    pub text: String,
    /// The review is still reading the request again.
    pub reading: bool,
}

pub const ANSWERED: &str = "This request has already been answered.";
pub const THEN: &str = "Then sign in to GitHub, and approve the request.";

/// The requester's name, as the sidebar shows it.
pub fn requester(s: &State, review: &Review) -> String {
    let item = review.item();
    let sandbox = item.sandbox();
    if sandbox.is_empty() {
        return "A task".into();
    }
    let title = s.box_title(&BoxRef::new(&item.key.host, sandbox));
    crate::features::boxes::names::shown(&title).name
}

pub fn model(s: &State, review: &Review, avatar: Option<Avatar>, animate: bool) -> SetupModel {
    let setup = &s.github_setup;
    let name = requester(s, review);
    let env = s.github_setup_env();
    let github =
        model_of(&SetupView { github: &setup.accounts, github_form: &setup.form, project: env.project() }, animate);
    let waiting = if review.resolved() { ANSWERED.to_owned() } else { format!("{name}’s request is waiting") };
    let connected = match (setup.connected(), setup.accounts.flow()) {
        (Some((login, secret)), Flow::Connected { .. }) => Some(connected(review, &name, login, secret)),
        _ => None,
    };
    let then = if github.app != "closed" && setup.then.is_some() { THEN.to_owned() } else { String::new() };
    let token_reach =
        if setup.accounts.token_form() { token_reach(review, &setup.form.scope.text) } else { String::new() };
    SetupModel { avatar, waiting, github, connected, then, token_reach }
}

/// What a pasted token used from a whole owner reaches beyond the request: said, not narrowed, as
/// a token for one owner is how GitHub makes them.
fn token_reach(review: &Review, scope: &str) -> String {
    let scope = scope.trim().trim_end_matches('/');
    let repos = review.item().github_repos().unwrap_or_default();
    if scope.is_empty() || scope.contains('/') || repos.is_empty() {
        return String::new();
    }
    let asked: Vec<&str> =
        repos.iter().map(String::as_str).filter(|r| r.split_once('/').is_some_and(|(o, _)| o == scope)).collect();
    if asked.is_empty() {
        return String::new();
    }
    let list = match asked.as_slice() {
        [one] => (*one).to_owned(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
        [] => String::new(),
    };
    format!("This reaches all of {scope}. The request asks for {list}.")
}

/// What became of the login just connected (`secret`, the id it was saved as), as the review now
/// has it. It is chosen only when it may be chosen unasked; nothing is ever approved here.
fn connected(review: &Review, name: &str, login: &str, secret: Option<&str>) -> SetupConnected {
    let reading = review.loading();
    let secret = secret.and_then(|id| review.preferred_secret(id));
    let chosen = secret.is_some_and(|s| s["id"].as_str() == Some(review.secret_id().as_str()));
    let text = if review.resolved() {
        format!("{ANSWERED} The login stays on the computer for the next request.")
    } else if review.changed() {
        "The request changed meanwhile. Nothing is approved: review it again.".to_owned()
    } else if reading {
        format!("Reading {name}’s request again…")
    } else if chosen {
        format!("Picked for {name}’s request. Nothing is approved yet.")
    } else if let Some(secret) = secret {
        let reach = secret_reach(secret);
        if signed_out(secret) || review.refused(secret) {
            format!("Not picked: {login} can’t sign in. Nothing is approved.")
        } else if review.item().secret_covers(secret) {
            let also = super::review_credentials::also_sent_to(secret);
            let also = also.strip_prefix("Also sent").map_or(also.clone(), |rest| format!("is also sent{rest}"));
            format!("Not picked: {login} {also}. Choose it from the list if it should be. Nothing is approved.")
        } else {
            let misses = super::review_credentials::misses_words(review.item(), secret);
            format!(
                "Not picked: {login} reaches {reach}. {misses}. If an organisation has to approve the install, it may not reach those repositories yet. The request keeps waiting."
            )
        }
    } else {
        format!("Not picked: {name}’s request doesn’t list {login} yet. The request keeps waiting.")
    };
    SetupConnected { login: login.to_owned(), text, reading }
}

/// What a GitHub secret reaches, in words: its owners and repositories.
fn secret_reach(secret: &serde_json::Value) -> String {
    let mut reach: Vec<String> = secret["routes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["hosts"].as_array().is_some_and(|h| h.iter().any(|h| h == "github.com")))
        .flat_map(|r| r["paths"].as_array().cloned().unwrap_or_default())
        .filter_map(|p| {
            p.as_str().map(|p| p.trim_matches('/').trim_end_matches("/**").trim_end_matches(".git").to_owned())
        })
        .filter(|p| !p.is_empty())
        .collect();
    reach.sort();
    reach.dedup();
    if reach.is_empty() { "nothing on GitHub".into() } else { reach.join(", ") }
}
