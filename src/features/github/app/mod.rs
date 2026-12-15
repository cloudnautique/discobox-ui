//! The GitHub side of "GitHub accounts": the person's own GitHub App, and signing in to it.
//!
//! Three exchanges, none of which needs a secret in this app:
//! - the **manifest flow** makes the app: a loopback page posts the manifest to GitHub, GitHub
//!   redirects back with a one-time code, and that code is exchanged for the app's details. Only
//!   the client ID is kept; the private key and secrets in the answer are dropped unread.
//! - the **device flow** signs a login in: a code to type on github.com, then a poll for tokens.
//! - two reads with the new token, to name the login and list where the app is installed.
//!
//! Hosts are `Endpoints` so tests (and a local fake) can stand in for GitHub.

use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

mod existing;
mod listener;
#[cfg(test)]
pub(crate) mod tests;

pub use existing::{checklist, parse as parse_existing, problems as existing_problems};
pub use listener::{App, convert, listen};

const TIMEOUT: Duration = Duration::from_secs(20);
/// The longest a manifest listener stays open: the browser wait, and a little more.
const LISTEN_FOR: Duration = Duration::from_secs(11 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// `https://github.com`
    pub(in crate::features::github) web: String,
    /// `https://api.github.com`
    api: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints { web: "https://github.com".into(), api: "https://api.github.com".into() }
    }
}

impl Endpoints {
    /// `DISCOBOX_GITHUB_WEB` and `DISCOBOX_GITHUB_API` point the flows at another host (a test
    /// double), and github.com otherwise. This is not GitHub Enterprise Server support: the
    /// routes given to a login's secret name github.com's hosts.
    pub fn from_env() -> Self {
        let mut e = Endpoints::default();
        if let Ok(v) = std::env::var("DISCOBOX_GITHUB_WEB") {
            e.web = v.trim_end_matches('/').to_owned();
        }
        if let Ok(v) = std::env::var("DISCOBOX_GITHUB_API") {
            e.api = v.trim_end_matches('/').to_owned();
        }
        e
    }
}

fn client() -> Result<reqwest::Client, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    with_proxies(reqwest::Client::builder(), |name| std::env::var(name).ok())
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent("discobox-desktop")
        .build()
        .map_err(|e| format!("Couldn’t start a connection to GitHub: {e}"))
}

/// The proxies from the environment, with loopback never sent through one (a local listener or
/// fake is unreachable from a proxy) and `NO_PROXY` honoured on top.
fn with_proxies(builder: reqwest::ClientBuilder, env: impl Fn(&str) -> Option<String>) -> reqwest::ClientBuilder {
    let get = |name: &str| env(name).or_else(|| env(&name.to_lowercase())).filter(|v| !v.is_empty());
    let bypass = format!("localhost,127.0.0.1,::1,{}", get("NO_PROXY").unwrap_or_default());
    let mut builder = builder.no_proxy();
    type Make = fn(String) -> reqwest::Result<reqwest::Proxy>;
    // reqwest uses the first proxy that matches a request, so the scheme-specific ones go first
    // and the catch-all last: it only serves what they don't.
    let kinds: [(&str, Make); 3] = [
        ("HTTP_PROXY", |u| reqwest::Proxy::http(u)),
        ("HTTPS_PROXY", |u| reqwest::Proxy::https(u)),
        ("ALL_PROXY", |u| reqwest::Proxy::all(u)),
    ];
    for (name, make) in kinds {
        if let Some(proxy) = get(name).and_then(|url| make(url).ok()) {
            builder = builder.proxy(proxy.no_proxy(reqwest::NoProxy::from_string(&bypass)));
        }
    }
    builder
}

fn form(pairs: &[(&str, &str)]) -> String {
    url::form_urlencoded::Serializer::new(String::new()).extend_pairs(pairs.iter().copied()).finish()
}

/// What this app reads from GitHub's answers. Anything else in one (the private key, client secret
/// and webhook secret of a new App) is skipped as it is read: it is never held.
const READ: &[&str] = &[
    "message",
    "error",
    "interval",
    "access_token",
    "refresh_token",
    "expires_in",
    "refresh_token_expires_in",
    "client_id",
    "slug",
    "name",
    "html_url",
    "device_code",
    "user_code",
    "verification_uri",
    "login",
    "type",
    "installations",
];

struct Answer(Value);

