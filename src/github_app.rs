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

const TIMEOUT: Duration = Duration::from_secs(20);
/// The longest a manifest listener stays open: the browser wait, and a little more.
const LISTEN_FOR: Duration = Duration::from_secs(11 * 60);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// `https://github.com`
    pub web: String,
    /// `https://api.github.com`
    pub api: String,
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

async fn send(request: reqwest::RequestBuilder) -> Result<(u16, Value), String> {
    let response = request.send().await.map_err(|e| format!("Couldn’t reach GitHub: {e}"))?;
    let status = response.status().as_u16();
    let body = response.bytes().await.map_err(|e| format!("GitHub’s answer was cut off: {e}"))?;
    let value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    Ok((status, value))
}

/// Why a GitHub step failed: the App is gone, or something that may pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// GitHub doesn’t know the client ID: the App was deleted there.
    Gone,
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

/// Opens a page in the person's browser. Only `http(s)` addresses are opened.
pub fn open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("That isn’t a web address.".to_owned());
    }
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
    command.arg(url).spawn().map(drop).map_err(|e| format!("Couldn’t open your browser: {e}"))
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

/// A one-shot loopback listener for the manifest flow.
pub struct Listener {
    pub port: u16,
    pub state: String,
    /// The one-time key the page this app opens carries (`/start?key=…`).
    pub start_key: String,
    /// The one-time code GitHub redirected back with.
    pub code: tokio::sync::oneshot::Receiver<String>,
}

/// The request's head, read until the blank line that ends the headers, so a client that sends
/// its request line first and its `Host` after is judged on all of it. It is cut off at
/// `MAX_HEAD` bytes or `HEAD_WITHIN`, whichever comes first; what was read then is the head.
async fn read_head(conn: &mut tokio::net::TcpStream) -> String {
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    let _ = tokio::time::timeout(HEAD_WITHIN, async {
        while head.len() < MAX_HEAD && !head.windows(4).any(|w| w == b"\r\n\r\n") {
            match conn.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => head.extend_from_slice(&buf[..n]),
            }
        }
    })
    .await;
    String::from_utf8_lossy(&head).into_owned()
}

/// The most of a request's head that is read, and the longest it is waited for.
const MAX_HEAD: usize = 16 * 1024;
const HEAD_WITHIN: Duration = Duration::from_secs(5);

/// Whether the request's `Host` is exactly the loopback address and port this listener gave out.
fn host_is_ours(head: &str, port: u16) -> bool {
    let want = format!("127.0.0.1:{port}");
    let mut hosts = head.lines().skip(1).take_while(|l| !l.is_empty()).filter_map(|l| {
        let (name, value) = l.split_once(':')?;
        name.trim().eq_ignore_ascii_case("host").then(|| value.trim())
    });
    // Exactly one Host, and it is ours.
    matches!((hosts.next(), hosts.next()), (Some(h), None) if h == want)
}

/// What the listener's connections share: the one place the code goes, and the one-time key
/// `/start` needs.
struct Shared {
    tx: Option<tokio::sync::oneshot::Sender<String>>,
    start_key: Option<String>,
}

/// A code GitHub redirects back with: lower-case hex, 20 characters. Anything else is not it.
fn is_code(code: &str) -> bool {
    code.len() == 20 && code.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn random_hex() -> String {
    use rand::RngCore;
    let mut raw = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut raw);
    raw.iter().map(|b| format!("{b:02x}")).collect()
}

