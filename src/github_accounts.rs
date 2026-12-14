//! GitHub accounts: the logins Discobox may act as, kept on the computer as `oauth` secrets the
//! server refreshes by itself.
//!
//! Setup makes the person's own GitHub App (`github_app.rs`, manifest flow), checks Device Flow is
//! on, and notes where it is installed. A login is then connected by the device flow: the app
//! holds the tokens only long enough to hand them to the server (`create-secret`, type `oauth`),
//! which refreshes them from then on, with this app closed. In the offline demo every GitHub step
//! is a stand-in the page can advance.

use crate::client::{Operation, Request};
use crate::github_app::{self as gh, Endpoints, Poll};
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
    Code { bot: bool, code: String, uri: String, opened: bool, again: Option<String> },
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

#[derive(Default)]
pub struct Accounts {
    pub setup: Setup,
    pub accounts: Vec<Account>,
    pub flow: Flow,
    /// What went wrong, in words, until the next step.
    pub error: Option<String>,
    /// What the app is waiting on (the browser, GitHub), in words.
    pub busy: Option<String>,
    /// The app's name on GitHub, for the page.
    pub app_name: String,
    /// The accounts have been read from the computer this visit.
    pub(crate) read: bool,
    /// Logins the offline demo has "ended" (the server would record a refusal).
    demo_rejected: Vec<String>,
    next: u32,
    /// The app as it is saved in preferences; changes are handed back as `changed_app`.
    pub app: Option<GithubApp>,
    /// Set when `app` changed and preferences should be written.
    pub app_changed: bool,
    /// Add a token: the form is open.
    pub token_form: bool,
    /// The running browser or sign-in wait; dropping it stops it.
    task: Option<crate::jobs::Task>,
}

pub enum Update {
    AppMade(Result<gh::App, String>),
    DeviceChecked(Result<(), String>),
    Code { code: String, uri: String },
    Signed(Result<Box<Signed>, String>),
    Saved { scope: crate::settings_catalog::Scope, login: String, result: Result<(), String> },
    Read { scope: crate::settings_catalog::Scope, secrets: Vec<Value>, rejections: Vec<Value> },
}

