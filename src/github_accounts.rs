//! GitHub accounts: the logins Discobox may act as, kept on the computer as `oauth` secrets the
//! server refreshes by itself.
//!
//! Setup makes the person's own GitHub App (`github_app.rs`, manifest flow), checks Device Flow is
//! on, and notes where it is installed. A login is then connected by the device flow: the app
//! holds the tokens only long enough to hand them to the server (`create-secret`, type `oauth`),
//! which refreshes them from then on, with this app closed. In the offline demo every GitHub step
//! is a stand-in the page can advance.

use crate::client::{Operation, Request};
use crate::github_app::{self as gh, Endpoints, Failure, Poll};
use crate::jobs::Jobs;
use crate::prefs::GithubApp;
use crate::settings_catalog::Project;
use serde_json::{Value, json};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    User,
    Bot,
    Token,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// An `oauth` secret the server refreshes by itself.
    Refreshes,
    /// A pasted token: it never refreshes.
    Static,
    /// A login GitHub no longer accepts.
    Ended,
}

#[derive(Clone, Debug)]
pub struct Account {
    /// The server's secret id (a number in the demo).
    pub id: String,
    /// The secret's name: `github-<login>`, `github-bot-<login>` or the pasted token's.
    pub name: String,
    pub login: String,
    pub kind: Kind,
    pub orgs: Vec<String>,
    pub status: Status,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Flow {
    #[default]
    Idle,
    /// The code is on screen and the person has not approved it on GitHub yet.
    Code { bot: bool, client_id: String, code: String, uri: String, opened: bool, again: Option<String> },
    /// More than one App could sign this login in: which?
    Choose { bot: bool, again: Option<String> },
    /// Approved: the account that was made.
    Connected { login: String },
}

/// Where the person is in setting up their own GitHub App.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Setup {
    #[default]
    Start,
    /// Made from the manifest; Device Flow still has to be turned on in its settings.
    DeviceFlow,
    /// Device Flow works; the app has to be installed where the person works.
    Install,
    Ready,
}

impl Setup {
    fn stage(self) -> &'static str {
        match self {
            Setup::Start => "",
            Setup::DeviceFlow => "device",
            Setup::Install => "install",
            Setup::Ready => "ready",
        }
    }
}

/// The ways a login can be written in a list of links, from the most to the least exact.
struct LoginKeys {
    /// `host|id:<secret id>`; the name's own key when the id isn't known.
    id: Option<String>,
    /// `host|<name>`.
    name: String,
    /// The bare name, as the first versions wrote it (matches on any computer).
    bare: String,
}

impl LoginKeys {
    fn new(host: &str, name: &str, id: Option<&str>) -> LoginKeys {
        LoginKeys {
            id: id.filter(|i| !i.is_empty()).map(|i| format!("{host}|id:{i}")),
            name: format!("{host}|{name}"),
            bare: name.to_owned(),
        }
    }

    /// What to write for a login.
    fn exact(&self) -> &str {
        self.id.as_deref().unwrap_or(&self.name)
    }

    /// How exactly the list names this login: 3 by id, 2 by computer and name, 1 by name only.
    fn rank(&self, list: &[String]) -> Option<u8> {
        list.iter()
            .filter_map(|l| {
                if self.id.as_deref() == Some(l.as_str()) {
                    Some(3)
                } else if *l == self.name {
                    Some(2)
                } else if *l == self.bare {
                    Some(1)
                } else {
                    None
                }
            })
            .max()
    }

    /// A link that records this very login again (by id or by computer and name): replaced
    /// by a new one. A bare name is another computer's too, and is not touched.
    fn is_this(&self, link: &str) -> bool {
        self.id.as_deref() == Some(link) || link == self.name
    }
}

#[derive(Default)]
pub struct Accounts {
    /// How far the App in the setup card has got.
    pub setup: Setup,
    /// The setup card is open (for the App in `app`, or a new one).
    pub card: bool,
    pub accounts: Vec<Account>,
    pub flow: Flow,
    /// What went wrong, in words, until the next step.
    pub error: Option<String>,
    /// What the app is waiting on (the browser, GitHub), in words.
    pub busy: Option<String>,
    /// The accounts have been read from the computer this visit.
    pub(crate) read: bool,
    /// Logins the offline demo has "ended" (the server would record a refusal).
    demo_rejected: Vec<String>,
    next: u32,
    /// Every App on this desktop, as saved in preferences; changes are handed back when
    /// `apps_changed` is set.
    pub apps: Vec<GithubApp>,
    /// The App in the setup card (also in `apps` once GitHub has made it).
    pub app: Option<GithubApp>,
    /// Who will own the App being made, from the Owner field.
    making_owner: String,
    making_public: bool,
    making_admin: bool,
    /// Set when `apps` changed and preferences should be written.
    pub apps_changed: bool,
    /// The saved Apps have been taken from preferences.
    loaded: bool,
    /// Logins made through an App that was removed here (saved with the Apps).
    pub removed_logins: Vec<String>,
    /// The offline demo's two Apps have been put in the list.
    demo_seeded: bool,
    /// The computer these accounts were last shown for is the offline demo (kept while another
    /// tab, which has no computer, is showing): nothing done to a demo's Apps is saved to disk.
    pub on_demo: bool,
    /// Apps already asked about this visit, so a broken login asks once.
    probed: Vec<String>,
    /// Apps one background probe was told were gone. One answer is not enough to say so (a proxy,
    /// a captive portal or an outage answers 404 too): it is only shown, never saved.
    pub suspected: Vec<String>,
    /// Apps a "Check again" is asking about.
    pub checking: Vec<String>,
    probes: Vec<crate::jobs::Task>,
    /// The computer the accounts, flow and form below belong to.
    pub scope: Option<crate::settings_catalog::Scope>,
    /// The number of the current setup or sign-in attempt.
    attempt: u64,
    /// Add a token: the form is open.
    pub token_form: bool,
    /// The running browser or sign-in wait; dropping it stops it.
    task: Option<crate::jobs::Task>,
}

/// What saving a login did beyond saving it.
#[derive(Clone, Debug, Default)]
pub struct Aftermath {
    /// The login's secret was renewed in place: this id stays, and boxes bound to it keep working.
    pub rotated: Option<String>,
    /// It could only be saved as a new secret, replacing the old: boxes bound to the old one
    /// need binding again.
    pub rebind: bool,
    /// ... because the login now reaches organisations the old secret's routes don't.
    pub new_routes: bool,
    /// The login was made on the offline demo's computer: nothing about it is remembered.
    pub demo: bool,
    /// The App this login came through and its secret's name: linked once the save is known to
    /// have worked.
    pub link: Option<(String, String)>,
    /// The id of the secret the login was saved as, once the server said.
    pub secret_id: Option<String>,
}

pub enum Update {
    /// Every setup or sign-in attempt has a number; an update from one that was cancelled or
    /// replaced is dropped (the queue can still hold it after its task is aborted).
    AppMade(u64, Result<gh::App, String>),
    /// Device Flow was checked for the App with this client ID.
    DeviceChecked(u64, String, Result<(), Failure>),
    Code {
        attempt: u64,
        code: String,
        uri: String,
    },
    /// A sign-in through the App with this client ID ended.
    Signed(u64, String, Result<Box<Signed>, Failure>),
    /// GitHub was asked whether this App (client ID) still exists.
    Probed(String, Result<(), Failure>),
    /// The answer to a check the person asked for ("Check again"): this one is believed.
    Rechecked(String, Result<(), Failure>),
    Saved {
        scope: crate::settings_catalog::Scope,
        login: String,
        result: Result<(), String>,
        after: Aftermath,
    },
    /// The computer's secrets and refusals; each read can fail on its own. `removal_error` is why
    /// the removal that came before this read was refused, if it was.
    Read {
        scope: crate::settings_catalog::Scope,
        secrets: Result<Vec<Value>, String>,
        rejections: Result<Vec<Value>, String>,
        removal_error: Option<String>,
    },
}

pub struct Signed {
    /// The computer that was chosen when the sign-in began; the login is kept there or nowhere.
    project: Project,
    client_id: String,
    tokens: gh::Tokens,
    login: gh::Login,
    installs: Vec<String>,
    bot: bool,
    again: Option<String>,
}

const CODES: [&str; 4] = ["WDJB-MJHT", "K2QF-9PLM", "TR4X-ZZ8B", "H7NC-3VQD"];
const BROWSER_WAIT: Duration = Duration::from_secs(600);

impl Accounts {
    /// The offline demo's stand-in for a login ending: the first that refreshes itself.
    pub fn break_one(&mut self) {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.kind != Kind::Token && a.status == Status::Refreshes) {
            a.status = Status::Ended;
            self.demo_rejected.push(a.id.clone());
        }
    }
}