/// Starts the listener: `/start` posts the manifest (once, and only with the key in the URL this
/// app opened), `/callback` receives the code. Each connection is served on its own, so one that
/// says nothing can't hold up the callback. It serves until the code arrives or the receiver is
/// dropped.
pub async fn listen(
    endpoints: Endpoints,
    name: String,
    owner: String,
    public: bool,
    admin: bool,
) -> Result<Listener, String> {
    let socket = TcpListener::bind(("127.0.0.1", 0)).await.map_err(|e| format!("Couldn’t listen for GitHub: {e}"))?;
    let port = socket.local_addr().map_err(|e| e.to_string())?.port();
    let state = random_hex();
    let start_key = random_hex();
    let (tx, rx) = tokio::sync::oneshot::channel();
    let manifest = manifest(&name, &format!("http://127.0.0.1:{port}/callback"), public, admin);
    let shared =
        std::sync::Arc::new(std::sync::Mutex::new(Shared { tx: Some(tx), start_key: Some(start_key.clone()) }));
    let done = std::sync::Arc::new(tokio::sync::Notify::new());
    let want = state.clone();
    tokio::spawn({
        let (shared, done) = (shared.clone(), done.clone());
        async move {
            let deadline = tokio::time::Instant::now() + LISTEN_FOR;
            loop {
                // The listener belongs to the attempt: it ends when the code's receiver is dropped
                // (cancelled, replaced, timed out) and in any case after `LISTEN_FOR`.
                let closed = async {
                    let waiting = shared.lock().unwrap().tx.is_some();
                    if waiting { futures_closed(&shared).await } else { std::future::pending().await }
                };
                let accepted = tokio::select! {
                    accepted = socket.accept() => accepted,
                    () = closed => return,
                    () = done.notified() => return,
                    () = tokio::time::sleep_until(deadline) => return,
                };
                let Ok((conn, _)) = accepted else { return };
                let (endpoints, manifest, want, owner) =
                    (endpoints.clone(), manifest.clone(), want.clone(), owner.clone());
                let (shared, done) = (shared.clone(), done.clone());
                tokio::spawn(async move {
                    serve(conn, port, &endpoints, &manifest, &want, &owner, &shared).await;
                    if shared.lock().unwrap().tx.is_none() {
                        done.notify_one();
                    }
                });
            }
        }
    });
    Ok(Listener { port, state, start_key, code: rx })
}