impl<'de> Deserialize<'de> for Answer {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Answer, D::Error> {
        struct Keep;
        impl<'de> serde::de::Visitor<'de> for Keep {
            type Value = Answer;

            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Answer, A::Error> {
                let mut kept = serde_json::Map::new();
                while let Some(key) = map.next_key::<String>()? {
                    if READ.contains(&key.as_str()) {
                        kept.insert(key, map.next_value::<Value>()?);
                    } else {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
                Ok(Answer(Value::Object(kept)))
            }
        }
        deserializer.deserialize_map(Keep)
    }
}

/// An answer read down to the fields in `READ`; `Null` when it isn't a JSON object.
fn read_answer(body: &[u8]) -> Value {
    serde_json::from_slice::<Answer>(body).map_or(Value::Null, |a| a.0)
}

async fn send(request: reqwest::RequestBuilder) -> Result<(u16, Value), String> {
    let mut response = request.send().await.map_err(|e| format!("Couldn’t reach GitHub: {e}"))?;
    let status = response.status().as_u16();
    // The bytes may hold tokens: they are wiped when dropped.
    let mut body = zeroize::Zeroizing::new(Vec::with_capacity(16 * 1024));
    while let Some(chunk) = response.chunk().await.map_err(|e| format!("GitHub’s answer was cut off: {e}"))? {
        body.extend_from_slice(&chunk);
    }
    Ok((status, read_answer(&body)))
}

/// Why a GitHub step failed: the App is gone, or something that may pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// GitHub doesn’t know the client ID: the App was deleted there.
    Gone,
    /// The App is there but Device Flow is off in its settings.
    DeviceFlowOff,
    /// Anything else (a network error, Device Flow off, a refusal): try again.
    Other(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Other(message)
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Gone => f.write_str("GitHub doesn’t know this app any more. It was probably deleted on GitHub."),
            Failure::DeviceFlowOff => {
                f.write_str("Device Flow is off for this app. Tick “Enable Device Flow” in its settings on GitHub.")
            }
            Failure::Other(message) => f.write_str(message),
        }
    }
}

/// Whether an answer from the device endpoints means the client ID no longer exists.
///
/// GitHub documents `incorrect_client_credentials` for the access-token poll ("you must pass your
/// app's client ID") but says nothing of what `POST /login/device/code` returns for an unknown
/// client ID (docs.github.com ▸ Authorizing OAuth apps ▸ Device flow ▸ Error codes). So, as
/// agreed: any 404, or an `error` of `incorrect_client_credentials` or `Not Found`, or a bare
/// `message` of `Not Found`, means gone. Every other refusal is temporary.
pub fn client_gone(status: u16, body: &Value) -> bool {
    status == 404
        || matches!(body["error"].as_str(), Some("incorrect_client_credentials" | "Not Found"))
        || body["message"].as_str() == Some("Not Found")
}

impl Endpoints {
    /// GitHub's web address without the scheme: what an App's page address starts with.
    pub fn web_host(&self) -> &str {
        self.web.split_once("://").map_or(self.web.as_str(), |(_, host)| host).trim_end_matches('/')
    }
}

/// Opens a page in the person's browser. Only `http(s)` addresses are opened.
pub fn open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("That isn’t a web address.".to_owned());
    }
    launch(url)
}

/// Opens a page this app wrote in the person's browser (the path, never a secret, is the argument).
pub fn open_file(path: &std::path::Path) -> Result<(), String> {
    launch(&path.to_string_lossy())
}

fn launch(target: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut command = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = std::process::Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(target).spawn().map(drop).map_err(|e| format!("Couldn’t open your browser: {e}"))
}

// ---- the manifest flow -------------------------------------------------------------------------

/// What the app asks GitHub for. Device Flow and expiring user tokens are not manifest settings:
/// the first is turned on by hand afterwards, the second is GitHub's default.
pub fn manifest(name: &str, redirect_url: &str, public: bool, admin: bool) -> Value {
    let mut permissions = json!({
        "contents": "write",
        "pull_requests": "write",
        "issues": "write",
        "metadata": "read",
    });
    // Creating a repository or a fork is the one thing that needs this, so it is asked for only
    // when the person ticked it. Workflows are never asked for: nothing here writes them.
    if admin {
        permissions["administration"] = json!("write");
    }
    json!({
        "name": name,
        "url": "https://github.com",
        "redirect_url": redirect_url,
        "public": public,
        "request_oauth_on_install": false,
        "default_permissions": permissions,
    })
}