/// Accounts from the server's secrets. A GitHub sign-in is an `oauth` secret named
/// `github-<login>` (`github-bot-<login>` for a bot); a pasted token is any other secret whose
/// routes reach github.com.
fn accounts_of(secrets: &[Value], rejections: &[Value]) -> Vec<Account> {
    let rejected = |id: &str| rejections.iter().any(|r| r["secretId"].as_str() == Some(id));
    secrets
        .iter()
        .filter_map(|s| {
            let id = s["id"].as_str()?.to_owned();
            let name = s["name"].as_str().unwrap_or("").to_owned();
            let oauth = s["type"] == "oauth";
            // Named `github-…` counts only while nothing says it goes elsewhere.
            let routed_elsewhere = s["routes"].as_array().is_some_and(|r| !r.is_empty()) && !reaches_github(s);
            if !(reaches_github(s) || (name.starts_with("github-") && !routed_elsewhere)) {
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

fn secret_routes(owners: &[String]) -> Vec<Value> {
    let mut routes = vec![json!({"hosts":["api.github.com"],"methods":["GET"],"paths":["/user"]})];
    for o in owners {
        routes.push(json!({"hosts":["github.com"],"paths":[format!("/{o}/**")]}));
        routes.push(json!({"hosts":["api.github.com"],"paths":[format!("/repos/{o}/**"), format!("/orgs/{o}/**")]}));
    }
    routes.push(json!({"hosts":["api.github.com"],"paths":["/graphql"],"graphql":{"operations":["query"]}}));
    routes
}

fn secret_value(tokens: &gh::Tokens, client_id: &str, endpoints: &Endpoints) -> zeroize::Zeroizing<String> {
    // `accessTokenExpiresAt` is unix milliseconds (SecretValue in the server's API).
    let expires = tokens.expires_in.map(|s| chrono::Utc::now().timestamp_millis() + (s as i64) * 1000);
    zeroize::Zeroizing::new(
        json!({
            "token": tokens.access.as_str(),
            "refreshToken": tokens.refresh.as_ref().map(|r| r.as_str()).unwrap_or(""),
            "tokenUrl": format!("{}/login/oauth/access_token", endpoints.web),
            "clientId": client_id,
            "tokenRequestEncoding": "form",
            "accessTokenExpiresAt": expires,
        })
        .to_string(),
    )
}

/// The device flow, start to finish: a code (announced as soon as there is one), the wait for the
/// person to approve it, then who the login is and where the app is installed.
async fn sign_in(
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

/// Whether a server secret is sent to GitHub: one of its routes names a GitHub host exactly.
pub fn reaches_github(secret: &Value) -> bool {
    secret["routes"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|r| r["hosts"].as_array().into_iter().flatten().filter_map(Value::as_str).any(is_github_host))
}

/// A secret the GitHub section owns: sent to GitHub, or named `github-…` when no host is known.
/// A name alone never claims a secret whose host is known and is not GitHub's: that one is a
/// credential like any other and stays in the Credentials list.
pub fn is_github_secret(name: &str, host: &str) -> bool {
    if host.trim().is_empty() { name.starts_with("github-") } else { is_github_host(host) }
}

/// What the accounts need from the window that shows them.
pub struct Env {
    /// The computer whose secrets these are (None when none is connected).
    pub project: Option<Project>,
    /// The offline demo: every GitHub step is a stand-in.
    pub demo: bool,
    /// The name to give the app on GitHub, from its field.
    pub app_name: String,
    /// Who should own it, from its field: an org's login, or empty or your own login for you.
    pub app_owner: String,
    /// "Let other accounts install it" is ticked.
    pub app_public: bool,
    /// "Let it create repositories and forks" is ticked: the app also asks for administration.
    pub app_admin: bool,
}

impl Env {
    fn scope(&self) -> Option<&crate::settings_catalog::Scope> {
        self.project.as_ref().map(|p| &p.scope)
    }
}

/// `owner` or `owner/repo`, as a pasted token is held to.
pub fn valid_scope(scope: &str) -> bool {
    let ok = |part: &str| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    let mut parts = scope.split('/');
    let (owner, repo, rest) = (parts.next(), parts.next(), parts.next());
    rest.is_none() && owner.is_some_and(ok) && repo.is_none_or(ok)
}

fn token_routes(scope: &str) -> Vec<Value> {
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
fn read_job(project: &Project, removal_error: Option<String>) -> Update {
    let read = |op| -> Result<Value, String> {
        let body = project.client.perform(&Request::new(op).project(&project.scope.project)).map_err(|e| e.message)?;
        serde_json::from_slice::<Value>(&body).map_err(|_| "the answer wasn’t readable".to_owned())
    };
    Update::Read {
        scope: project.scope.clone(),
        secrets: read(Operation::Secrets).map(|v| v["secrets"].as_array().cloned().unwrap_or_default()),
        rejections: read(Operation::SecretRejections)
            .map(|v| v["secretRejections"].as_array().cloned().unwrap_or_default()),
        removal_error,
    }
}

/// The two Apps the offline demo starts with, so every state can be seen: yours, ready, and an
/// org's that was deleted on GitHub.
fn demo_apps() -> Vec<GithubApp> {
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

impl Accounts {
    /// Called when the page is shown: takes the saved Apps (once), and reads the accounts.
    pub fn show<M: Send + 'static>(
        &mut self,
        env: &Env,
        saved: &[GithubApp],
        jobs: &mut Jobs<M>,
        wrap: fn(Update) -> M,
    ) {
        self.sync_scope(env);
        if !self.loaded {
            self.apps = saved.iter().filter(|a| !a.client_id.is_empty()).cloned().collect();
            self.loaded = !self.apps.is_empty() || env.project.is_some();
            self.card = self.apps.is_empty();
        }
        if env.demo && !self.demo_seeded && self.apps.is_empty() {
            self.demo_seeded = true;
            self.apps = demo_apps();
            self.card = false;
        }
        self.read(env, jobs, wrap);
    }

    /// Notices that the computer changed (or reconnected): what was read from the other one is
    /// forgotten at once, a sign-in begun there is called off, and no row of the old list can be
    /// acted on. Returns whether it changed, so the caller can drop the form's drafts too.
    pub fn sync_scope(&mut self, env: &Env) -> bool {
        if env.project.is_some() {
            self.on_demo = env.demo;
        }
        if self.scope.as_ref() == env.scope() {
            return false;
        }
        self.scope = env.scope().cloned();
        self.accounts.clear();
        self.read = false;
        self.flow = Flow::Idle;
        self.token_form = false;
        self.task = None;
        self.busy = None;
        self.error = None;
        self.probed.clear();
        self.suspected.clear();
        self.attempt += 1;
        true
    }

    pub fn read<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M) {
        let Some(project) = env.project.clone() else { return };
        jobs.spawn(move || wrap(read_job(&project, None)));
    }

    /// The Apps a login can be made through: set up, and still on GitHub.
    pub fn usable(&self) -> Vec<&GithubApp> {
        self.apps.iter().filter(|a| a.stage == "ready" && !a.missing && !a.client_id.is_empty()).collect()
    }

    /// The App a login was made through. A login made before Apps were recorded belongs to the
    /// only App there is.
    pub fn app_of(&self, login: &Account) -> Option<&GithubApp> {
        let keys = self.login_keys(login);
        let best = self.apps.iter().filter_map(|a| keys.rank(&a.logins).map(|r| (r, a))).max_by_key(|(r, _)| *r);
        best.map(|(_, a)| a).or_else(|| {
            let orphan = keys.rank(&self.removed_logins).is_some();
            if self.apps.len() == 1 && !orphan { self.apps.first() } else { None }
        })
    }

    /// How a login is recorded: by the computer it was saved on and its secret's *id*, since a
    /// name can be reused by a different login (and two computers can each have a `github-you`
    /// that came through different Apps). Links written by name, or by name alone (as older
    /// versions saved them), still match, but never over an exact one.
    fn login_keys(&self, login: &Account) -> LoginKeys {
        let host = self.scope.as_ref().map_or("", |s| s.host.as_str());
        LoginKeys::new(host, &login.name, Some(&login.id))
    }

    /// The login came through an App that was removed here.
    pub fn through_removed_app(&self, login: &Account) -> bool {
        self.login_keys(login).rank(&self.removed_logins).is_some() && self.app_of(login).is_none()
    }

    /// Takes the saved list of orphaned logins, once, before the Apps are loaded.
    pub fn load_removed(&mut self, removed: &[String]) {
        if !self.loaded {
            self.removed_logins = removed.to_vec();
        }
    }

    fn app_mut(&mut self, client_id: &str) -> Option<&mut GithubApp> {
        self.apps.iter_mut().find(|a| a.client_id == client_id)
    }

    /// Writes the card's App into the list (or updates it there) at `stage`.
    fn save_app(&mut self, made: Option<&gh::App>, stage: Setup) {
        let current = self.app.clone().unwrap_or_default();
        let mut saved = GithubApp {
            client_id: made.map_or(current.client_id.clone(), |a| a.client_id.clone()),
            slug: made.map_or(current.slug.clone(), |a| a.slug.clone()),
            name: made
                .map_or(current.name.clone(), |a| if a.name.is_empty() { a.slug.clone() } else { a.name.clone() }),
            stage: stage.stage().into(),
            owner: if made.is_some() { self.making_owner.clone() } else { current.owner.clone() },
            public: if made.is_some() { self.making_public } else { current.public },
            missing: false,
            logins: current.logins.clone(),
        };
        match self.app_mut(&saved.client_id) {
            Some(existing) => {
                saved.logins = existing.logins.clone();
                *existing = saved.clone();
            }
            None => self.apps.push(saved.clone()),
        }
        self.app = Some(saved);
        self.apps_changed = true;
    }

    /// Opens the card on a new App, at step 1.
    pub fn begin_add(&mut self) {
        self.attempt += 1;
        self.app = None;
        self.setup = Setup::Start;
        self.card = true;
        self.error = None;
        self.busy = None;
        self.task = None;
    }

    /// Closes the card; the App in it stays in the list, as far as it got.
    pub fn close_card(&mut self) {
        self.attempt += 1;
        self.card = false;
        self.app = None;
        self.setup = Setup::Start;
        self.error = None;
        self.busy = None;
        self.task = None;
    }

    /// Opens the card on an App that isn't finished, at the step it reached.
    pub fn continue_setup(&mut self, client_id: &str) {
        let Some(app) = self.apps.iter().find(|a| a.client_id == client_id && !a.missing).cloned() else { return };
        self.setup = match app.stage.as_str() {
            "ready" => return,
            "install" => Setup::Install,
            _ => Setup::DeviceFlow,
        };
        self.app = Some(app);
        self.card = true;
        self.error = None;
        self.busy = None;
        self.task = None;
        self.attempt += 1;
    }

    /// Forgets an App on this desktop. GitHub is never touched.
    fn forget(&mut self, client_id: &str) {
        // Its logins stay on the computer; they must not pass to another App by default.
        let orphans: Vec<String> = self
            .accounts
            .iter()
            .filter(|a| a.kind != Kind::Token && self.app_of(a).is_some_and(|o| o.client_id == client_id))
            .map(|a| self.login_keys(a).exact().to_owned())
            .chain(self.apps.iter().filter(|a| a.client_id == client_id).flat_map(|a| a.logins.clone()))
            .collect();
        for name in orphans {
            if !self.removed_logins.contains(&name) {
                self.removed_logins.push(name);
            }
        }
        self.apps.retain(|a| a.client_id != client_id);
        self.apps_changed = true;
        if self.app.as_ref().is_some_and(|a| a.client_id == client_id) {
            self.app = None;
        }
    }

    /// "Remove from Discobox": the App leaves the list; logins already made stay on the computer.
    pub fn remove_app(&mut self, client_id: &str) {
        let in_card = self.app.as_ref().is_some_and(|a| a.client_id == client_id);
        self.forget(client_id);
        if in_card {
            self.close_card();
        }
        if self.apps.is_empty() {
            self.begin_add();
        }
    }

    /// "Start over" in the card, at any step: forgets the App being set up and returns to step 1.
    pub fn start_over(&mut self) {
        if let Some(app) = self.app.clone() {
            self.forget(&app.client_id);
        }
        self.begin_add();
    }

    /// "Set up again" for an App GitHub no longer has: forgets it and opens step 1.
    pub fn set_up_again(&mut self, client_id: &str) {
        self.forget(client_id);
        self.begin_add();
    }

    /// GitHub doesn’t know this App: it was deleted there.
    pub fn mark_missing(&mut self, client_id: &str) {
        if let Some(app) = self.app_mut(client_id) {
            app.missing = true;
            self.apps_changed = true;
        }
        if self.app.as_ref().is_some_and(|a| a.client_id == client_id) {
            self.close_card();
        }
    }

    /// Notes that the login saved on `host` came through this App. Only called once the save has
    /// succeeded, so a failed one never leaves a link behind. It is kept by the secret's id when
    /// the save said which it is. Another computer's, or an older, name-only link is left alone.
    fn record_login(&mut self, host: &str, client_id: &str, secret_name: &str, secret_id: Option<&str>) {
        let keys = LoginKeys::new(host, secret_name, secret_id);
        for app in &mut self.apps {
            app.logins.retain(|l| !keys.is_this(l));
        }
        self.removed_logins.retain(|l| !keys.is_this(l));
        if let Some(app) = self.app_mut(client_id) {
            app.logins.push(keys.exact().to_owned());
        }
        self.apps_changed = true;
    }

    /// An owner as saved: empty for the person's own account (or their own login).
    fn owner_of(&self, text: &str) -> String {
        let text = text.trim();
        let own = self.accounts.iter().any(|a| a.kind == Kind::User && a.login.eq_ignore_ascii_case(text));
        if own { String::new() } else { text.to_owned() }
    }

    /// The setup card's button: each press does the step it is on.
    pub fn app_step<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M) {
        self.error = None;
        // The name and owner are asked for before the app is made, in the demo as for real.
        if self.setup == Setup::Start {
            let problem = gh::name_problem(&env.app_name).or_else(|| gh::owner_problem(&env.app_owner));
            if let Some(problem) = problem {
                self.error = Some(problem.into());
                return;
            }
            let name = env.app_name.trim();
            if self.apps.iter().any(|a| a.name.eq_ignore_ascii_case(name)) {
                self.error = Some("You already have an app with that name here. Give this one another name.".into());
                return;
            }
            self.making_owner = self.owner_of(&env.app_owner);
            self.making_public = env.app_public;
            self.making_admin = env.app_admin;
        }
        if env.demo {
            let name = env.app_name.trim().to_owned();
            if self.app.is_none() {
                let slug = name.to_lowercase().replace(' ', "-");
                self.app = Some(GithubApp {
                    client_id: format!("Iv23demo-{slug}"),
                    slug,
                    name,
                    owner: self.making_owner.clone(),
                    public: self.making_public,
                    ..GithubApp::default()
                });
            }
            self.setup = match self.setup {
                Setup::Start => Setup::DeviceFlow,
                Setup::DeviceFlow => Setup::Install,
                Setup::Install | Setup::Ready => Setup::Ready,
            };
            self.save_app(None, self.setup);
            if self.setup == Setup::Ready {
                self.close_card();
            }
            return;
        }
        if self.task.is_some() {
            return;
        }
        let endpoints = Endpoints::from_env();
        self.attempt += 1;
        let attempt = self.attempt;
        match self.setup {
            Setup::Start => {
                self.busy = Some("Waiting for you to finish creating the app in your browser…".into());
                let name = env.app_name.trim().to_owned();
                let owner = self.making_owner.clone();
                let public = self.making_public;
                let admin = self.making_admin;
                self.task = jobs.spawn_cancellable(async move {
                    let result = async {
                        let listener = gh::listen(endpoints.clone(), name.clone(), owner, public, admin).await?;
                        gh::open_url(&listener.start_url())?;
                        let code = tokio::time::timeout(BROWSER_WAIT, listener.code)
                            .await
                            .map_err(|_| "GitHub didn’t come back within ten minutes. Try again.".to_owned())?
                            .map_err(|_| "The sign-in page closed before GitHub came back.".to_owned())?;
                        gh::convert(&endpoints, &code, &name).await
                    }
                    .await;
                    wrap(Update::AppMade(attempt, result))
                });
            }
            Setup::DeviceFlow => {
                let Some(client_id) = self.app.as_ref().map(|a| a.client_id.clone()) else { return };
                self.busy = Some("Asking GitHub for a sign-in code…".into());
                self.task = jobs.spawn_cancellable(async move {
                    let result = gh::probe(&endpoints, &client_id).await;
                    wrap(Update::DeviceChecked(attempt, client_id, result))
                });
            }
            Setup::Install => {
                self.save_app(None, Setup::Ready);
                self.close_card();
            }
            Setup::Ready => {}
        }
    }

    pub fn open_settings(&self, env: &Env) {
        if let Some(app) = self.app.as_ref().filter(|_| !env.demo) {
            let _ = gh::open_url(&gh::app_settings_url(&Endpoints::from_env(), &app.owner, &app.slug));
        }
    }

    pub fn open_install(&self, env: &Env) {
        if let Some(app) = self.app.as_ref().filter(|_| !env.demo) {
            let _ = gh::open_url(&format!("{}/apps/{}/installations/new", Endpoints::from_env().web, app.slug));
        }
    }

    /// Starts a sign-in. With more than one App it asks which to use, unless `with` names one or
    /// the login being reconnected already says.
    pub fn connect<M: Send + 'static>(
        &mut self,
        env: &Env,
        jobs: &mut Jobs<M>,
        wrap: fn(Update) -> M,
        bot: bool,
        again: Option<String>,
        with: Option<String>,
    ) {
        self.error = None;
        let old = again.as_ref().and_then(|id| self.accounts.iter().find(|a| &a.id == id)).cloned();
        let bot = old.as_ref().map_or(bot, |a| a.kind == Kind::Bot);
        let usable: Vec<String> = self.usable().iter().map(|a| a.client_id.clone()).collect();
        let through_old = old.as_ref().and_then(|a| self.app_of(a)).map(|a| a.client_id.clone());
        let chosen = with
            .or(through_old)
            .filter(|id| usable.contains(id))
            .or_else(|| if usable.len() == 1 { usable.first().cloned() } else { None });
        let Some(client_id) = chosen else {
            if usable.is_empty() {
                self.error = Some(if self.apps.is_empty() {
                    "Set up your GitHub app first.".into()
                } else {
                    "None of your GitHub apps can sign in. Finish setting one up, or set up again.".into()
                });
            } else {
                self.flow = Flow::Choose { bot, again };
            }
            return;
        };
        let Some(project) = env.project.clone() else {
            self.error = Some("Connect to a computer first: the login is kept there.".into());
            return;
        };
        if env.demo {
            let code = CODES[self.next as usize % CODES.len()].to_owned();
            self.flow = Flow::Code {
                bot,
                client_id,
                code,
                uri: "https://github.com/login/device".into(),
                opened: false,
                again,
            };
            return;
        }
        let expect = old.as_ref().map(|a| a.login.clone());
        self.attempt += 1;
        let attempt = self.attempt;
        self.flow = Flow::Code {
            bot,
            client_id: client_id.clone(),
            code: String::new(),
            uri: String::new(),
            opened: false,
            again: again.clone(),
        };
        self.busy = Some("Asking GitHub for a sign-in code…".into());
        let endpoints = Endpoints::from_env();
        let publish = jobs.publisher();
        self.task = jobs.spawn_cancellable(async move {
            let announce = move |code: String, uri: String| publish(wrap(Update::Code { attempt, code, uri }));
            let result =
                sign_in(project, &endpoints, &client_id, announce, bot, again, expect.as_deref()).await.map(Box::new);
            wrap(Update::Signed(attempt, client_id, result))
        });
    }

    pub fn open_device(&mut self, env: &Env) {
        if let Flow::Code { opened, uri, .. } = &mut self.flow {
            if !env.demo && !uri.is_empty() {
                let _ = gh::open_url(uri);
            }
            *opened = true;
        }
    }

    /// The offline demo's stand-in for approving the code on github.com: the login is made and
    /// saved on the demo computer the way a real one is.
    pub fn approve<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M) {
        let Flow::Code { bot, client_id, again, .. } = self.flow.clone() else { return };
        if !env.demo {
            return;
        }
        let Some(project) = env.project.clone() else { return };
        self.next += 1;
        // A reconnect signs in as the same account it replaces.
        let same = again.as_ref().and_then(|id| self.accounts.iter().find(|a| &a.id == id)).map(|a| a.login.clone());
        let login = gh::Login {
            login: same.unwrap_or_else(|| if bot { format!("acme-bot-{}", self.next) } else { "you".into() }),
            kind: "User".into(),
        };
        let tokens = gh::Tokens {
            access: zeroize::Zeroizing::new("ghu_demo".into()),
            refresh: Some(zeroize::Zeroizing::new("ghr_demo".into())),
            expires_in: Some(28800),
            refresh_expires_in: Some(15_897_600),
        };
        let installs = if bot { vec!["acme".to_owned()] } else { vec!["acme".to_owned(), "discobox-ai".to_owned()] };
        self.save_login(env, jobs, wrap, Signed { project, client_id, tokens, login, installs, bot, again });
    }

    pub fn cancel(&mut self) {
        self.attempt += 1;
        self.flow = Flow::Idle;
        self.task = None;
        self.busy = None;
        self.token_form = false;
    }

    /// Saves a pasted token, held to `owner` or `owner/repo`, as a `token` secret.
    pub fn add_token<M: Send + 'static>(
        &mut self,
        env: &Env,
        jobs: &mut Jobs<M>,
        wrap: fn(Update) -> M,
        token: zeroize::Zeroizing<String>,
        scope: &str,
    ) {
        let scope = scope.trim().trim_matches('/').to_owned();
        self.error = None;
        if token.trim().is_empty() {
            self.error = Some("Paste the token first.".into());
            return;
        }
        if !valid_scope(&scope) {
            self.error =
                Some("Say where it may be used: an owner such as acme, or one repository such as acme/web.".into());
            return;
        }
        let name = format!("github-{}", scope.replace('/', "-"));
        let Some(project) = env.project.clone() else {
            self.error = Some("Connect to a computer first: the token is kept there.".into());
            return;
        };
        self.busy = Some(format!("Saving {name} on this computer…"));
        let metadata = json!({"name": name, "type": "token", "routes": token_routes(&scope)});
        jobs.spawn(move || {
            let mut request = Request::new(Operation::CreateSecret).project(&project.scope.project);
            request.payload = Some(metadata);
            request.sensitive_value = Some(zeroize::Zeroizing::new(token.trim().to_owned()));
            let result = project
                .client
                .perform(&request)
                .map(drop)
                .map_err(|e| format!("Couldn’t save the token: {}", e.message));
            wrap(Update::Saved { scope: project.scope.clone(), login: name, result, after: Aftermath::default() })
        });
    }

    pub fn remove<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, id: &str) {
        let Some(project) = env.project.clone() else { return };
        // A row from another computer is never acted on.
        if self.scope.as_ref() != Some(&project.scope) || !self.accounts.iter().any(|a| a.id == id) {
            return;
        }
        let id = id.to_owned();
        jobs.spawn(move || {
            let mut request = Request::new(Operation::DeleteSecret).project(&project.scope.project);
            request.secret_id = Some(id);
            let refused = project.client.perform(&request).err().map(|e| e.message);
            wrap(read_job(&project, refused))
        });
    }

    pub fn apply<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, update: Update) {
        match update {
            Update::AppMade(attempt, _)
            | Update::DeviceChecked(attempt, ..)
            | Update::Signed(attempt, ..)
            | Update::Code { attempt, .. }
                if attempt != self.attempt =>
            {
                // Cancelled or replaced since it was started.
            }
            Update::AppMade(_, result) => {
                self.task = None;
                self.busy = None;
                match result {
                    Ok(app) => {
                        self.save_app(Some(&app), Setup::DeviceFlow);
                        self.setup = Setup::DeviceFlow;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Update::DeviceChecked(_, client_id, result) => {
                self.task = None;
                self.busy = None;
                match result {
                    Ok(()) => {
                        if self.app.as_ref().is_some_and(|a| a.client_id == client_id) {
                            self.save_app(None, Setup::Install);
                            self.setup = Setup::Install;
                        }
                    }
                    Err(Failure::Gone) => {
                        self.mark_missing(&client_id);
                        self.error = Some(Failure::Gone.to_string());
                    }
                    Err(e) => self.error = Some(e.to_string()),
                }
            }
            Update::Code { code, uri, .. } => {
                self.busy = Some("Waiting for you to approve on GitHub…".into());
                if let Flow::Code { code: c, uri: u, .. } = &mut self.flow {
                    *c = code;
                    *u = uri;
                }
            }
            Update::Signed(_, client_id, result) => {
                self.task = None;
                self.busy = None;
                match result {
                    Err(failure) => {
                        self.flow = Flow::Idle;
                        if failure == Failure::Gone {
                            self.mark_missing(&client_id);
                        }
                        self.error = Some(failure.to_string());
                    }
                    Ok(signed) => self.save_login(env, jobs, wrap, *signed),
                }
            }
            Update::Probed(client_id, result) => match result {
                Err(Failure::Gone) => {
                    if !self.suspected.contains(&client_id) {
                        self.suspected.push(client_id);
                    }
                }
                Ok(()) => self.suspected.retain(|id| *id != client_id),
                Err(_) => {}
            },
            Update::Rechecked(client_id, result) => {
                self.checking.retain(|id| *id != client_id);
                match result {
                    Err(Failure::Gone) => {
                        self.suspected.retain(|id| *id != client_id);
                        self.mark_missing(&client_id);
                    }
                    Ok(()) => {
                        self.suspected.retain(|id| *id != client_id);
                        if let Some(app) = self.app_mut(&client_id).filter(|a| a.missing) {
                            app.missing = false;
                            self.apps_changed = true;
                        }
                        self.error = None;
                    }
                    Err(e) => {
                        self.error = Some(format!("Couldn’t reach GitHub to check: {e}. The app was left as it was."));
                    }
                }
            }
            Update::Saved { scope, login, result, after } => {
                // Kept for the computer it was saved on, whichever one is showing now.
                if let (Ok(()), Some((client_id, name)), false) = (&result, &after.link, after.demo) {
                    self.record_login(&scope.host, client_id, name, after.secret_id.as_deref());
                }
                if env.scope() != Some(&scope) {
                    return;
                }
                self.busy = None;
                match result {
                    Ok(()) => {
                        if let Some(id) = &after.rotated {
                            // The login works again: it is no longer one the server refused.
                            self.demo_rejected.retain(|r| r != id);
                        }
                        self.flow = Flow::Connected { login };
                        self.token_form = false;
                        if after.rebind {
                            self.error = Some(
                                if after.new_routes {
                                    "The login was saved as a new one, because it now reaches other organisations and a saved login’s routes can’t be changed. Boxes that used the old login need to be bound to it again."
                                } else {
                                    "The login was saved as a new one, because the old one couldn’t be renewed in place. Boxes that used the old login need to be bound to it again."
                                }
                                .into(),
                            );
                        }
                        self.read(env, jobs, wrap);
                    }
                    Err(e) => {
                        self.flow = Flow::Idle;
                        self.error = Some(e);
                    }
                }
            }
            Update::Read { scope, secrets, rejections, removal_error } => {
                if env.scope() != Some(&scope) {
                    return;
                }
                self.scope = Some(scope);
                match secrets {
                    Ok(secrets) => {
                        self.read = true;
                        let mut rejections = match rejections {
                            Ok(r) => r,
                            Err(e) => {
                                self.error = Some(format!(
                                    "Couldn’t check which logins have ended, so one may be shown as refreshing: {e}"
                                ));
                                Vec::new()
                            }
                        };
                        rejections.extend(self.demo_rejected.iter().map(|id| json!({"secretId": id})));
                        self.accounts = accounts_of(&secrets, &rejections);
                        if !env.demo {
                            self.probe_apps_of_ended_logins(jobs, wrap);
                        }
                    }
                    // The list from the last good read stays, with the reason it may be old.
                    Err(e) => self.error = Some(format!("Couldn’t read this computer’s GitHub logins: {e}")),
                }
                if let Some(e) = removal_error {
                    self.error = Some(format!("Couldn’t remove it: {e}"));
                }
            }
        }
    }

    /// The server refreshes logins and only says that one was refused, not why. So when a login
    /// has ended, ask GitHub once whether the App it came through still exists.
    pub fn check_again<M: Send + 'static>(&mut self, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, client_id: &str) {
        if self.checking.iter().any(|id| id == client_id) || self.app_mut(client_id).is_none() {
            return;
        }
        // The demo never reaches GitHub, as the automatic check doesn't either.
        if self.on_demo {
            self.error = Some("This is the demo computer, so nothing was asked of GitHub.".into());
            return;
        }
        self.checking.push(client_id.to_owned());
        self.error = None;
        let endpoints = Endpoints::from_env();
        let id = client_id.to_owned();
        self.probes.extend(jobs.spawn_cancellable(async move {
            let result = gh::probe(&endpoints, &id).await;
            wrap(Update::Rechecked(id, result))
        }));
    }

    fn probe_apps_of_ended_logins<M: Send + 'static>(&mut self, jobs: &mut Jobs<M>, wrap: fn(Update) -> M) {
        let ids = ended_apps_to_probe(self);
        for client_id in ids {
            self.probed.push(client_id.clone());
            let endpoints = Endpoints::from_env();
            self.probes.extend(jobs.spawn_cancellable(async move {
                let result = gh::probe(&endpoints, &client_id).await;
                wrap(Update::Probed(client_id, result))
            }));
        }
    }

    /// Hands a new login to the computer as an `oauth` secret; a reconnect then removes the one it
    /// replaces. The tokens leave this app here and are not kept.
    fn save_login<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, signed: Signed) {
        let Signed { project, client_id, tokens, login, mut installs, bot, again } = signed;
        // The login is kept on the computer it was begun for, never on whichever is showing now.
        if env.scope() != Some(&project.scope) {
            self.flow = Flow::Idle;
            self.error = Some("You switched computers before approving, so nothing was connected.".into());
            return;
        }
        let endpoints = Endpoints::from_env();
        if !installs.iter().any(|o| o.eq_ignore_ascii_case(&login.login)) {
            installs.insert(0, login.login.clone());
        }
        let name = if bot { format!("github-bot-{}", login.login) } else { format!("github-{}", login.login) };
        let metadata = json!({"name": name, "type": "oauth", "routes": secret_routes(&installs)});
        let value = secret_value(&tokens, &client_id, &endpoints);
        self.busy = Some(format!("Saving {} on this computer…", login.login));
        let who = login.login.clone();
        // Whether the organisations the login reaches differ from those of the secret it renews.
        // (The login's own account is always among them, so it is left out of the comparison.)
        let own = login.login.to_ascii_lowercase();
        let owners = |list: &[String]| {
            let mut v: Vec<String> = list.iter().map(|o| o.to_ascii_lowercase()).filter(|o| *o != own).collect();
            v.sort();
            v.dedup();
            v
        };
        let installs_changed = again.as_ref().is_some_and(|old| {
            self.accounts.iter().find(|a| a.id == *old).is_some_and(|a| owners(&a.orgs) != owners(&installs))
        });
        jobs.spawn(move || {
            let create = |project: &Project| {
                let mut request = Request::new(Operation::CreateSecret).project(&project.scope.project);
                request.payload = Some(metadata.clone());
                request.sensitive_value = Some(value.clone());
                project
                    .client
                    .perform(&request)
                    .map(|body| {
                        serde_json::from_slice::<Value>(&body).ok().and_then(|v| v["id"].as_str().map(str::to_owned))
                    })
                    .map_err(|e| format!("Couldn’t save the login: {}", e.message))
            };
            let mut after =
                Aftermath { link: Some((client_id, name)), demo: project.client.is_demo(), ..Aftermath::default() };
            // The old secret goes once the new one is saved. Boxes bound to it need binding again.
            let replace = |after: &mut Aftermath, old: String| {
                after.rebind = true;
                let mut result = create(&project).map(|id| after.secret_id = id);
                if result.is_ok() {
                    let mut request = Request::new(Operation::DeleteSecret).project(&project.scope.project);
                    request.secret_id = Some(old);
                    if let Err(e) = project.client.perform(&request) {
                        result = Err(format!("The new login is saved, but the old one couldn’t be removed: {}", e.message));
                    }
                }
                result
            };
            let result = match again {
                // A secret's routes can't be changed while renewing it, so a login that now reaches
                // other organisations is saved as a new secret.
                Some(old) if installs_changed => {
                    after.new_routes = true;
                    replace(&mut after, old)
                }
                // Otherwise a reconnect renews the secret it replaces where it is, so every box
                // bound to it keeps its GitHub.
                Some(old) => {
                    let mut rotate = Request::new(Operation::RotateToken).project(&project.scope.project);
                    rotate.secret_id = Some(old.clone());
                    rotate.payload = Some(json!({"type": "oauth"}));
                    rotate.sensitive_value = Some(value.clone());
                    match project.client.perform(&rotate) {
                        Ok(_) => {
                            after.secret_id = Some(old.clone());
                            after.rotated = Some(old);
                            Ok(())
                        }
                        // Only a definite refusal falls back: after an unconfirmed one (a server
                        // error, or no answer) the secret may already hold the new login, and a
                        // second copy would only confuse.
                        Err(e) if is_refusal(e.http_status) => replace(&mut after, old),
                        Err(e) => Err(format!(
                            "Couldn’t confirm the login was renewed: {} Try again; the earlier login is unchanged until it is.",
                            e.message
                        )),
                    }
                }
                None => create(&project).map(|id| after.secret_id = id),
            };
            wrap(Update::Saved { scope: project.scope.clone(), login: who, result, after })
        });
    }
}