/// Waits until the receiver of the code has gone.
async fn futures_closed(shared: &std::sync::Mutex<Shared>) {
    loop {
        let gone = shared.lock().unwrap().tx.as_ref().is_none_or(tokio::sync::oneshot::Sender::is_closed);
        if gone {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Answers one connection.
async fn serve(
    mut conn: tokio::net::TcpStream,
    port: u16,
    endpoints: &Endpoints,
    manifest: &Value,
    want: &str,
    owner: &str,
    shared: &std::sync::Mutex<Shared>,
) {
    let head = read_head(&mut conn).await;
    // Only the page this app opened, on the address it opened, is answered: a page on another
    // site that rebinds its name to loopback, or any other local client, is not.
    if !host_is_ours(&head, port) {
        let reply = "HTTP/1.1 421 Misdirected Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = conn.write_all(reply.as_bytes()).await;
        let _ = conn.shutdown().await;
        return;
    }
    let target = head.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("/").to_owned();
    let url = url::Url::parse(&format!("http://127.0.0.1{target}")).ok();
    let query = |k: &str| url.as_ref().and_then(|u| u.query_pairs().find(|(q, _)| q == k).map(|(_, v)| v.into_owned()));
    let (status, body) = match url.as_ref().map(|u| u.path()) {
        // The key is in the URL this app opened and is used up by the first page it opens: another
        // program on this computer that finds the port can't ask for the page.
        Some("/start") => {
            let allowed = {
                let mut shared = shared.lock().unwrap();
                match (&shared.start_key, query("key")) {
                    (Some(key), Some(given)) if *key == given => shared.start_key.take().is_some(),
                    _ => false,
                }
            };
            if allowed {
                ("200 OK", manifest_page(endpoints, manifest, want, owner))
            } else {
                ("403 Forbidden", "This page opens only from Discobox.".to_owned())
            }
        }
        Some("/callback") if query("state").as_deref() == Some(want) => match query("code") {
            Some(code) if is_code(&code) => {
                if let Some(tx) = shared.lock().unwrap().tx.take() {
                    let _ = tx.send(code);
                }
                (
                    "200 OK",
                    "<!doctype html><meta charset=utf-8><body style=\"font:15px system-ui;margin:3em\">\
                     <p>Your GitHub app is created. You can close this tab and go back to Discobox.</p>"
                        .to_owned(),
                )
            }
            Some(_) => ("400 Bad Request", "That isn’t a code GitHub gives.".to_owned()),
            None => ("400 Bad Request", "GitHub sent no code.".to_owned()),
        },
        Some("/callback") => ("400 Bad Request", "That doesn’t match this sign-in.".to_owned()),
        _ => ("404 Not Found", "Not found.".to_owned()),
    };
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = conn.write_all(reply.as_bytes()).await;
    let _ = conn.shutdown().await;
}

/// The app GitHub made. The answer also carries a private key, a client secret and a webhook
/// secret; none is deserialised, so none is ever held.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct App {
    pub client_id: String,
    pub slug: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub html_url: String,
}

impl Listener {
    /// The address this app opens in the browser.
    pub fn start_url(&self) -> String {
        format!("http://127.0.0.1:{}/start?key={}", self.port, self.start_key)
    }
}

/// Finishes the manifest flow: GitHub trades the code for the app, which must be the one asked
/// for (by name or by the slug GitHub makes of it), since the code came back through a page any
/// program on this computer could have sent.
pub async fn convert(endpoints: &Endpoints, code: &str, expected_name: &str) -> Result<App, String> {
    let url = format!("{}/app-manifests/{}/conversions", endpoints.api, code);
    let request = client()?.post(url).header("Accept", "application/vnd.github+json");
    let (status, body) = send(request).await?;
    if !(200..300).contains(&status) {
        let why = body["message"].as_str().unwrap_or("GitHub refused it");
        return Err(format!("GitHub wouldn’t finish creating the app (HTTP {status}): {why}."));
    }
    let app: App =
        serde_json::from_value(body).map_err(|_| "GitHub’s answer didn’t include the app’s client ID.".to_owned())?;
    if !app_is_named(&app, expected_name) {
        return Err(format!(
            "GitHub made an app called “{}”, not “{expected_name}”, so Discobox didn’t use it.",
            crate::activity::clean_text(&app.name, 80)
        ));
    }
    Ok(app)
}

/// The app's name, or its slug, is the name that was asked for.
fn app_is_named(app: &App, expected: &str) -> bool {
    let expected = expected.trim();
    let slug: String =
        expected.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    !expected.is_empty() && (app.name.eq_ignore_ascii_case(expected) || app.slug == slug)
}

// ---- the device flow ---------------------------------------------------------------------------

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
        return Err(Failure::Other(match error {
            "device_flow_disabled" => {
                "Device Flow is off for this app. Tick “Enable Device Flow” in its settings on GitHub.".to_owned()
            }
            other => format!("GitHub refused the sign-in: {other}."),
        }));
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
    pub access: zeroize::Zeroizing<String>,
    pub refresh: Option<zeroize::Zeroizing<String>>,
    /// Seconds the access token lasts, from now.
    pub expires_in: Option<u64>,
    /// Seconds the refresh token lasts, from now.
    pub refresh_expires_in: Option<u64>,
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
    classify_poll(status, &body)
}

fn classify_poll(status: u16, body: &Value) -> Result<Poll, Failure> {
    if client_gone(status, body) {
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
    let Some(access) = body["access_token"].as_str().filter(|t| !t.is_empty()) else {
        return Err(Failure::Other(format!("GitHub’s answer had no token (HTTP {status}).")));
    };
    let secret = |k: &str| body[k].as_str().filter(|t| !t.is_empty()).map(|t| zeroize::Zeroizing::new(t.to_owned()));
    Ok(Poll::Signed(Tokens {
        access: zeroize::Zeroizing::new(access.to_owned()),
        refresh: secret("refresh_token"),
        expires_in: body["expires_in"].as_u64(),
        refresh_expires_in: body["refresh_token_expires_in"].as_u64(),
    }))
}

// ---- reading with the new token ---------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub login: String,
    /// `User` or `Bot`, as GitHub types the account.
    pub kind: String,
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

/// The accounts the app is installed on that this login can reach.
pub async fn installations(endpoints: &Endpoints, token: &str) -> Result<Vec<String>, String> {
    let request = client()?
        .get(format!("{}/user/installations?per_page=100", endpoints.api))
        .header("Accept", "application/vnd.github+json")
        .header("Authorization", format!("Bearer {token}"));
    let (status, body) = send(request).await?;
    if !(200..300).contains(&status) {
        return Err(format!("GitHub wouldn’t list where the app is installed (HTTP {status})."));
    }
    Ok(body["installations"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| i["account"]["login"].as_str().map(str::to_owned))
        .collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_suggested_name_is_discobox_and_a_random_suffix_and_the_manifest_points_at_github() {
        let (a, b) = (suggested_name(), suggested_name());
        for name in [&a, &b] {
            assert!(name.starts_with("discobox-") && name.len() == "discobox-".len() + 6, "{name}");
            assert_eq!(name_problem(name), None);
        }
        assert_ne!(a, b, "the suffix is random");
        assert_eq!(manifest("n", "http://127.0.0.1:1/cb", false, false)["url"], "https://github.com");
    }

    #[test]
    fn an_app_name_github_would_refuse_is_said_so() {
        assert!(name_problem("  ").is_some());
        assert!(name_problem(&"a".repeat(35)).is_some());
        assert!(name_problem("bad_name!").is_some());
        assert_eq!(name_problem("my app-1"), None);
    }

    /// A stand-in for github.com and api.github.com on one loopback port: it answers by path and
    /// records what it was sent.
    pub(crate) struct Fake {
        pub endpoints: Endpoints,
        pub seen: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    pub(crate) async fn fake(routes: Vec<(&'static str, u16, String)>) -> Fake {
        let socket = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut conn, _)) = socket.accept().await else { return };
                let mut buf = vec![0u8; 8192];
                let n = conn.read(&mut buf).await.unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).into_owned();
                log.lock().unwrap().push(head.clone());
                let path = head.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("/");
                let (status, body) = routes
                    .iter()
                    .find(|(p, _, _)| path.starts_with(p))
                    .map_or((404, "{}".to_owned()), |(_, s, b)| (*s, b.clone()));
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = conn.write_all(reply.as_bytes()).await;
            }
        });
        Fake { endpoints: Endpoints { web: base.clone(), api: base }, seen }
    }

    /// With a proxy configured, loopback is still reached directly, and other hosts go through it
    /// unless `NO_PROXY` names them.
    #[tokio::test]
    async fn loopback_is_never_proxied_and_no_proxy_is_honoured() {
        let proxy = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let url = format!("http://{}", proxy.local_addr().unwrap());
        let env = |no_proxy: &'static str| {
            let url = url.clone();
            move |name: &str| match name {
                "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY" => Some(url.clone()),
                "NO_PROXY" => Some(no_proxy.to_owned()),
                _ => None,
            }
        };
        let seen = tokio::spawn(async move { proxy.accept().await.is_ok() });
        let fake = fake(vec![("/ok", 200, "{}".into())]).await;
        let direct = with_proxies(reqwest::Client::builder(), env("")).build().unwrap();
        assert_eq!(direct.get(format!("{}/ok", fake.endpoints.api)).send().await.unwrap().status(), 200);
        assert!(!seen.is_finished(), "the loopback request went through the proxy");
        // A named exception is honoured; anything else is sent to the proxy.
        let skip = with_proxies(reqwest::Client::builder(), env("203.0.113.7")).build().unwrap();
        let _ = skip.get("http://203.0.113.7:81/").timeout(Duration::from_millis(300)).send().await;
        assert!(!seen.is_finished(), "NO_PROXY was ignored");
        let via = with_proxies(reqwest::Client::builder(), env("")).build().unwrap();
        let _ = via.get("http://203.0.113.8:81/").timeout(Duration::from_millis(300)).send().await;
        assert!(seen.await.unwrap(), "other hosts should use the proxy");
    }

    /// A scheme's own proxy wins over `ALL_PROXY`, whatever order the variables were set in; the
    /// catch-all serves what has none.
    #[tokio::test]
    async fn a_scheme_specific_proxy_beats_the_catch_all() {
        let _ = rustls::crypto::ring::default_provider().install_default();
        async fn proxy() -> (String, tokio::task::JoinHandle<Option<String>>) {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let first_line = tokio::spawn(async move {
                let (conn, _) = tokio::time::timeout(Duration::from_secs(3), listener.accept()).await.ok()?.ok()?;
                let mut line = String::new();
                tokio::io::AsyncBufReadExt::read_line(&mut tokio::io::BufReader::new(conn), &mut line).await.ok()?;
                Some(line)
            });
            (url, first_line)
        }
        for (scheme_var, url) in [("HTTPS_PROXY", "https://example.test/"), ("HTTP_PROXY", "http://example.test/")] {
            let (specific, specific_saw) = proxy().await;
            let (catch_all, catch_all_saw) = proxy().await;
            let env = {
                let (specific, catch_all) = (specific.clone(), catch_all.clone());
                move |name: &str| match name {
                    n if n == scheme_var => Some(specific.clone()),
                    "ALL_PROXY" => Some(catch_all.clone()),
                    _ => None,
                }
            };
            let http = with_proxies(reqwest::Client::builder(), env).build().unwrap();
            let _ = http.get(url).timeout(Duration::from_millis(500)).send().await;
            let line = specific_saw.await.unwrap().unwrap_or_default();
            assert!(line.contains("example.test"), "{scheme_var} should carry {url}: {line:?}");
            catch_all_saw.abort();
            assert!(catch_all_saw.await.is_err(), "ALL_PROXY took a request {scheme_var} should have");
        }
        // With only the catch-all set, it serves both.
        let (catch_all, saw) = proxy().await;
        let env = move |name: &str| (name == "ALL_PROXY").then(|| catch_all.clone());
        let http = with_proxies(reqwest::Client::builder(), env).build().unwrap();
        let _ = http.get("https://example.test/").timeout(Duration::from_millis(500)).send().await;
        assert!(saw.await.unwrap().unwrap_or_default().contains("example.test"));
    }

    /// A request that names another host (a rebound DNS name) gets nothing, not the page with the
    /// state in it, and does not use up the one callback.
    #[tokio::test]
    async fn the_loopback_listener_answers_only_its_own_address() {
        let fake = fake(vec![]).await;
        let listener = listen(fake.endpoints.clone(), "discobox-me".into(), String::new(), false, false).await.unwrap();
        let ask = |host: &'static str, path: String| {
            let port = listener.port;
            async move {
                let mut conn = tokio::net::TcpStream::connect(("127.0.0.1", port)).await.unwrap();
                let request = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
                conn.write_all(request.as_bytes()).await.unwrap();
                let mut out = String::new();
                tokio::io::AsyncReadExt::read_to_string(&mut conn, &mut out).await.unwrap();
                out
            }
        };
        let rebound = ask("evil.example", "/start".into()).await;
        assert!(rebound.starts_with("HTTP/1.1 421"), "{rebound}");
        assert!(!rebound.contains(&listener.state), "the state is never shown to another host");
        let wrong_port = ask("127.0.0.1:1", "/start".into()).await;
        assert!(wrong_port.starts_with("HTTP/1.1 421"), "{wrong_port}");
        // Its own address still gets the page.
        let ours: &'static str = Box::leak(format!("127.0.0.1:{}", listener.port).into_boxed_str());
        // The page needs the key in the URL this app opened; without it nothing is served, and a
        // wrong attempt doesn't use the key up.
        let keyless = ask(ours, "/start".into()).await;
        assert!(keyless.starts_with("HTTP/1.1 403") && !keyless.contains(&listener.state), "{keyless}");
        let wrong = ask(ours, "/start?key=nope".into()).await;
        assert!(wrong.starts_with("HTTP/1.1 403"), "{wrong}");
        let page = ask(ours, format!("/start?key={}", listener.start_key)).await;
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("/settings/apps/new?state="), "{page}");
        let again = ask(ours, format!("/start?key={}", listener.start_key)).await;
        assert!(again.starts_with("HTTP/1.1 403"), "the key is used up by the first page: {again}");
        // A head that arrives in pieces is read whole before its Host is judged.
        let mut conn = tokio::net::TcpStream::connect(("127.0.0.1", listener.port)).await.unwrap();
        conn.write_all(b"GET /nowhere HTTP/1.1\r\n").await.unwrap();
        tokio::time::sleep(Duration::from_millis(150)).await;
        conn.write_all(format!("Host: {ours}\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut out = String::new();
        tokio::io::AsyncReadExt::read_to_string(&mut conn, &mut out).await.unwrap();
        assert!(out.starts_with("HTTP/1.1 404"), "judged on its whole head, so not a 421: {out}");
        assert!(host_is_ours("GET / HTTP/1.1\r\nhost: 127.0.0.1:9\r\n\r\n", 9));
        assert!(!host_is_ours("GET / HTTP/1.1\r\n\r\n", 9), "no Host is not ours");
        assert!(!host_is_ours("GET / HTTP/1.1\r\nHost: 127.0.0.1:9\r\nHost: evil.example\r\n\r\n", 9));
    }

    /// The app asks for administration (creating repositories and forks) only when ticked, never for
    /// workflows, and the words on the card name every permission the manifest holds.
    #[test]
    fn the_manifest_asks_for_administration_only_when_ticked_and_the_card_names_every_permission() {
        let plain = manifest("n", "http://127.0.0.1:1/callback", false, false);
        let perms = plain["default_permissions"].as_object().unwrap();
        assert!(!perms.contains_key("administration") && !perms.contains_key("workflows"), "{perms:?}");
        let wide = manifest("n", "http://127.0.0.1:1/callback", false, true);
        assert_eq!(wide["default_permissions"]["administration"], "write");
        assert!(wide["default_permissions"].get("workflows").is_none());
        for (admin, manifest) in [(false, &plain), (true, &wide)] {
            let words = permission_words(admin).replace(' ', "_").to_lowercase();
            for key in manifest["default_permissions"].as_object().unwrap().keys() {
                // `pull_requests` is said as "pull requests".
                assert!(
                    words.contains(key.as_str()) || words.contains(&key.replace('_', "")),
                    "{key} is not named: {words}"
                );
            }
        }
    }

    #[tokio::test]
    async fn the_manifest_flow_ends_with_only_the_client_id() {
        let fake = fake(vec![(
            "/app-manifests/0123456789abcdef0123/conversions",
            201,
            r#"{"id":1,"slug":"discobox-me","name":"discobox-me","client_id":"Iv23abc","client_secret":"S","pem":"P","webhook_secret":"W","html_url":"https://github.com/apps/discobox-me"}"#.into(),
        )])
        .await;
        let listener = listen(fake.endpoints.clone(), "discobox-me".into(), String::new(), false, false).await.unwrap();
        let http = client().unwrap();
        // The first page posts the manifest, with this app's redirect.
        let start = http.get(listener.start_url()).send().await.unwrap();
        let page = start.text().await.unwrap();
        assert!(page.contains("/settings/apps/new?state="), "{page}");
        assert!(!page.contains("administration") && !page.contains("workflows"), "not asked for unless ticked");
        assert!(page.contains(&format!("127.0.0.1:{}/callback", listener.port)), "{page}");
        assert!(page.contains("pull_requests"));
        // A callback with the wrong state is refused and gives no code.
        let wrong =
            http.get(format!("http://127.0.0.1:{}/callback?code=bad&state=nope", listener.port)).send().await.unwrap();
        assert_eq!(wrong.status().as_u16(), 400);
        // A code that isn't the shape GitHub gives is refused and doesn't end the wait.
        for odd in ["abc", "ZZZZZZZZZZZZZZZZZZZZ", "0123456789abcdef012%2e"] {
            let refused = http
                .get(format!("http://127.0.0.1:{}/callback?code={odd}&state={}", listener.port, listener.state))
                .send()
                .await
                .unwrap();
            assert_eq!(refused.status().as_u16(), 400, "{odd}");
        }
        // A connection that says nothing doesn't hold the callback up.
        let _silent = tokio::net::TcpStream::connect(("127.0.0.1", listener.port)).await.unwrap();
        let right = tokio::time::timeout(
            Duration::from_secs(2),
            http.get(format!(
                "http://127.0.0.1:{}/callback?code=0123456789abcdef0123&state={}",
                listener.port, listener.state
            ))
            .send(),
        )
        .await
        .expect("the callback was held up by a silent connection")
        .unwrap();
        assert_eq!(right.status().as_u16(), 200);
        let code = listener.code.await.unwrap();
        assert_eq!(code, "0123456789abcdef0123");
        // An app that isn't the one asked for is not used.
        let other = convert(&fake.endpoints, &code, "some-other-app").await.unwrap_err();
        assert!(other.contains("not “some-other-app”"), "{other}");
        let app = convert(&fake.endpoints, &code, "discobox-me").await.unwrap();
        assert_eq!(
            app,
            App {
                client_id: "Iv23abc".into(),
                slug: "discobox-me".into(),
                name: "discobox-me".into(),
                html_url: "https://github.com/apps/discobox-me".into()
            }
        );
        let rendered = format!("{app:?}");
        assert!(!rendered.contains('P') || !rendered.contains("pem"), "no key is held");
    }

    #[tokio::test]
    async fn the_device_flow_names_a_disabled_app_and_returns_tokens() {
        let off = fake(vec![("/login/device/code", 200, r#"{"error":"device_flow_disabled"}"#.into())]).await;
        let e = device_code(&off.endpoints, "Iv23abc").await.unwrap_err().to_string();
        assert!(e.contains("Enable Device Flow"), "{e}");

        let on = fake(vec![
            ("/login/device/code", 200, r#"{"device_code":"dc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":5}"#.into()),
            ("/login/oauth/access_token", 200, r#"{"access_token":"ghu_x","expires_in":28800,"refresh_token":"ghr_y","refresh_token_expires_in":15897600,"token_type":"bearer"}"#.into()),
            ("/user/installations", 200, r#"{"total_count":2,"installations":[{"id":1,"account":{"login":"acme"}},{"id":2,"account":{"login":"you"}}]}"#.into()),
            ("/user", 200, r#"{"login":"you","type":"User"}"#.into()),
        ])
        .await;
        let code = device_code(&on.endpoints, "Iv23abc").await.unwrap();
        assert_eq!((code.user_code.as_str(), code.interval), ("WDJB-MJHT", 5));
        let Poll::Signed(tokens) = poll(&on.endpoints, "Iv23abc", &code.device_code).await.unwrap() else {
            panic!("signed");
        };
        assert_eq!(tokens.access.as_str(), "ghu_x");
        assert_eq!(tokens.refresh.as_ref().map(|r| r.as_str()), Some("ghr_y"));
        assert_eq!((tokens.expires_in, tokens.refresh_expires_in), (Some(28800), Some(15897600)));
        assert_eq!(user(&on.endpoints, "ghu_x").await.unwrap(), Login { login: "you".into(), kind: "User".into() });
        assert_eq!(installations(&on.endpoints, "ghu_x").await.unwrap(), vec!["acme", "you"]);
        let sent = on.seen.lock().unwrap().join("\n");
        assert!(
            sent.contains("client_id=Iv23abc")
                && sent.contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Adevice_code"),
            "{sent}"
        );
        assert!(sent.to_lowercase().contains("authorization: bearer ghu_x"));
    }

    /// An App made for an org is created under the org's settings, not the person's.
    #[test]
    fn an_org_app_is_made_under_the_orgs_settings() {
        let e = Endpoints::default();
        let m = manifest("n", "http://127.0.0.1:1/cb", false, false);
        assert!(manifest_page(&e, &m, "s", "").contains("action=\"https://github.com/settings/apps/new?state=s\""));
        let page = manifest_page(&e, &m, "s", "acme");
        assert!(page.contains("action=\"https://github.com/organizations/acme/settings/apps/new?state=s\""), "{page}");
        assert_eq!(app_settings_url(&e, "acme", "x"), "https://github.com/organizations/acme/settings/apps/x");
        assert_eq!(app_settings_url(&e, "", "x"), "https://github.com/settings/apps/x");
        assert_eq!(owner_problem(""), None);
        assert_eq!(owner_problem("acme-1"), None);
        assert!(owner_problem("acme/evil").is_some() && owner_problem("a b").is_some());
        assert_eq!(m["public"], false, "private by default: only the owner can install it");
        assert_eq!(manifest("n", "http://127.0.0.1:1/cb", true, false)["public"], true, "the checkbox makes it public");
    }

    /// Cancelling or replacing a setup attempt (its receiver dropped) closes its loopback listener.
    #[tokio::test]
    async fn the_listener_closes_when_its_attempt_is_dropped() {
        let fake = fake(vec![]).await;
        let listener = listen(fake.endpoints.clone(), "n".into(), String::new(), false, false).await.unwrap();
        let port = listener.port;
        assert!(tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_ok(), "open while waiting");
        drop(listener);
        let mut closed = false;
        for _ in 0..50 {
            if tokio::net::TcpStream::connect(("127.0.0.1", port)).await.is_err() {
                closed = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(closed, "the listener outlived its attempt");
    }

    /// GitHub doesn’t document the device-code answer for an unknown client ID, so a 404 or the
    /// error names that mean "no such app" are taken as deleted, and nothing else is.
    #[tokio::test]
    async fn an_app_deleted_on_github_is_told_from_a_temporary_failure() {
        for (status, body) in [
            (404, r#"{"message":"Not Found"}"#),
            (404, "{}"),
            (200, r#"{"error":"incorrect_client_credentials"}"#),
            (200, r#"{"error":"Not Found"}"#),
            (401, r#"{"error":"incorrect_client_credentials","error_description":"x"}"#),
        ] {
            let gone = fake(vec![
                ("/login/device/code", status, body.into()),
                ("/login/oauth/access_token", status, body.into()),
            ])
            .await;
            assert_eq!(device_code(&gone.endpoints, "Iv23gone").await.unwrap_err(), Failure::Gone, "{status} {body}");
            assert_eq!(probe(&gone.endpoints, "Iv23gone").await, Err(Failure::Gone));
            assert_eq!(poll(&gone.endpoints, "Iv23gone", "dc").await, Err(Failure::Gone), "{status} {body}");
        }
        for (status, body) in [
            (200, r#"{"error":"device_flow_disabled"}"#),
            (500, "{}"),
            (403, r#"{"error":"access_denied"}"#),
            (200, r#"{"error":"slow_down"}"#),
        ] {
            let temporary = fake(vec![("/login/device/code", status, body.into())]).await;
            let e = device_code(&temporary.endpoints, "Iv23abc").await.unwrap_err();
            assert!(matches!(e, Failure::Other(_)), "{status} {body}: {e:?}");
        }
        // Nothing listening is a network error, not a deleted app.
        let nowhere = Endpoints { web: "http://127.0.0.1:1".into(), api: "http://127.0.0.1:1".into() };
        assert!(matches!(probe(&nowhere, "Iv23abc").await, Err(Failure::Other(_))));
    }

    #[test]
    fn every_answer_the_poll_can_get_is_told_apart() {
        let p = |v: Value| classify_poll(200, &v);
        assert_eq!(p(json!({"error":"authorization_pending"})), Ok(Poll::Pending));
        assert_eq!(p(json!({"error":"slow_down","interval":10})), Ok(Poll::SlowDown(10)));
        assert_eq!(p(json!({"error":"expired_token"})), Ok(Poll::Expired));
        assert_eq!(p(json!({"error":"access_denied"})), Ok(Poll::Denied));
        assert!(p(json!({"error":"device_flow_disabled"})).is_err());
        assert!(p(json!({})).is_err());
        let Ok(Poll::Signed(t)) = p(json!({"access_token":"a"})) else { panic!() };
        assert!(t.refresh.is_none(), "an app without expiring tokens has no refresh token");
        assert!(!format!("{t:?}").contains('a') || format!("{t:?}") == "Tokens(..)");
    }
}
