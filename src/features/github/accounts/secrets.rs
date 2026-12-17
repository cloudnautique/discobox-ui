//! What the computer's secrets say about GitHub: accounts, routes, and what counts as GitHub.

use super::*;
use crate::features::github::app::{self as gh, Endpoints, Failure, Poll};
use crate::prefs::GithubApp;
use crate::settings_catalog::Project;
use serde_json::{Value, json};
use std::time::Duration;

/// Accounts from the server's secrets. A GitHub sign-in is an `oauth` secret named
/// `github-<login>` (`github-bot-<login>` for a bot); a pasted token is any other secret whose
/// routes reach github.com.
pub(super) fn accounts_of(secrets: &[Value], rejections: &[Value]) -> Vec<Account> {
    let rejected = |id: &str| rejections.iter().any(|r| r["secretId"].as_str() == Some(id));
    secrets
        .iter()
        .filter_map(|s| {
            let id = s["id"].as_str()?.to_owned();
            let name = s["name"].as_str().unwrap_or("").to_owned();
            let oauth = s["type"] == "oauth";
            if !is_github_account(s) {
                return None;
            }
            let (kind, login) = match name.strip_prefix("github-bot-") {
                Some(login) if oauth => (Kind::Bot, login.to_owned()),
                _ if oauth => (Kind::User, name.strip_prefix("github-").unwrap_or(&name).to_owned()),
                _ => (Kind::Token, name.clone()),
            };
            let mut orgs: Vec<String> = Vec::new();
            for r in s["routes"].as_array().into_iter().flatten() {
                for p in r["paths"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    let path = p.trim_start_matches('/');
                    let path = path.strip_prefix("repos/").or_else(|| path.strip_prefix("orgs/")).unwrap_or(path);
                    let owner = path.split('/').next().unwrap_or("");
                    let owner = owner.trim_end_matches(".git");
                    if !owner.is_empty()
                        && !owner.contains('*')
                        && owner != "graphql"
                        && owner != "user"
                        && !orgs.iter().any(|o| o == owner)
                    {
                        orgs.push(owner.to_owned());
                    }
                }
            }
            let status = if oauth {
                if rejected(&id) || s["oauth"]["refreshable"] == json!(false) {
                    Status::Ended
                } else {
                    Status::Refreshes
                }
            } else {
                Status::Static
            };
            Some(Account { id, name, login, kind, orgs, status })
        })
        .collect()
}

/// One secret as Settings ▸ Credentials lists it, or `None` when it isn't a GitHub login or token.
pub fn account_of(secret: &Value) -> Option<Account> {
    accounts_of(std::slice::from_ref(secret), &[]).pop()
}

pub(super) fn secret_routes(owners: &[String]) -> Vec<Value> {
    let mut routes = vec![json!({"hosts":["api.github.com"],"methods":["GET"],"paths":["/user"]})];
    for o in owners {
        routes.push(json!({"hosts":["github.com"],"paths":[format!("/{o}/**")]}));
        routes.push(json!({"hosts":["api.github.com"],"paths":[format!("/repos/{o}/**"), format!("/orgs/{o}/**")]}));
    }
    routes.push(json!({"hosts":["api.github.com"],"paths":["/graphql"],"graphql":{"operations":["query"]}}));
    routes
}

pub(super) fn secret_value(tokens: &gh::Tokens, client_id: &str, endpoints: &Endpoints) -> zeroize::Zeroizing<String> {
    /// The login as the server stores it. Its fields borrow the tokens, so no second, unwiped copy
    /// of them is made on the way to the text (sec:t40, cc:t47).
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Login<'a> {
        token: &'a str,
        refresh_token: &'a str,
        token_url: String,
        client_id: &'a str,
        token_request_encoding: &'static str,
        access_token_expires_at: Option<i64>,
    }
    // `accessTokenExpiresAt` is unix milliseconds (SecretValue in the server's API).
    let expires = tokens.expires_in.map(|s| chrono::Utc::now().timestamp_millis() + (s as i64) * 1000);
    let login = Login {
        token: tokens.access.as_str(),
        refresh_token: tokens.refresh.as_ref().map_or("", |r| r.as_str()),
        token_url: format!("{}/login/oauth/access_token", endpoints.web),
        client_id,
        token_request_encoding: "form",
        access_token_expires_at: expires,
    };
    // Room for all of it up front, so the buffer never moves and leaves a half behind.
    let room = 256 + login.token.len() + login.refresh_token.len() + login.token_url.len() + client_id.len();
    let mut bytes = zeroize::Zeroizing::new(Vec::with_capacity(room));
    serde_json::to_writer(&mut *bytes, &login).expect("a login is JSON");
    zeroize::Zeroizing::new(String::from_utf8(std::mem::take(&mut *bytes)).expect("JSON is UTF-8"))
}