/// The statuses by which a server says it will not rotate a secret in place (or doesn't offer it):
/// the answers after which replacing it is the way to renew. A 5xx, or no answer at all, says
/// nothing about whether it happened.
fn is_refusal(status: Option<u16>) -> bool {
    matches!(status, Some(400 | 404 | 405 | 409 | 422))
}

/// The Apps whose logins have ended and that haven't been asked about yet this visit.
fn ended_apps_to_probe(a: &Accounts) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for account in a.accounts.iter().filter(|x| x.kind != Kind::Token && x.status == Status::Ended) {
        let Some(app) = a.app_of(account).filter(|app| !app.missing && app.stage == "ready") else { continue };
        if !a.probed.contains(&app.client_id) && !ids.contains(&app.client_id) {
            ids.push(app.client_id.clone());
        }
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings_catalog::Scope;
    use std::sync::Arc;

    fn project(host: &str, generation: u64) -> Project {
        Project {
            scope: Scope { host: host.into(), generation, project: "p".into() },
            client: Arc::new(crate::client::DemoClient::new(false)),
        }
    }

    fn test_project() -> Project {
        project("demo", 1)
    }

    fn env(project: Project) -> Env {
        Env {
            project: Some(project),
            demo: true,
            app_name: "my-app".into(),
            app_owner: String::new(),
            app_public: false,
            app_admin: false,
        }
    }

    fn app(id: &str, owner: &str, stage: &str, missing: bool) -> GithubApp {
        GithubApp {
            client_id: id.into(),
            slug: id.into(),
            name: id.into(),
            stage: stage.into(),
            owner: owner.into(),
            missing,
            public: false,
            logins: Vec::new(),
        }
    }

    fn account(id: &str, name: &str, status: Status) -> Account {
        let kind = if name.starts_with("github-bot-") { Kind::Bot } else { Kind::User };
        Account { id: id.into(), name: name.into(), login: id.into(), kind, orgs: vec![], status }
    }

    #[test]
    fn the_computers_secrets_become_accounts() {
        let secrets = vec![
            json!({"id":"s1","name":"github-you","type":"oauth",
                "routes":[{"hosts":["github.com"],"paths":["/acme/**"]},{"hosts":["api.github.com"],"paths":["/repos/acme/**","/orgs/acme/**"]},
                          {"hosts":["api.github.com"],"paths":["/graphql"]},{"hosts":["api.github.com"],"paths":["/user"]}],
                "oauth":{"refreshable":true}}),
            json!({"id":"s2","name":"github-bot-acme-bot","type":"oauth","routes":[{"hosts":["github.com"],"paths":["/acme/**"]}]}),
            json!({"id":"s3","name":"web-deploy","type":"token","routes":[{"hosts":["github.com"],"paths":["/acme/web.git/**"]}]}),
            json!({"id":"s4","name":"openai","type":"token","routes":[{"hosts":["api.openai.com"]}]}),
            json!({"id":"s5","name":"github-old","type":"oauth","oauth":{"refreshable":false},"routes":[]}),
        ];
        let accounts = accounts_of(&secrets, &[json!({"secretId":"s2"})]);
        let by = |id: &str| accounts.iter().find(|a| a.id == id).unwrap();
        assert_eq!(accounts.len(), 4, "the OpenAI key is not a GitHub account");
        assert_eq!((by("s1").kind, by("s1").login.as_str(), &by("s1").status), (Kind::User, "you", &Status::Refreshes));
        assert_eq!(by("s1").orgs, vec!["acme"]);
        assert_eq!((by("s2").kind, by("s2").login.as_str()), (Kind::Bot, "acme-bot"));
        assert_eq!(by("s2").status, Status::Ended, "the server recorded a refusal");
        assert_eq!((by("s3").kind, &by("s3").status), (Kind::Token, &Status::Static));
        assert_eq!(by("s5").status, Status::Ended, "the server says it cannot refresh");
    }

    #[test]
    fn a_login_is_saved_as_an_oauth_secret_with_the_apps_public_client_id_only() {
        let tokens = gh::Tokens {
            access: "ghu_a".to_owned().into(),
            refresh: Some("ghr_r".to_owned().into()),
            expires_in: Some(28800),
            refresh_expires_in: Some(15897600),
        };
        let value: Value = serde_json::from_str(&secret_value(&tokens, "Iv23abc", &Endpoints::default())).unwrap();
        assert_eq!(value["token"], "ghu_a");
        assert_eq!(value["refreshToken"], "ghr_r");
        assert_eq!(value["clientId"], "Iv23abc");
        assert_eq!(value["tokenUrl"], "https://github.com/login/oauth/access_token");
        assert_eq!(value["tokenRequestEncoding"], "form");
        assert!(value.get("clientSecret").is_none(), "no client secret is ever sent");
        assert!(
            value["accessTokenExpiresAt"].as_i64().is_some_and(|ms| ms > 1_700_000_000_000),
            "unix milliseconds, as the API says"
        );
        let routes = secret_routes(&["acme".into()]);
        assert!(routes.iter().any(|r| r["hosts"][0] == "github.com" && r["paths"][0] == "/acme/**"));
        assert!(
            routes.iter().all(|r| r["hosts"]
                .as_array()
                .unwrap()
                .iter()
                .all(|h| h.as_str().unwrap().ends_with("github.com")))
        );
    }

    #[tokio::test]
    async fn a_login_signs_in_by_the_device_flow() {
        let fake = crate::github_app::tests::fake(vec![
            ("/login/device/code", 200, r#"{"device_code":"dc","user_code":"WDJB-MJHT","verification_uri":"https://github.com/login/device","expires_in":900,"interval":1}"#.into()),
            ("/login/oauth/access_token", 200, r#"{"access_token":"ghu_x","expires_in":28800,"refresh_token":"ghr_y","refresh_token_expires_in":15897600}"#.into()),
            ("/user/installations", 200, r#"{"installations":[{"account":{"login":"acme"}}]}"#.into()),
            ("/user", 200, r#"{"login":"you","type":"User"}"#.into()),
        ])
        .await;
        let shown = std::sync::Mutex::new(Vec::new());
        let signed = sign_in(
            test_project(),
            &fake.endpoints,
            "Iv23abc",
            |c, u| shown.lock().unwrap().push((c, u)),
            false,
            None,
            None,
        )
        .await
        .unwrap();
        assert_eq!(
            shown.lock().unwrap().as_slice(),
            [("WDJB-MJHT".to_owned(), "https://github.com/login/device".to_owned())]
        );
        assert_eq!((signed.login.login.as_str(), signed.installs.clone()), ("you", vec!["acme".to_owned()]));

        // An app that doesn't expire its tokens gives nothing the server could refresh.
        let none = crate::github_app::tests::fake(vec![
            (
                "/login/device/code",
                200,
                r#"{"device_code":"dc","user_code":"X","verification_uri":"u","expires_in":900,"interval":1}"#.into(),
            ),
            ("/login/oauth/access_token", 200, r#"{"access_token":"gho_x"}"#.into()),
        ])
        .await;
        let e = sign_in(test_project(), &none.endpoints, "Iv23abc", |_, _| {}, false, None, None)
            .await
            .err()
            .unwrap()
            .to_string();
        assert!(e.contains("no refresh token"), "{e}");

        let no = crate::github_app::tests::fake(vec![
            (
                "/login/device/code",
                200,
                r#"{"device_code":"dc","user_code":"X","verification_uri":"u","expires_in":900,"interval":1}"#.into(),
            ),
            ("/login/oauth/access_token", 200, r#"{"error":"access_denied"}"#.into()),
        ])
        .await;
        assert!(
            sign_in(test_project(), &no.endpoints, "Iv23abc", |_, _| {}, false, None, None)
                .await
                .err()
                .unwrap()
                .to_string()
                .contains("said no")
        );
    }

    /// A reconnect replaces one login, so only the same GitHub account may do it.
    #[tokio::test]
    async fn a_reconnect_by_a_different_github_account_is_refused() {
        let fake = crate::github_app::tests::fake(vec![
            (
                "/login/device/code",
                200,
                r#"{"device_code":"dc","user_code":"X","verification_uri":"u","expires_in":900,"interval":1}"#.into(),
            ),
            (
                "/login/oauth/access_token",
                200,
                r#"{"access_token":"ghu_x","expires_in":28800,"refresh_token":"ghr_y"}"#.into(),
            ),
            ("/user/installations", 200, r#"{"installations":[]}"#.into()),
            ("/user", 200, r#"{"login":"you","type":"User"}"#.into()),
        ])
        .await;
        let wrong =
            sign_in(test_project(), &fake.endpoints, "Iv", |_, _| {}, true, Some("s2".into()), Some("acme-bot")).await;
        let e = wrong.err().expect("refused").to_string();
        assert!(
            e.contains("signed in to GitHub as you") && e.contains("acme-bot") && e.contains("Nothing was changed"),
            "{e}"
        );
        let same =
            sign_in(test_project(), &fake.endpoints, "Iv", |_, _| {}, false, Some("s1".into()), Some("YOU")).await;
        assert!(same.is_ok(), "the same account, in any case, is accepted");
    }

    /// Several Apps: each login is traced to its App, a deleted App marks its logins, and
    /// Connect asks which App only when there is a choice.
    #[test]
    fn several_apps_are_listed_chosen_between_and_forgotten_without_touching_github() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let env = env(test_project());
        let mut a = Accounts::default();
        a.show(&env, &[app("A", "", "ready", false), app("B", "acme", "ready", false)], &mut jobs, |u| u);
        assert_eq!(a.apps.len(), 2);
        assert!(!a.card, "the list shows, not the card");
        a.accounts =
            vec![account("s1", "github-you", Status::Refreshes), account("s2", "github-bot-x", Status::Refreshes)];
        a.apps[1].logins = vec!["github-bot-x".into()];
        assert_eq!(
            a.app_of(&account("s2", "github-bot-x", Status::Refreshes)).map(|x| x.client_id.as_str()),
            Some("B")
        );
        assert!(
            a.app_of(&account("s1", "github-you", Status::Refreshes)).is_none(),
            "with two Apps an unrecorded login isn't guessed"
        );

        a.connect(&env, &mut jobs, |u| u, false, None, None);
        assert!(matches!(a.flow, Flow::Choose { bot: false, again: None }), "{:?}", a.flow);
        a.connect(&env, &mut jobs, |u| u, false, None, Some("B".into()));
        assert!(matches!(&a.flow, Flow::Code { client_id, .. } if client_id == "B"), "{:?}", a.flow);
        // Reconnecting a login uses the App it came through, without asking.
        a.cancel();
        a.connect(&env, &mut jobs, |u| u, false, Some("s2".into()), None);
        assert!(matches!(&a.flow, Flow::Code { client_id, bot: true, .. } if client_id == "B"), "{:?}", a.flow);

        // B is deleted on GitHub: it is marked, its login needs a new App, and only A can sign in.
        a.cancel();
        a.mark_missing("B");
        assert!(a.apps[1].missing && a.apps_changed);
        assert_eq!(a.usable().len(), 1);
        a.connect(&env, &mut jobs, |u| u, false, Some("s2".into()), None);
        assert!(matches!(&a.flow, Flow::Code { client_id, .. } if client_id == "A"), "the only App left signs it in");

        // Remove forgets it here; with none left the card opens at step 1.
        a.cancel();
        a.remove_app("B");
        // The one App left does not inherit B's login: it came through an App that is gone.
        assert!(
            a.app_of(&account("s2", "github-bot-x", Status::Refreshes)).is_none()
                && a.through_removed_app(&account("s2", "github-bot-x", Status::Refreshes))
        );
        // Signing it in again through A is a new fact, and moves it.
        a.record_login(&env.scope().unwrap().host.clone(), "A", "github-bot-x", Some("s2"));
        assert_eq!(
            a.app_of(&account("s2", "github-bot-x", Status::Refreshes)).map(|x| x.client_id.as_str()),
            Some("A")
        );
        a.remove_app("A");
        assert!(a.apps.is_empty() && a.card && a.setup == Setup::Start);
    }

    /// A login made on the offline demo (even the fallback demo of a launch with no usable
    /// computer, when Settings is on a tab that has no computer) is never remembered, and the
    /// demo's Apps never reach the preferences the real app reads.
    #[test]
    fn nothing_done_on_the_demo_is_remembered_whichever_tab_is_showing() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let demo = env(project("demo", 1));
        let mut a = Accounts::default();
        a.show(&demo, &[], &mut jobs, |u| u);
        assert!(a.on_demo, "shown for the demo computer");
        a.apps_changed = false;
        // Settings moves to General: no computer, so the env says nothing is demo.
        let general = Env { project: None, demo: false, ..env(project("demo", 1)) };
        let saved = Update::Saved {
            scope: demo.scope().cloned().unwrap(),
            login: "you".into(),
            result: Ok(()),
            after: Aftermath {
                link: Some(("Iv23demo-you".into(), "github-you".into())),
                demo: true,
                ..Aftermath::default()
            },
        };
        a.apply(&general, &mut jobs, |u| u, saved);
        assert!(!a.apps_changed, "no link, so nothing to write to the preferences");
        assert!(a.on_demo, "and it is still known to be the demo while no computer is showing");
        // A real computer's tab clears it.
        let real = Env { demo: false, ..env(project("real", 1)) };
        a.sync_scope(&real);
        assert!(!a.on_demo);
    }

    /// A GitHub host is GitHub's own, not one that merely ends in the same letters.
    #[test]
    fn only_githubs_own_hosts_count_as_github() {
        for yes in
            ["github.com", "api.github.com", "*.github.com", "GitHub.com", "github.com:443", "uploads.github.com"]
        {
            assert!(is_github_host(yes), "{yes}");
        }
        for no in ["evilgithub.com", "notgithub.com", "github.com.evil.net", "github.community", "xgithub.com:443", ""]
        {
            assert!(!is_github_host(no), "{no}");
        }
        let secret = |name: &str, host: &str| json!({"id": "s", "name": name, "type": "token", "routes": [{"hosts": [host], "paths": ["/**"]}]});
        assert!(reaches_github(&secret("t", "api.github.com")));
        assert!(!reaches_github(&secret("t", "evilgithub.com")));
        // A secret that only ends up in the list for sounding like GitHub is not one.
        assert!(accounts_of(&[secret("my-token", "evilgithub.com")], &[]).is_empty());
        assert!(accounts_of(&[secret("github-x", "evil.example")], &[]).is_empty());
        assert_eq!(accounts_of(&[secret("my-token", "api.github.com")], &[]).len(), 1);
        assert!(!is_github_secret("my-token", "evilgithub.com") && is_github_secret("my-token", "github.com"));
        // A name alone claims a secret only while its host is unknown.
        assert!(is_github_secret("github-acme", "") && !is_github_secret("my-token", ""));
        assert!(
            !is_github_secret("github-deploy", "registry.example.com"),
            "a github- name on another host is still a credential of its own"
        );
    }

    /// A login is linked to its App only once it has been saved, and only on the computer it was
    /// saved on: another computer's `github-you` is not the same login.
    #[test]
    fn a_login_is_linked_to_its_app_only_after_it_is_saved_and_only_on_that_computer() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let env_a = env(project("one", 1));
        let mut a = Accounts::default();
        a.show(&env_a, &[app("A", "", "ready", false), app("B", "acme", "ready", false)], &mut jobs, |u| u);
        a.apps_changed = false;
        let link = Some(("A".to_owned(), "github-you".to_owned()));
        let scope = env_a.scope().cloned().unwrap();
        // A save that failed leaves no link.
        let failed = Update::Saved {
            scope: scope.clone(),
            login: "you".into(),
            result: Err("nope".into()),
            after: Aftermath { link: link.clone(), ..Aftermath::default() },
        };
        a.apply(&env_a, &mut jobs, |u| u, failed);
        assert!(a.apps.iter().all(|x| x.logins.is_empty()) && !a.apps_changed, "{:?}", a.apps);
        // One that worked links it, for this computer.
        let saved = Update::Saved {
            scope: scope.clone(),
            login: "you".into(),
            result: Ok(()),
            after: Aftermath { link, secret_id: Some("s1".into()), ..Aftermath::default() },
        };
        a.apply(&env_a, &mut jobs, |u| u, saved);
        assert_eq!(a.app_of(&account("s1", "github-you", Status::Refreshes)).map(|x| x.client_id.as_str()), Some("A"));
        assert!(a.apps_changed);
        // Another computer's secret of the same name is not that login.
        a.scope = Some(Scope { host: "two".into(), generation: 1, project: "p".into() });
        assert!(a.app_of(&account("s1", "github-you", Status::Refreshes)).is_none(), "{:?}", a.apps[0].logins);
    }

    /// A link is kept by the secret's id, so a different login that reuses the name is not it, and
    /// linking one computer's login never drops another computer's older, name-only link.
    #[test]
    fn a_login_link_is_by_secret_id_and_one_computers_link_never_drops_anothers() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let env_a = env(project("one", 1));
        let mut a = Accounts::default();
        a.show(&env_a, &[app("A", "", "ready", false), app("B", "acme", "ready", false)], &mut jobs, |u| u);
        // An older version wrote App A's link by name alone: it holds on any computer.
        a.apps[0].logins = vec!["github-you".into()];
        let you = |id: &str| account(id, "github-you", Status::Refreshes);
        a.accounts = vec![you("s1")];
        assert_eq!(a.app_of(&you("s1")).map(|x| x.client_id.as_str()), Some("A"));
        // Computer two links its own `github-you` to App B, by id.
        a.scope = Some(Scope { host: "two".into(), generation: 1, project: "p".into() });
        a.record_login("two", "B", "github-you", Some("s9"));
        assert!(a.apps[0].logins.contains(&"github-you".to_owned()), "the older link is kept: {:?}", a.apps[0].logins);
        assert_eq!(a.app_of(&you("s9")).map(|x| x.client_id.as_str()), Some("B"), "exact beats name-only");
        // Another login that reuses the name on that computer is not the linked one by id, and
        // falls back to the older name-only link rather than to B.
        assert_eq!(a.app_of(&you("s10")).map(|x| x.client_id.as_str()), Some("A"));
        // Computer one, back again, still has its link.
        a.scope = Some(Scope { host: "one".into(), generation: 1, project: "p".into() });
        assert_eq!(a.app_of(&you("s1")).map(|x| x.client_id.as_str()), Some("A"));
    }

    /// *Check again* asks GitHub whether an App still exists: never from the demo, which has no
    /// GitHub to ask (the automatic check already skips it).
    #[test]
    fn check_again_never_reaches_github_from_the_demo() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let demo = Env { demo: true, ..env(project("demo", 1)) };
        let mut a = Accounts::default();
        a.show(&demo, &[app("A", "", "ready", false)], &mut jobs, |u| u);
        jobs.drain();
        a.sync_scope(&demo);
        assert!(a.on_demo);
        a.check_again(&mut jobs, |u| u, "A");
        assert!(a.checking.is_empty(), "no check was started: {:?}", a.checking);
        assert!(jobs.drain().is_empty(), "and nothing was sent");
        assert!(a.error.as_deref().is_some_and(|e| e.contains("demo")), "{:?}", a.error);
    }

    /// The visibility chosen on the form is what the App is made with, and is kept on it.
    #[test]
    fn an_app_is_private_unless_the_form_says_others_may_install_it() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let mut a = Accounts::default();
        let mut e = env(test_project());
        a.show(&e, &[], &mut jobs, |u| u);
        a.app_step(&e, &mut jobs, |u| u);
        let by = |a: &Accounts, n: &str| a.apps.iter().find(|x| x.name == n).cloned().unwrap();
        assert!(!by(&a, "my-app").public, "private by default");
        e.app_name = "other".into();
        e.app_public = true;
        a.begin_add();
        a.app_step(&e, &mut jobs, |u| u);
        assert!(by(&a, "other").public && !by(&a, "my-app").public);
    }

    /// "Start over" works at every step, forgets only the one App, and says nothing to GitHub.
    #[test]
    fn start_over_at_any_step_forgets_only_the_app_in_the_card() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let env = env(test_project());
        let mut a = Accounts::default();
        a.show(&env, &[app("keep", "", "ready", false)], &mut jobs, |u| u);
        for steps in 1..=2 {
            a.begin_add();
            for _ in 0..steps {
                a.app_step(&env, &mut jobs, |u| u);
            }
            assert!(a.apps.len() == 2 && a.app.is_some(), "{steps}");
            a.start_over();
            assert_eq!((a.setup, a.card, a.apps.len(), a.app.is_none()), (Setup::Start, true, 1, true), "step {steps}");
            assert_eq!(a.apps[0].client_id, "keep");
        }
        // An unfinished App can be picked up where it stopped.
        a.begin_add();
        a.app_step(&env, &mut jobs, |u| u);
        a.close_card();
        let id = a.apps[1].client_id.clone();
        a.continue_setup(&id);
        assert_eq!((a.setup, a.card), (Setup::DeviceFlow, true));
        // A duplicate name is refused.
        a.close_card();
        a.begin_add();
        a.app_step(&env, &mut jobs, |u| u);
        assert!(a.error.as_deref().is_some_and(|e| e.contains("already have an app")), "{:?}", a.error);
    }

    /// A deleted App found while checking Device Flow is marked, not left as "Check it" for good.
    #[test]
    fn a_deleted_app_found_at_step_two_or_by_a_probe_is_marked_not_found() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let env = env(test_project());
        let mut a = Accounts::default();
        a.show(&env, &[app("X", "acme", "device", false)], &mut jobs, |u| u);
        a.continue_setup("X");
        let attempt = a.attempt;
        a.apply(&env, &mut jobs, |u| u, Update::DeviceChecked(attempt, "X".into(), Err(Failure::Gone)));
        assert!(a.apps[0].missing && !a.card, "the row shows Not found on GitHub");
        assert!(a.error.as_deref().is_some_and(|e| e.contains("deleted on GitHub")));
        // A temporary failure is not a deletion.
        let mut b = Accounts::default();
        b.show(&env, &[app("Y", "", "ready", false)], &mut jobs, |u| u);
        b.apply(&env, &mut jobs, |u| u, Update::Probed("Y".into(), Err(Failure::Other("offline".into()))));
        assert!(!b.apps[0].missing);
        // One background answer of 404 (a proxy, a portal, an outage) is shown but never saved.
        b.apply(&env, &mut jobs, |u| u, Update::Probed("Y".into(), Err(Failure::Gone)));
        assert!(!b.apps[0].missing && !b.apps_changed, "a background 404 is not saved");
        assert_eq!(b.suspected, vec!["Y".to_owned()]);
        // A check the person asked for that fails to reach GitHub changes nothing.
        b.apply(&env, &mut jobs, |u| u, Update::Rechecked("Y".into(), Err(Failure::Other("offline".into()))));
        assert!(!b.apps[0].missing);
        // Their own check is believed.
        b.apply(&env, &mut jobs, |u| u, Update::Rechecked("Y".into(), Err(Failure::Gone)));
        assert!(b.apps[0].missing && b.suspected.is_empty() && b.apps_changed);
        // And "Check again" clears it when GitHub does know the app.
        b.apply(&env, &mut jobs, |u| u, Update::Rechecked("Y".into(), Ok(())));
        assert!(!b.apps[0].missing);
        // Only an App with an ended login that is still believed to exist is asked about, once.
        let mut c = Accounts::default();
        c.show(&env, &[app("Z", "", "ready", false)], &mut jobs, |u| u);
        c.accounts = vec![account("s", "github-you", Status::Ended), account("t", "github-t", Status::Refreshes)];
        assert_eq!(ended_apps_to_probe(&c), vec!["Z".to_owned()]);
        c.probed.push("Z".into());
        assert!(ended_apps_to_probe(&c).is_empty());
    }

    /// A result from a cancelled or replaced attempt is dropped (review #9), and a sign-in is
    /// never kept on a computer other than the one it began on (#2).
    #[test]
    fn a_stale_attempt_is_dropped_and_a_login_stays_on_its_computer() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let env = env(test_project());
        let mut a = Accounts::default();
        a.show(&env, &[app("X", "", "device", false)], &mut jobs, |u| u);
        a.continue_setup("X");
        let old = a.attempt;
        a.cancel();
        a.continue_setup("X");
        a.apply(&env, &mut jobs, |u| u, Update::DeviceChecked(old, "X".into(), Ok(())));
        assert_eq!(a.setup, Setup::DeviceFlow, "the cancelled check changed nothing");
        // A reset drops a queued "app made" too.
        let queued = a.attempt;
        a.start_over();
        let made = gh::App { client_id: "N".into(), slug: "n".into(), name: "n".into(), html_url: String::new() };
        a.apply(&env, &mut jobs, |u| u, Update::AppMade(queued, Ok(made)));
        assert!(a.apps.is_empty() && a.setup == Setup::Start, "no app reappears after Start over");

        // The sign-in began on computer A; the picker is on B when it finishes.
        let mut b = Accounts::default();
        b.show(&env, &[app("X", "", "ready", false)], &mut jobs, |u| u);
        jobs.drain();
        let tokens = gh::Tokens {
            access: "a".to_owned().into(),
            refresh: Some("r".to_owned().into()),
            expires_in: None,
            refresh_expires_in: None,
        };
        let signed = Signed {
            project: project("A", 1),
            client_id: "X".into(),
            tokens,
            login: gh::Login { login: "you".into(), kind: "User".into() },
            installs: vec![],
            bot: false,
            again: Some("old".into()),
        };
        b.save_login(&env, &mut jobs, |u| u, signed);
        assert!(b.error.as_deref().is_some_and(|e| e.contains("switched computers")), "{:?}", b.error);
        assert!(jobs.drain().is_empty(), "nothing was sent to the other computer");
    }

    /// A client that records what it is asked, and can refuse to renew a login in place.
    struct Recording {
        inner: crate::client::DemoClient,
        ops: std::sync::Mutex<Vec<Operation>>,
        rotation_fails: Option<Option<u16>>,
    }

    impl crate::client::Client for Recording {
        fn perform(&self, request: &Request) -> crate::client::Result<Vec<u8>> {
            self.ops.lock().unwrap().push(request.operation);
            if let (Some(status), Operation::RotateToken) = (self.rotation_fails, request.operation) {
                return Err(crate::client::ClientError {
                    http_status: status,
                    ..crate::client::ClientError::new(format!("Token rotation failed ({status:?})."))
                });
            }
            self.inner.perform(request)
        }
    }

    fn reconnect(rotation_fails: Option<Option<u16>>) -> (Accounts, Vec<Operation>) {
        reconnect_to(rotation_fails, None, vec![])
    }

    /// A reconnect of the login `old`, which reached `old_orgs` (when known), now reaching `installs`.
    fn reconnect_to(
        rotation_fails: Option<Option<u16>>,
        old_orgs: Option<&[&str]>,
        installs: Vec<String>,
    ) -> (Accounts, Vec<Operation>) {
        let client = Arc::new(Recording {
            inner: crate::client::DemoClient::new(false),
            ops: Default::default(),
            rotation_fails,
        });
        let project = Project {
            scope: crate::settings_catalog::Scope { host: "demo".into(), generation: 1, project: "p".into() },
            client: client.clone(),
        };
        let env = env(project.clone());
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let mut a = Accounts::default();
        a.show(&env, &[app("X", "", "ready", false)], &mut jobs, |u| u);
        jobs.drain();
        if let Some(orgs) = old_orgs {
            let mut old = account("old", "github-you", Status::Refreshes);
            old.orgs = orgs.iter().map(|o| (*o).to_owned()).collect();
            a.accounts = vec![old];
        }
        client.ops.lock().unwrap().clear();
        let signed = Signed {
            project,
            client_id: "X".into(),
            tokens: gh::Tokens {
                access: "a".to_owned().into(),
                refresh: Some("r".to_owned().into()),
                expires_in: None,
                refresh_expires_in: None,
            },
            login: gh::Login { login: "you".into(), kind: "User".into() },
            installs,
            bot: false,
            again: Some("old".into()),
        };
        a.save_login(&env, &mut jobs, |u| u, signed);
        for update in jobs.drain() {
            a.apply(&env, &mut jobs, |u| u, update);
        }
        let ops = client.ops.lock().unwrap().clone();
        (a, ops)
    }

    /// Reconnecting renews the login's secret where it is: no second secret, no delete, so every
    /// box bound to it keeps GitHub. Only a refusal falls back, and then it says to bind again.
    #[test]
    fn a_reconnect_renews_the_secret_in_place_and_only_a_refusal_replaces_it() {
        let (a, ops) = reconnect(None);
        assert_eq!(ops.first(), Some(&Operation::RotateToken), "{ops:?}");
        assert!(
            !ops.iter().any(|o| matches!(o, Operation::CreateSecret | Operation::DeleteSecret)),
            "the secret is not replaced: {ops:?}"
        );
        assert!(a.error.is_none(), "{:?}", a.error);

        for refused in [400, 404, 405, 409, 422] {
            let (a, ops) = reconnect(Some(Some(refused)));
            assert!(
                ops.contains(&Operation::CreateSecret) && ops.contains(&Operation::DeleteSecret),
                "{refused}: {ops:?}"
            );
            assert!(
                a.error.as_deref().is_some_and(|e| e.contains("bound to it again")),
                "it says bound boxes need binding again: {:?}",
                a.error
            );
        }
        // A server error or no answer is not a refusal: nothing is replaced, and it says it
        // couldn't confirm.
        for unconfirmed in [Some(500), Some(502), Some(503), Some(429), None] {
            let (a, ops) = reconnect(Some(unconfirmed));
            assert!(
                !ops.iter().any(|o| matches!(o, Operation::CreateSecret | Operation::DeleteSecret)),
                "{unconfirmed:?}: a second copy was made: {ops:?}"
            );
            assert!(
                a.error.as_deref().is_some_and(|e| e.contains("Couldn’t confirm") && e.contains("Try again")),
                "{unconfirmed:?}: {:?}",
                a.error
            );
        }
    }

    /// A secret's routes can't change while it is renewed, so a reconnect that reaches other
    /// organisations than the old login did is saved as a new secret (and says boxes need binding
    /// again), while one that reaches the same organisations is renewed in place.
    #[test]
    fn a_reconnect_that_reaches_new_organisations_is_saved_as_a_new_secret() {
        let (a, ops) = reconnect_to(None, Some(&["you"]), vec!["you".into(), "acme".into()]);
        assert!(!ops.contains(&Operation::RotateToken), "{ops:?}");
        assert!(ops.contains(&Operation::CreateSecret) && ops.contains(&Operation::DeleteSecret), "{ops:?}");
        assert!(
            a.error.as_deref().is_some_and(|e| e.contains("other organisations") && e.contains("bound to it again"))
        );
        // The same organisations (in any case or order) renew in place.
        let (a, ops) = reconnect_to(None, Some(&["Acme", "you"]), vec!["you".into(), "acme".into()]);
        assert_eq!(ops.first(), Some(&Operation::RotateToken), "{ops:?}");
        assert!(!ops.contains(&Operation::DeleteSecret) && a.error.is_none(), "{ops:?} {:?}", a.error);
    }

    /// Changing computers forgets the old rows at once (#16), and a failed read or removal says so
    /// instead of passing for an empty or unchanged list (#20).
    #[test]
    fn rows_of_another_computer_go_and_failed_reads_are_said() {
        let mut jobs = Jobs::<Update>::new();
        jobs.set_inline(true);
        let on_a = env(project("A", 1));
        let mut a = Accounts::default();
        a.show(&on_a, &[app("X", "", "ready", false)], &mut jobs, |u| u);
        a.accounts = vec![account("s1", "github-you", Status::Refreshes)];
        a.flow = Flow::Code {
            bot: false,
            client_id: "X".into(),
            code: "C".into(),
            uri: String::new(),
            opened: false,
            again: None,
        };
        a.token_form = true;
        jobs.drain();
        let on_b = env(project("B", 1));
        assert!(a.sync_scope(&on_b));
        assert!(a.accounts.is_empty() && a.flow == Flow::Idle && !a.token_form);
        assert!(!a.sync_scope(&on_b), "unchanged");
        // Remove for a row that isn't on this computer sends nothing.
        a.accounts = vec![account("s9", "github-x", Status::Refreshes)];
        a.remove(&on_a, &mut jobs, |u| u, "s9");
        assert!(jobs.drain().is_empty());

        // A read that fails keeps the last list and says why; a refused removal is said.
        let scope = on_b.scope().unwrap().clone();
        let read = |secrets, rejections, removal_error| Update::Read {
            scope: scope.clone(),
            secrets,
            rejections,
            removal_error,
        };
        a.apply(
            &on_b,
            &mut jobs,
            |u| u,
            read(Ok(vec![json!({"id":"s1","name":"github-you","type":"oauth","routes":[]})]), Ok(vec![]), None),
        );
        assert_eq!(a.accounts.len(), 1);
        a.apply(&on_b, &mut jobs, |u| u, read(Err("HTTP 500".into()), Ok(vec![]), None));
        assert_eq!(a.accounts.len(), 1, "the last good list stays");
        assert!(a.error.as_deref().is_some_and(|e| e.contains("Couldn’t read") && e.contains("HTTP 500")));
        a.apply(&on_b, &mut jobs, |u| u, read(Ok(vec![]), Err("HTTP 403".into()), None));
        assert!(a.error.as_deref().is_some_and(|e| e.contains("which logins have ended") && e.contains("403")));
        a.apply(
            &on_b,
            &mut jobs,
            |u| u,
            read(
                Ok(vec![json!({"id":"s1","name":"github-you","type":"oauth","routes":[]})]),
                Ok(vec![]),
                Some("not yours".into()),
            ),
        );
        assert!(a.error.as_deref().is_some_and(|e| e.contains("Couldn’t remove it: not yours")));
    }
}