/// Every permission the app is asked for, in words: the card says exactly this.
pub fn permission_words(admin: bool) -> String {
    let mut words = "Contents, pull requests and issues (read and write), metadata (read-only)".to_owned();
    if admin {
        words.push_str(", and administration (read and write: to create repositories and forks)");
    }
    words.push('.');
    words
}

/// A name for the app to start from: `discobox-` and six random letters and digits. One app serves
/// every computer and its name must be unique across GitHub, so the computer's name is no part of it.
pub fn suggested_name() -> String {
    use rand::Rng;
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut rng = rand::thread_rng();
    let suffix: String = (0..6).map(|_| char::from(CHARS[rng.gen_range(0..CHARS.len())])).collect();
    format!("discobox-{suffix}")
}

/// What is wrong with an app name, in words, or `None` when GitHub would take it: 1 to 34
/// letters, digits, hyphens and spaces.
pub fn name_problem(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        Some("Give the app a name.")
    } else if name.chars().count() > 34 {
        Some("GitHub app names are at most 34 characters.")
    } else if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == ' ') {
        Some("Use letters, digits, hyphens and spaces in the app name.")
    } else {
        None
    }
}

/// What is wrong with an owner (an org's login), or `None`: empty means the person's own account.
pub fn owner_problem(owner: &str) -> Option<&'static str> {
    let owner = owner.trim();
    if owner.is_empty() {
        None
    } else if owner.len() > 39 || !owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Some("An owner is an account or org name: letters, digits and hyphens.")
    } else {
        None
    }
}

/// Where GitHub's "Register new GitHub App" page is: under the person's settings, or an org's.
pub fn new_app_path(owner: &str) -> String {
    match owner.trim() {
        "" => "/settings/apps/new".to_owned(),
        org => format!("/organizations/{org}/settings/apps/new"),
    }
}

/// The App's settings page on GitHub.
pub fn app_settings_url(endpoints: &Endpoints, owner: &str, slug: &str) -> String {
    match owner.trim() {
        "" => format!("{}/settings/apps/{slug}", endpoints.web),
        org => format!("{}/organizations/{org}/settings/apps/{slug}", endpoints.web),
    }
}