/// The device flow, start to finish: a code (announced as soon as there is one), the wait for the
/// person to approve it, then who the login is and where the app is installed.
pub(super) async fn sign_in(
    project: Project,
    endpoints: &Endpoints,
    client_id: &str,
    announce: impl Fn(String, String),
    bot: bool,
    again: Option<String>,
    expect: Option<&str>,
) -> Result<Signed, Failure> {
    let code = gh::device_code(endpoints, client_id).await?;
    announce(code.user_code.clone(), code.verification_uri.clone());
    let mut interval = code.interval.max(1);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(code.expires_in);
    let ran_out = || Failure::Other("The code ran out before it was approved. Connect again for a new one.".to_owned());
    let tokens = loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if tokio::time::Instant::now() > deadline {
            return Err(ran_out());
        }
        match gh::poll(endpoints, client_id, &code.device_code).await? {
            Poll::Pending => {}
            Poll::SlowDown(by) => interval += by.min(30),
            Poll::Signed(tokens) => break tokens,
            Poll::Denied => return Err(Failure::Other("You said no on GitHub, so nothing was connected.".to_owned())),
            Poll::Expired => return Err(ran_out()),
        }
    };
    if tokens.refresh.is_none() {
        return Err(Failure::Other("GitHub sent no refresh token, so Discobox couldn’t keep this login signed in. Turn on “Expire user authorization tokens” for the app on GitHub.".to_owned()));
    }
    let login = gh::user(endpoints, &tokens.access).await?;
    // A reconnect replaces one login: it has to be the same GitHub account that signed in.
    if let Some(expected) = expect
        && !login.login.eq_ignore_ascii_case(expected)
    {
        return Err(Failure::Other(format!(
            "You signed in to GitHub as {}, but this login is {expected}. Nothing was changed. Sign in as {expected} on github.com (a private window helps) and try again.",
            login.login
        )));
    }
    let installs = gh::installations(endpoints, &tokens.access).await?;
    Ok(Signed { project, client_id: client_id.to_owned(), tokens, login, installs, bot, again })
}

/// Whether a route's host is GitHub's: `github.com`, `api.github.com` or any other `*.github.com`
/// (a dot before the suffix, so `evilgithub.com` and `github.com.evil.net` are not), with or
/// without a port or a leading `*.`.
pub fn is_github_host(host: &str) -> bool {
    let host = host.trim().to_ascii_lowercase();
    let host = host
        .rsplit_once(':')
        .filter(|(_, port)| port.chars().all(|c| c.is_ascii_digit()))
        .map_or(host.as_str(), |(h, _)| h);
    host == "github.com" || host.ends_with(".github.com")
}

/// Whether a server secret is sent only to GitHub: it has routes, and every host of every route is
/// GitHub's. One route that also (or only) reaches another host makes it someone else's credential:
/// it would carry GitHub's name while the token goes elsewhere.
pub fn reaches_github(secret: &Value) -> bool {
    let routes = secret["routes"].as_array().map(Vec::as_slice).unwrap_or_default();
    !routes.is_empty()
        && routes.iter().all(|r| {
            let hosts: Vec<&str> = r["hosts"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            !hosts.is_empty() && hosts.iter().all(|h| is_github_host(h))
        })
}

/// Whether the GitHub section lists a server secret: it goes only to GitHub, or it is named
/// `github-…` and nothing says it goes elsewhere. Every other secret belongs to the generic
/// Credentials list, so none is in neither (sec:t41, cx:t45, cx:t74).
pub fn is_github_account(secret: &Value) -> bool {
    let name = secret["name"].as_str().unwrap_or("");
    let routed_elsewhere = secret["routes"].as_array().is_some_and(|r| !r.is_empty()) && !reaches_github(secret);
    reaches_github(secret) || (name.starts_with("github-") && !routed_elsewhere)
}

/// A secret the GitHub section owns: sent to GitHub, or named `github-…` when no host is known.
/// A name alone never claims a secret whose host is known and is not GitHub's: that one is a
/// credential like any other and stays in the Credentials list.
pub fn is_github_secret(name: &str, host: &str) -> bool {
    if host.trim().is_empty() { name.starts_with("github-") } else { is_github_host(host) }
}

/// `owner` or `owner/repo`, as a pasted token is held to.
pub fn valid_scope(scope: &str) -> bool {
    // `.` and `..` are made of allowed characters but are path steps, not names.
    let ok = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))
    };
    let mut parts = scope.split('/');
    let (owner, repo, rest) = (parts.next(), parts.next(), parts.next());
    rest.is_none() && owner.is_some_and(ok) && repo.is_none_or(ok)
}

pub(super) fn token_routes(scope: &str) -> Vec<Value> {
    match scope.split_once('/') {
        None => secret_routes(&[scope.to_owned()]),
        Some((owner, repo)) => vec![
            json!({"hosts":["github.com"],"paths":[format!("/{owner}/{repo}.git/**"), format!("/{owner}/{repo}/**")]}),
            json!({"hosts":["api.github.com"],"paths":[format!("/repos/{owner}/{repo}/**")]}),
            json!({"hosts":["api.github.com"],"paths":["/graphql"],"graphql":{"operations":["query"]}}),
        ],
    }
}

/// Reads the computer's secrets and the server's record of ones it refused. A read that fails
/// says so, rather than passing for an empty list.
pub(super) fn read_job(project: &Project, seq: u64, removed: Option<String>, removal_error: Option<String>) -> Update {
    Update::Read {
        scope: project.scope.clone(),
        seq,
        removed,
        secrets: project
            .api()
            .secrets()
            .list()
            .map(|all| all.into_iter().map(crate::api::Secret::into_json).collect())
            .map_err(|e| e.message().to_owned()),
        rejections: project.api().secrets().rejections().map_err(|e| e.message().to_owned()),
        removal_error,
    }
}

/// The two Apps the offline demo starts with, so every state can be seen: yours, ready, and an
/// org's that was deleted on GitHub.
pub(super) fn demo_apps() -> Vec<GithubApp> {
    let app = |client_id: &str, name: &str, owner: &str, missing: bool, logins: &[&str]| GithubApp {
        client_id: client_id.into(),
        slug: name.into(),
        name: name.into(),
        stage: "ready".into(),
        owner: owner.into(),
        missing,
        public: false,
        logins: logins.iter().map(|l| (*l).to_owned()).collect(),
    };
    vec![
        app("Iv23demo-you", "discobox-demo", "", false, &["github-you"]),
        app("Iv23demo-acme", "acme-discobox", "acme", true, &["github-bot-acme-bot"]),
    ]
}
