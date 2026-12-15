//! The loopback page that receives GitHub's manifest redirect, and turns its code into the App.

use super::*;

/// A one-shot loopback listener for the manifest flow.
pub struct Listener {
    pub(in crate::features::github) port: u16,
    pub(in crate::features::github) state: String,
    /// The one-time key the page this app opens carries (`/start?key=…`).
    pub(in crate::features::github) start_key: String,
    /// The one-time code GitHub redirected back with.
    pub(in crate::features::github) code: tokio::sync::oneshot::Receiver<String>,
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
/// How many connections are served at once, and the pause after an accept that failed.
const MAX_CONNECTIONS: usize = 32;
const ACCEPT_RETRY: Duration = Duration::from_millis(50);

/// Whether the request's `Host` is exactly the loopback address and port this listener gave out.
pub(super) fn host_is_ours(head: &str, port: u16) -> bool {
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

/// A code GitHub redirects back with: GitHub sends 40 hex characters or more and documents no
/// format, so any short run of URL-safe characters is accepted (it goes into a path, never a shell
/// or a query). Anything else is not it.
pub(super) fn is_code(code: &str) -> bool {
    (1..=100).contains(&code.len()) && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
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
            let room = std::sync::Arc::new(tokio::sync::Semaphore::new(MAX_CONNECTIONS));
            loop {
                // A bounded number are served at once, so a local process opening many silent
                // connections can't use up the file descriptors; the rest wait in the backlog
                // while the silent ones time out (sec:t26).
                let permit = tokio::select! {
                    permit = room.clone().acquire_owned() => permit.expect("never closed"),
                    () = tokio::time::sleep_until(deadline) => return,
                };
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
                // A failed accept (no descriptor to spare, a connection reset in the queue) is
                // not the end of the listener: the callback may still come.
                let Ok((conn, _)) = accepted else {
                    tokio::time::sleep(ACCEPT_RETRY).await;
                    continue;
                };
                let (endpoints, manifest, want, owner) =
                    (endpoints.clone(), manifest.clone(), want.clone(), owner.clone());
                let (shared, done) = (shared.clone(), done.clone());
                tokio::spawn(async move {
                    let _permit = permit;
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

/// The page that carries the browser to `/start`. The key is in the page, which only this user can
/// read, and never in the command line that opens the browser, which any user can read in `ps`.
pub struct Launcher {
    /// The folder (0700) holding the page, removed when this is dropped.
    _dir: tempfile::TempDir,
    path: std::path::PathBuf,
}

impl Launcher {
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl Listener {
    /// The address the launcher page sends the browser to.
    pub(super) fn start_url(&self) -> String {
        format!("http://127.0.0.1:{}/start?key={}", self.port, self.start_key)
    }

    /// Writes the launcher page (0600, in a 0700 folder of its own) and returns it; open its path.
    pub fn launcher(&self) -> Result<Launcher, String> {
        use std::io::Write;
        let fail = |e: std::io::Error| format!("Couldn’t prepare the page for your browser: {e}");
        let dir = tempfile::Builder::new().prefix("discobox-app-").tempdir().map_err(fail)?;
        #[cfg(unix)]
        std::fs::set_permissions(dir.path(), std::os::unix::fs::PermissionsExt::from_mode(0o700)).map_err(fail)?;
        let path = dir.path().join("start.html");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let page = launcher_page(&self.start_url());
        options.open(&path).and_then(|mut f| f.write_all(page.as_bytes())).map_err(fail)?;
        Ok(Launcher { _dir: dir, path })
    }
}

/// A page that goes straight to `url` (the URL holds only hex and digits, so it is safe in markup).
fn launcher_page(url: &str) -> String {
    format!(
        "<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"0;url={url}\"><title>Discobox</title><p><a href=\"{url}\">Continue to GitHub</a>"
    )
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