/// The page the browser opens first: it posts the manifest to GitHub on load.
pub fn manifest_page(endpoints: &Endpoints, manifest: &Value, state: &str, owner: &str) -> String {
    let action = format!("{}{}?state={}", endpoints.web, new_app_path(owner), state);
    let attr = |s: &str| s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;");
    format!(
        "<!doctype html><meta charset=utf-8><title>Discobox</title>\
         <body style=\"font:15px system-ui;margin:3em\"><p>Opening GitHub…</p>\
         <form id=f method=post action=\"{}\"><input type=hidden name=manifest value=\"{}\">\
         <noscript><button>Continue to GitHub</button></noscript></form>\
         <script>document.getElementById('f').submit()</script>",
        attr(&action),
        attr(&manifest.to_string())
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DeviceCode {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    #[serde(default = "five")]
    pub interval: u64,
}

fn five() -> u64 {
    5
}

pub async fn device_code(endpoints: &Endpoints, client_id: &str) -> Result<DeviceCode, Failure> {
    let request = client()?
        .post(format!("{}/login/device/code", endpoints.web))
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form(&[("client_id", client_id)]));
    let (status, body) = send(request).await?;
    if client_gone(status, &body) {
        return Err(Failure::Gone);
    }
    if let Some(error) = body["error"].as_str() {
        return Err(match error {
            "device_flow_disabled" => Failure::DeviceFlowOff,
            other => Failure::Other(format!("GitHub refused the sign-in: {other}.")),
        });
    }
    if !(200..300).contains(&status) {
        return Err(Failure::Other(format!("GitHub refused the sign-in (HTTP {status}).")));
    }
    serde_json::from_value(body).map_err(|_| Failure::Other("GitHub’s answer had no sign-in code.".to_owned()))
}

/// Asks whether GitHub still knows the App: a device-code request, whose code is dropped unused.
pub async fn probe(endpoints: &Endpoints, client_id: &str) -> Result<(), Failure> {
    device_code(endpoints, client_id).await.map(drop)
}

/// What the tokens are, as GitHub sent them.
#[derive(Clone, PartialEq, Eq)]
pub struct Tokens {
    pub(in crate::features::github) access: zeroize::Zeroizing<String>,
    pub(in crate::features::github) refresh: Option<zeroize::Zeroizing<String>>,
    /// Seconds the access token lasts, from now.
    pub(in crate::features::github) expires_in: Option<u64>,
    /// Seconds the refresh token lasts, from now.
    pub(in crate::features::github) refresh_expires_in: Option<u64>,
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Tokens(..)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Poll {
    /// Not approved yet: ask again after `interval`.
    Pending,
    /// Ask again after the interval grows by this many seconds.
    SlowDown(u64),
    Signed(Tokens),
    Denied,
    Expired,
}

pub async fn poll(endpoints: &Endpoints, client_id: &str, device_code: &str) -> Result<Poll, Failure> {
    let request = client()?
        .post(format!("{}/login/oauth/access_token", endpoints.web))
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form(&[
            ("client_id", client_id),
            ("device_code", device_code),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ]));
    let (status, body) = send(request).await?;
    classify_poll(status, body)
}

fn classify_poll(status: u16, mut body: Value) -> Result<Poll, Failure> {
    if client_gone(status, &body) {
        return Err(Failure::Gone);
    }
    if let Some(error) = body["error"].as_str() {
        return match error {
            "authorization_pending" => Ok(Poll::Pending),
            "slow_down" => Ok(Poll::SlowDown(body["interval"].as_u64().unwrap_or(5))),
            "expired_token" => Ok(Poll::Expired),
            "access_denied" => Ok(Poll::Denied),
            "device_flow_disabled" => Err(Failure::Other("Device Flow is off for this app.".to_owned())),
            other => Err(Failure::Other(format!("GitHub refused the sign-in: {other}."))),
        };
    }
    // The tokens are moved out of the answer into wiping strings, not copied.
    let mut secret = |k: &str| match body.as_object_mut().and_then(|m| m.remove(k)) {
        Some(Value::String(t)) if !t.is_empty() => Some(zeroize::Zeroizing::new(t)),
        _ => None,
    };
    let Some(access) = secret("access_token") else {
        return Err(Failure::Other(format!("GitHub’s answer had no token (HTTP {status}).")));
    };
    let refresh = secret("refresh_token");
    Ok(Poll::Signed(Tokens {
        access,
        refresh,
        expires_in: body["expires_in"].as_u64(),
        refresh_expires_in: body["refresh_token_expires_in"].as_u64(),
    }))
}

// ---- reading with the new token ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub(in crate::features::github) login: String,
    /// `User` or `Bot`, as GitHub types the account.
    pub(in crate::features::github) kind: String,
}

pub async fn user(endpoints: &Endpoints, token: &str) -> Result<Login, String> {
    let request = client()?
        .get(format!("{}/user", endpoints.api))
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", format!("Bearer {token}"));
    let (status, body) = send(request).await?;
    match body["login"].as_str() {
        Some(login) if (200..300).contains(&status) => {
            Ok(Login { login: login.to_owned(), kind: body["type"].as_str().unwrap_or("User").to_owned() })
        }
        _ => Err(format!("GitHub wouldn’t say who this is (HTTP {status}).")),
    }
}

/// Installations GitHub lists per page, and the most pages read (2,000 accounts): a login with
/// more than a page of them must not be given routes for the first page only (cx:t51).
const INSTALLATIONS_PER_PAGE: usize = 100;
const INSTALLATIONS_MAX_PAGES: usize = 20;

/// The accounts the app is installed on that this login can reach, every page of them.
pub async fn installations(endpoints: &Endpoints, token: &str) -> Result<Vec<String>, String> {
    let mut logins = Vec::new();
    for page in 1..=INSTALLATIONS_MAX_PAGES {
        let request = client()?
            .get(format!("{}/user/installations?per_page={INSTALLATIONS_PER_PAGE}&page={page}", endpoints.api))
            .header("Accept", "application/vnd.github+json")
            .header("Authorization", format!("Bearer {token}"));
        let (status, body) = send(request).await?;
        if !(200..300).contains(&status) {
            return Err(format!("GitHub wouldn’t list where the app is installed (HTTP {status})."));
        }
        let listed = body["installations"].as_array().map_or(0, Vec::len);
        logins.extend(
            body["installations"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|i| i["account"]["login"].as_str().map(str::to_owned)),
        );
        let total = body["total_count"].as_u64().map_or(usize::MAX, |t| t as usize);
        if listed < INSTALLATIONS_PER_PAGE || logins.len() >= total {
            return Ok(logins);
        }
    }
    Err("GitHub lists more places this app is installed than Discobox reads.".into())
}