pub struct Signed {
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
    let reaches = |s: &Value| {
        s["routes"].as_array().into_iter().flatten().any(|r| {
            r["hosts"].as_array().into_iter().flatten().filter_map(Value::as_str).any(|h| h.ends_with("github.com"))
        })
    };
    secrets
        .iter()
        .filter_map(|s| {
            let id = s["id"].as_str()?.to_owned();
            let name = s["name"].as_str().unwrap_or("").to_owned();
            let oauth = s["type"] == "oauth";
            if !(reaches(s) || name.starts_with("github-")) {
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
            Some(Account { id, login, kind, orgs, status })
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
    endpoints: &Endpoints,
    client_id: &str,
    announce: impl Fn(String, String),
    bot: bool,
    again: Option<String>,
) -> Result<Signed, String> {
    let code = gh::device_code(endpoints, client_id).await?;
    announce(code.user_code.clone(), code.verification_uri.clone());
    let mut interval = code.interval.max(1);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(code.expires_in);
    let ran_out = || "The code ran out before it was approved. Connect again for a new one.".to_owned();
    let tokens = loop {
        tokio::time::sleep(Duration::from_secs(interval)).await;
        if tokio::time::Instant::now() > deadline {
            return Err(ran_out());
        }
        match gh::poll(endpoints, client_id, &code.device_code).await? {
            Poll::Pending => {}
            Poll::SlowDown(by) => interval += by.min(30),
            Poll::Signed(tokens) => break tokens,
            Poll::Denied => return Err("You said no on GitHub, so nothing was connected.".to_owned()),
            Poll::Expired => return Err(ran_out()),
        }
    };
    if tokens.refresh.is_none() {
        return Err("GitHub sent no refresh token, so Discobox couldn’t keep this login signed in. Turn on “Expire user authorization tokens” for the app on GitHub.".to_owned());
    }
    let login = gh::user(endpoints, &tokens.access).await?;
    let installs = gh::installations(endpoints, &tokens.access).await?;
    Ok(Signed { tokens, login, installs, bot, again })
}

/// A secret the GitHub section owns: named `github-…`, or sent to github.com.
pub fn is_github_secret(name: &str, host: &str) -> bool {
    name.starts_with("github-") || host.ends_with("github.com")
}

/// What the accounts need from the window that shows them.
pub struct Env {
    /// The computer whose secrets these are (None when none is connected).
    pub project: Option<Project>,
    /// The offline demo: every GitHub step is a stand-in.
    pub demo: bool,
    /// The name to give the app on GitHub, from its field.
    pub app_name: String,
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

/// Reads the computer's secrets and the server's record of ones it refused.
fn read_job(project: &Project) -> Update {
    let read = |op| {
        project
            .client
            .perform(&Request::new(op).project(&project.scope.project))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
    };
    Update::Read {
        scope: project.scope.clone(),
        secrets: read(Operation::Secrets)
            .map(|v| v["secrets"].as_array().cloned().unwrap_or_default())
            .unwrap_or_default(),
        rejections: read(Operation::SecretRejections)
            .map(|v| v["secretRejections"].as_array().cloned().unwrap_or_default())
            .unwrap_or_default(),
    }
}

impl Accounts {
    /// Called when the page is shown: takes the saved app, and reads the accounts.
    pub fn show<M: Send + 'static>(
        &mut self,
        env: &Env,
        saved: Option<&GithubApp>,
        jobs: &mut Jobs<M>,
        wrap: fn(Update) -> M,
    ) {
        if let Some(app) = saved.filter(|a| !a.client_id.is_empty())
            && self.task.is_none()
            && self.setup == Setup::Start
        {
            self.setup = match app.stage.as_str() {
                "ready" => Setup::Ready,
                "install" => Setup::Install,
                _ => Setup::DeviceFlow,
            };
            self.app = Some(app.clone());
            self.app_name = app.name.clone();
        }
        self.read(env, jobs, wrap);
    }

    pub fn read<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M) {
        let Some(project) = env.project.clone() else { return };
        jobs.spawn(move || wrap(read_job(&project)));
    }

    fn save_app(&mut self, app: Option<&gh::App>, stage: Setup) {
        let current = self.app.clone().unwrap_or_default();
        let saved = GithubApp {
            client_id: app.map_or(current.client_id.clone(), |a| a.client_id.clone()),
            slug: app.map_or(current.slug.clone(), |a| a.slug.clone()),
            name: app.map_or(current.name.clone(), |a| if a.name.is_empty() { a.slug.clone() } else { a.name.clone() }),
            stage: stage.stage().into(),
        };
        self.app_name = saved.name.clone();
        self.app = Some(saved);
        self.app_changed = true;
    }

    /// The setup card's button: each press does the step it is on.
    pub fn app_step<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M) {
        self.error = None;
        // The name is asked for before the app is made, in the demo as for real.
        if self.setup == Setup::Start
            && let Some(problem) = gh::name_problem(&env.app_name)
        {
            self.error = Some(problem.into());
            return;
        }
        if env.demo {
            let name = env.app_name.trim().to_owned();
            self.app.get_or_insert_with(|| GithubApp {
                client_id: "Iv23demo".into(),
                slug: name.to_lowercase().replace(' ', "-"),
                name,
                stage: String::new(),
            });
            self.app_name = self.app.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            self.setup = match self.setup {
                Setup::Start => Setup::DeviceFlow,
                Setup::DeviceFlow => Setup::Install,
                Setup::Install | Setup::Ready => Setup::Ready,
            };
            return;
        }
        if self.task.is_some() {
            return;
        }
        let endpoints = Endpoints::from_env();
        match self.setup {
            Setup::Start => {
                self.busy = Some("Waiting for you to finish creating the app in your browser…".into());
                let name = env.app_name.trim().to_owned();
                self.task = jobs.spawn_cancellable(async move {
                    let result = async {
                        let listener = gh::listen(endpoints.clone(), name).await?;
                        gh::open_url(&format!("http://127.0.0.1:{}/start", listener.port))?;
                        let code = tokio::time::timeout(BROWSER_WAIT, listener.code)
                            .await
                            .map_err(|_| "GitHub didn’t come back within ten minutes. Try again.".to_owned())?
                            .map_err(|_| "The sign-in page closed before GitHub came back.".to_owned())?;
                        gh::convert(&endpoints, &code).await
                    }
                    .await;
                    wrap(Update::AppMade(result))
                });
            }
            Setup::DeviceFlow => {
                let Some(client_id) = self.app.as_ref().map(|a| a.client_id.clone()) else { return };
                self.busy = Some("Asking GitHub for a sign-in code…".into());
                self.task = jobs.spawn_cancellable(async move {
                    let result = gh::device_code(&endpoints, &client_id).await.map(drop);
                    wrap(Update::DeviceChecked(result))
                });
            }
            Setup::Install => {
                self.save_app(None, Setup::Ready);
                self.setup = Setup::Ready;
            }
            Setup::Ready => {}
        }
    }

    pub fn app_reset(&mut self, env: &Env) {
        self.setup = Setup::Start;
        self.error = None;
        self.task = None;
        self.busy = None;
        if !env.demo {
            self.app = None;
            self.app_changed = true;
        }
    }

    pub fn open_settings(&self, env: &Env) {
        if let Some(app) = self.app.as_ref().filter(|_| !env.demo) {
            let _ = gh::open_url(&format!("{}/settings/apps/{}", Endpoints::from_env().web, app.slug));
        }
    }

    pub fn open_install(&self, env: &Env) {
        if let Some(app) = self.app.as_ref().filter(|_| !env.demo) {
            let _ = gh::open_url(&format!("{}/apps/{}/installations/new", Endpoints::from_env().web, app.slug));
        }
    }

    pub fn connect<M: Send + 'static>(
        &mut self,
        env: &Env,
        jobs: &mut Jobs<M>,
        wrap: fn(Update) -> M,
        bot: bool,
        again: Option<String>,
    ) {
        self.error = None;
        let bot = again
            .as_ref()
            .and_then(|id| self.accounts.iter().find(|a| &a.id == id))
            .map_or(bot, |a| a.kind == Kind::Bot);
        if env.demo {
            let code = CODES[self.next as usize % CODES.len()].to_owned();
            self.flow = Flow::Code { bot, code, uri: "https://github.com/login/device".into(), opened: false, again };
            return;
        }
        let Some(client_id) = self.app.as_ref().map(|a| a.client_id.clone()).filter(|c| !c.is_empty()) else {
            self.error = Some("Set up your GitHub app first.".into());
            return;
        };
        self.flow = Flow::Code { bot, code: String::new(), uri: String::new(), opened: false, again: again.clone() };
        self.busy = Some("Asking GitHub for a sign-in code…".into());
        let endpoints = Endpoints::from_env();
        let publish = jobs.publisher();
        self.task = jobs.spawn_cancellable(async move {
            let announce = move |code: String, uri: String| publish(wrap(Update::Code { code, uri }));
            let result = sign_in(&endpoints, &client_id, announce, bot, again).await.map(Box::new);
            wrap(Update::Signed(result))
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
        let Flow::Code { bot, again, .. } = self.flow.clone() else { return };
        if !env.demo {
            return;
        }
        self.next += 1;
        let login = gh::Login {
            login: if bot { format!("acme-bot-{}", self.next) } else { "you".into() },
            kind: "User".into(),
        };
        let tokens = gh::Tokens {
            access: zeroize::Zeroizing::new("ghu_demo".into()),
            refresh: Some(zeroize::Zeroizing::new("ghr_demo".into())),
            expires_in: Some(28800),
            refresh_expires_in: Some(15_897_600),
        };
        let installs = if bot { vec!["acme".to_owned()] } else { vec!["acme".to_owned(), "discobox-ai".to_owned()] };
        self.save_login(env, jobs, wrap, Signed { tokens, login, installs, bot, again });
    }

    pub fn cancel(&mut self) {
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
            wrap(Update::Saved { scope: project.scope.clone(), login: name, result })
        });
    }

    pub fn remove<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, id: &str) {
        let Some(project) = env.project.clone() else { return };
        let id = id.to_owned();
        jobs.spawn(move || {
            let mut request = Request::new(Operation::DeleteSecret).project(&project.scope.project);
            request.secret_id = Some(id);
            let _ = project.client.perform(&request);
            wrap(read_job(&project))
        });
    }

    pub fn apply<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, update: Update) {
        match update {
            Update::AppMade(result) => {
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
            Update::DeviceChecked(result) => {
                self.task = None;
                self.busy = None;
                match result {
                    Ok(()) => {
                        self.save_app(None, Setup::Install);
                        self.setup = Setup::Install;
                    }
                    Err(e) => self.error = Some(e),
                }
            }
            Update::Code { code, uri } => {
                self.busy = Some("Waiting for you to approve on GitHub…".into());
                if let Flow::Code { code: c, uri: u, .. } = &mut self.flow {
                    *c = code;
                    *u = uri;
                }
            }
            Update::Signed(result) => {
                self.task = None;
                self.busy = None;
                match result {
                    Err(e) => {
                        self.flow = Flow::Idle;
                        self.error = Some(e);
                    }
                    Ok(signed) => self.save_login(env, jobs, wrap, *signed),
                }
            }
            Update::Saved { scope, login, result } => {
                if env.scope() != Some(&scope) {
                    return;
                }
                self.busy = None;
                match result {
                    Ok(()) => {
                        self.flow = Flow::Connected { login };
                        self.token_form = false;
                        self.read(env, jobs, wrap);
                    }
                    Err(e) => {
                        self.flow = Flow::Idle;
                        self.error = Some(e);
                    }
                }
            }
            Update::Read { scope, secrets, rejections } => {
                if env.scope() != Some(&scope) {
                    return;
                }
                self.read = true;
                let mut rejections = rejections;
                rejections.extend(self.demo_rejected.iter().map(|id| json!({"secretId": id})));
                self.accounts = accounts_of(&secrets, &rejections);
            }
        }
    }

    /// Hands a new login to the computer as an `oauth` secret; a reconnect then removes the one it
    /// replaces. The tokens leave this app here and are not kept.
    fn save_login<M: Send + 'static>(&mut self, env: &Env, jobs: &mut Jobs<M>, wrap: fn(Update) -> M, signed: Signed) {
        let Some(project) = env.project.clone() else {
            self.flow = Flow::Idle;
            self.error = Some("Connect to a computer first: the login is kept there.".into());
            return;
        };
        let Some(client_id) = self.app.as_ref().map(|a| a.client_id.clone()) else { return };
        let endpoints = Endpoints::from_env();
        let Signed { tokens, login, mut installs, bot, again } = signed;
        if !installs.iter().any(|o| o.eq_ignore_ascii_case(&login.login)) {
            installs.insert(0, login.login.clone());
        }
        let name = if bot { format!("github-bot-{}", login.login) } else { format!("github-{}", login.login) };
        let metadata = json!({"name": name, "type": "oauth", "routes": secret_routes(&installs)});
        let value = secret_value(&tokens, &client_id, &endpoints);
        self.busy = Some(format!("Saving {} on this computer…", login.login));
        let who = login.login.clone();
        jobs.spawn(move || {
            let mut request = Request::new(Operation::CreateSecret).project(&project.scope.project);
            request.payload = Some(metadata);
            request.sensitive_value = Some(value);
            let mut result = project
                .client
                .perform(&request)
                .map(drop)
                .map_err(|e| format!("Couldn’t save the login: {}", e.message));
            if result.is_ok()
                && let Some(old) = again
            {
                let mut request = Request::new(Operation::DeleteSecret).project(&project.scope.project);
                request.secret_id = Some(old);
                if let Err(e) = project.client.perform(&request) {
                    result = Err(format!("The new login is saved, but the old one couldn’t be removed: {}", e.message));
                }
            }
            wrap(Update::Saved { scope: project.scope.clone(), login: who, result })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_computers_secrets_become_accounts() {
        let secrets = vec![
            json!({"id":"s1","name":"github-ibuildthecloud","type":"oauth",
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
        assert_eq!(
            (by("s1").kind, by("s1").login.as_str(), &by("s1").status),
            (Kind::User, "ibuildthecloud", &Status::Refreshes)
        );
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
        let signed =
            sign_in(&fake.endpoints, "Iv23abc", |c, u| shown.lock().unwrap().push((c, u)), false, None).await.unwrap();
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
        let e = sign_in(&none.endpoints, "Iv23abc", |_, _| {}, false, None).await.err().unwrap();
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
        assert!(sign_in(&no.endpoints, "Iv23abc", |_, _| {}, false, None).await.err().unwrap().contains("said no"));
    }
}
