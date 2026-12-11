//! GitHub accounts: the logins Discobox may act as, kept on the computer as `oauth` secrets the
//! server refreshes by itself.
//!
//! Setup makes the person's own GitHub App (`github_app.rs`, manifest flow), checks Device Flow is
//! on, and notes where it is installed. A login is then connected by the device flow: the app
//! holds the tokens only long enough to hand them to the server (`create-secret`, type `oauth`),
//! which refreshes them from then on, with this app closed. In the offline demo every GitHub step
//! is a stand-in the page can advance.

use super::shell::Page;
use super::{Msg, State};
use crate::client::{Operation, Request};
use crate::github_app::{self as gh, Endpoints, Poll};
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
    /// A token with an end date.
    ReconnectBy(String),
    Expired,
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
pub struct Identities {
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
    read: bool,
    seeded: bool,
    next: u32,
    /// The running browser or sign-in wait; dropping it stops it.
    task: Option<crate::jobs::Task>,
}

pub enum Update {
    AppMade(Result<gh::App, String>),
    DeviceChecked(Result<(), String>),
    Code { code: String, uri: String },
    Signed(Result<Box<Signed>, String>),
    Saved { host: String, generation: u64, login: String, result: Result<(), String> },
    Read { host: String, generation: u64, secrets: Vec<Value>, rejections: Vec<Value> },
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

impl Identities {
    fn seed_demo(&mut self) {
        if std::mem::replace(&mut self.seeded, true) {
            return;
        }
        let a = |id: &str, login: &str, kind, orgs: &[&str], status| Account {
            id: id.into(),
            login: login.into(),
            kind,
            orgs: orgs.iter().map(|o| (*o).into()).collect(),
            status,
        };
        self.accounts = vec![
            a("1", "ibuildthecloud", Kind::User, &["acme", "discobox-ai"], Status::Refreshes),
            a("2", "acme-bot", Kind::Bot, &["acme"], Status::Refreshes),
            a("3", "web-deploy", Kind::Token, &["acme/web"], Status::ReconnectBy("Dec 28".into())),
            a("4", "old-ci", Kind::Token, &["acme/legacy"], Status::Expired),
        ];
        self.next = 5;
    }

    /// The prototype's stand-in for a login ending: the first one that refreshes itself.
    pub fn break_one(&mut self) {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.kind != Kind::Token && a.status == Status::Refreshes) {
            a.status = Status::Ended;
        }
    }
}

/// Accounts from the server's secrets. A GitHub sign-in is an `oauth` secret named
/// `github-<login>` (`github-bot-<login>` for a bot); a pasted token is any other secret whose
/// routes reach github.com.
fn accounts_of(secrets: &[Value], rejections: &[Value]) -> Vec<Account> {
    let rejected = |id: &str| {
        rejections.iter().any(|r| ["secretId", "secretID", "secret"].iter().any(|k| r[*k].as_str() == Some(id)))
    };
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
    let expires = tokens.expires_in.map(|s| (chrono::Utc::now() + chrono::Duration::seconds(s as i64)).to_rfc3339());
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

impl State {
    pub fn open_identities(&mut self) {
        self.shell.page = Page::Identities;
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
        if self.is_demo() {
            self.shell.identities.seed_demo();
            return;
        }
        let ids = &mut self.shell.identities;
        if let Some(app) = self.prefs.github_app.as_ref().filter(|a| !a.client_id.is_empty())
            && ids.task.is_none()
            && ids.setup == Setup::Start
        {
            ids.setup = match app.stage.as_str() {
                "ready" => Setup::Ready,
                "install" => Setup::Install,
                _ => Setup::DeviceFlow,
            };
            ids.app_name = app.name.clone();
        }
        self.read_identities();
    }

    fn identity_host(&self) -> Option<(String, u64, String, std::sync::Arc<dyn crate::client::Client>)> {
        self.scoped_hosts()
            .find(|h| h.connection.is_connected() && h.project_id.is_some())
            .map(|h| (h.id.clone(), h.generation, h.project_id.clone().unwrap_or_default(), h.client.clone()))
    }

    /// Reads the computer's GitHub secrets, and the server's record of ones it refused.
    pub fn read_identities(&mut self) {
        if self.is_demo() {
            return;
        }
        let Some((host, generation, project, client)) = self.identity_host() else { return };
        self.jobs.spawn(move || {
            let read = |op| {
                client
                    .perform(&Request::new(op).project(project.clone()))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            };
            let secrets = read(Operation::Secrets).map(|v| v["secrets"].as_array().cloned().unwrap_or_default());
            let rejections = read(Operation::SecretRejections)
                .map(|v| v["secretRejections"].as_array().cloned().unwrap_or_default());
            Msg::Identity(Box::new(Update::Read {
                host,
                generation,
                secrets: secrets.unwrap_or_default(),
                rejections: rejections.unwrap_or_default(),
            }))
        });
    }

    fn save_app(&mut self, app: Option<&gh::App>, stage: Setup) {
        let current = self.prefs.github_app.clone().unwrap_or_default();
        self.prefs.github_app = Some(crate::prefs::GithubApp {
            client_id: app.map_or(current.client_id.clone(), |a| a.client_id.clone()),
            slug: app.map_or(current.slug.clone(), |a| a.slug.clone()),
            name: app.map_or(current.name.clone(), |a| if a.name.is_empty() { a.slug.clone() } else { a.name.clone() }),
            stage: stage.stage().into(),
        });
        self.shell.identities.app_name = self.prefs.github_app.as_ref().map(|a| a.name.clone()).unwrap_or_default();
        self.prefs_changed();
    }

    /// The setup card's button: each press does the step it is on.
    pub fn identity_app_step(&mut self) {
        let demo = self.is_demo();
        let ids = &mut self.shell.identities;
        ids.error = None;
        if demo {
            ids.setup = match ids.setup {
                Setup::Start => Setup::DeviceFlow,
                Setup::DeviceFlow => Setup::Install,
                Setup::Install | Setup::Ready => Setup::Ready,
            };
            return;
        }
        if ids.task.is_some() {
            return;
        }
        let endpoints = Endpoints::from_env();
        match ids.setup {
            Setup::Start => {
                ids.busy = Some("Waiting for you to finish creating the app in your browser…".into());
                let name = format!(
                    "discobox-{}",
                    self.prefs.local_name().to_lowercase().replace(|c: char| !c.is_ascii_alphanumeric(), "-")
                );
                self.shell.identities.task = self.jobs.spawn_cancellable(async move {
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
                    Msg::Identity(Box::new(Update::AppMade(result)))
                });
            }
            Setup::DeviceFlow => {
                let Some(client_id) = self.prefs.github_app.as_ref().map(|a| a.client_id.clone()) else { return };
                ids.busy = Some("Asking GitHub for a sign-in code…".into());
                self.shell.identities.task = self.jobs.spawn_cancellable(async move {
                    let result = gh::device_code(&endpoints, &client_id).await.map(drop);
                    Msg::Identity(Box::new(Update::DeviceChecked(result)))
                });
            }
            Setup::Install => {
                self.save_app(None, Setup::Ready);
                self.shell.identities.setup = Setup::Ready;
            }
            Setup::Ready => {}
        }
    }

    pub fn identity_app_reset(&mut self) {
        self.shell.identities.setup = Setup::Start;
        self.shell.identities.error = None;
        self.shell.identities.task = None;
        self.shell.identities.busy = None;
        if !self.is_demo() {
            self.prefs.github_app = None;
            self.prefs_changed();
        }
    }

    pub fn identity_open_settings(&mut self) {
        if let Some(app) = self.prefs.github_app.as_ref().filter(|_| !self.is_demo()) {
            let _ = gh::open_url(&format!("{}/settings/apps/{}", Endpoints::from_env().web, app.slug));
        }
    }

    pub fn identity_open_install(&mut self) {
        if let Some(app) = self.prefs.github_app.as_ref().filter(|_| !self.is_demo()) {
            let _ = gh::open_url(&format!("{}/apps/{}/installations/new", Endpoints::from_env().web, app.slug));
        }
    }

    pub fn identity_connect(&mut self, bot: bool, again: Option<String>) {
        let demo = self.is_demo();
        let ids = &mut self.shell.identities;
        ids.error = None;
        let bot = again
            .as_ref()
            .and_then(|id| ids.accounts.iter().find(|a| &a.id == id))
            .map_or(bot, |a| a.kind == Kind::Bot);
        if demo {
            let code = CODES[ids.next as usize % CODES.len()].to_owned();
            ids.flow = Flow::Code { bot, code, uri: "https://github.com/login/device".into(), opened: false, again };
            return;
        }
        let Some(client_id) = self.prefs.github_app.as_ref().map(|a| a.client_id.clone()).filter(|c| !c.is_empty())
        else {
            ids.error = Some("Set up your GitHub app first.".into());
            return;
        };
        ids.flow = Flow::Code { bot, code: String::new(), uri: String::new(), opened: false, again: again.clone() };
        ids.busy = Some("Asking GitHub for a sign-in code…".into());
        let endpoints = Endpoints::from_env();
        let publish = self.jobs.publisher();
        self.shell.identities.task = self.jobs.spawn_cancellable(async move {
            let announce = move |code: String, uri: String| {
                publish(Msg::Identity(Box::new(Update::Code { code, uri })));
            };
            let result = sign_in(&endpoints, &client_id, announce, bot, again).await.map(Box::new);
            Msg::Identity(Box::new(Update::Signed(result)))
        });
    }

    pub fn identity_open_device(&mut self) {
        let demo = self.is_demo();
        let ids = &mut self.shell.identities;
        if let Flow::Code { opened, uri, .. } = &mut ids.flow {
            if !demo && !uri.is_empty() {
                let _ = gh::open_url(uri);
            }
            *opened = true;
        }
    }

    /// The prototype's stand-in for approving the code on github.com (the offline demo only).
    pub fn identity_approve(&mut self) {
        let ids = &mut self.shell.identities;
        let Flow::Code { bot, again, .. } = ids.flow.clone() else { return };
        if !self.is_demo() {
            return;
        }
        let ids = &mut self.shell.identities;
        if let Some(id) = &again {
            if let Some(a) = ids.accounts.iter_mut().find(|a| &a.id == id) {
                a.status = Status::Refreshes;
                ids.flow = Flow::Connected { login: a.login.clone() };
            }
            return;
        }
        let id = ids.next;
        ids.next += 1;
        let (login, orgs): (String, &[&str]) =
            if bot { (format!("acme-bot-{id}"), &["acme"]) } else { ("wmaxwell".into(), &["acme", "discobox-ai"]) };
        ids.accounts.push(Account {
            id: id.to_string(),
            login: login.clone(),
            kind: if bot { Kind::Bot } else { Kind::User },
            orgs: orgs.iter().map(|o| (*o).into()).collect(),
            status: Status::Refreshes,
        });
        ids.flow = Flow::Connected { login };
    }

    pub fn identity_cancel(&mut self) {
        let ids = &mut self.shell.identities;
        ids.flow = Flow::Idle;
        ids.task = None;
        ids.busy = None;
    }

    pub fn identity_add_token(&mut self) {
        if !self.is_demo() {
            self.shell.identities.error = Some(
                "Pasted tokens are added in Settings ▸ Credentials for now. Connect GitHub keeps itself signed in."
                    .into(),
            );
            return;
        }
        let ids = &mut self.shell.identities;
        let id = ids.next;
        ids.next += 1;
        ids.accounts.push(Account {
            id: id.to_string(),
            login: format!("pasted-token-{id}"),
            kind: Kind::Token,
            orgs: vec!["acme/web".into()],
            status: Status::ReconnectBy("Mar 3".into()),
        });
        ids.flow = Flow::Connected { login: format!("pasted-token-{id}") };
    }

    pub fn identity_remove(&mut self, id: &str) {
        if self.is_demo() {
            self.shell.identities.accounts.retain(|a| a.id != id);
            return;
        }
        let Some((host, generation, project, client)) = self.identity_host() else { return };
        let id = id.to_owned();
        self.jobs.spawn(move || {
            let mut request = Request::new(Operation::DeleteSecret).project(project.clone());
            request.secret_id = Some(id);
            let result = client.perform(&request).map(drop);
            let read = |op| {
                client
                    .perform(&Request::new(op).project(project.clone()))
                    .ok()
                    .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
            };
            let _ = result;
            Msg::Identity(Box::new(Update::Read {
                host,
                generation,
                secrets: read(Operation::Secrets)
                    .map(|v| v["secrets"].as_array().cloned().unwrap_or_default())
                    .unwrap_or_default(),
                rejections: read(Operation::SecretRejections)
                    .map(|v| v["secretRejections"].as_array().cloned().unwrap_or_default())
                    .unwrap_or_default(),
            }))
        });
    }

    pub(super) fn apply_identity(&mut self, update: Update) {
        match update {
            Update::AppMade(result) => {
                let ids = &mut self.shell.identities;
                ids.task = None;
                ids.busy = None;
                match result {
                    Ok(app) => {
                        self.save_app(Some(&app), Setup::DeviceFlow);
                        self.shell.identities.setup = Setup::DeviceFlow;
                    }
                    Err(e) => ids.error = Some(e),
                }
            }
            Update::DeviceChecked(result) => {
                let ids = &mut self.shell.identities;
                ids.task = None;
                ids.busy = None;
                match result {
                    Ok(()) => {
                        self.save_app(None, Setup::Install);
                        self.shell.identities.setup = Setup::Install;
                    }
                    Err(e) => ids.error = Some(e),
                }
            }
            Update::Code { code, uri } => {
                let ids = &mut self.shell.identities;
                ids.busy = Some("Waiting for you to approve on GitHub…".into());
                if let Flow::Code { code: c, uri: u, .. } = &mut ids.flow {
                    *c = code;
                    *u = uri;
                }
            }
            Update::Signed(result) => {
                self.shell.identities.task = None;
                self.shell.identities.busy = None;
                match result {
                    Err(e) => {
                        self.shell.identities.flow = Flow::Idle;
                        self.shell.identities.error = Some(e);
                    }
                    Ok(signed) => self.save_login(*signed),
                }
            }
            Update::Saved { host, generation, login, result } => {
                if self.host(&host).is_none_or(|h| h.generation != generation) {
                    return;
                }
                let ids = &mut self.shell.identities;
                ids.busy = None;
                match result {
                    Ok(()) => {
                        ids.flow = Flow::Connected { login };
                        self.read_identities();
                    }
                    Err(e) => {
                        ids.flow = Flow::Idle;
                        ids.error = Some(e);
                    }
                }
            }
            Update::Read { host, generation, secrets, rejections } => {
                if self.host(&host).is_none_or(|h| h.generation != generation) {
                    return;
                }
                let ids = &mut self.shell.identities;
                ids.read = true;
                ids.accounts = accounts_of(&secrets, &rejections);
            }
        }
    }

    /// Hands a new login to the computer as an `oauth` secret; a reconnect then removes the one it
    /// replaces. The tokens leave this app here and are not kept.
    fn save_login(&mut self, signed: Signed) {
        let Some((host, generation, project, client)) = self.identity_host() else {
            self.shell.identities.flow = Flow::Idle;
            self.shell.identities.error = Some("Connect to a computer first: the login is kept there.".into());
            return;
        };
        let Some(client_id) = self.prefs.github_app.as_ref().map(|a| a.client_id.clone()) else { return };
        let endpoints = Endpoints::from_env();
        let Signed { tokens, login, mut installs, bot, again } = signed;
        if !installs.iter().any(|o| o.eq_ignore_ascii_case(&login.login)) {
            installs.insert(0, login.login.clone());
        }
        let name = if bot { format!("github-bot-{}", login.login) } else { format!("github-{}", login.login) };
        let metadata = json!({"name": name, "type": "oauth", "routes": secret_routes(&installs)});
        let value = secret_value(&tokens, &client_id, &endpoints);
        self.shell.identities.busy = Some(format!("Saving {} on this computer…", login.login));
        let who = login.login.clone();
        self.jobs.spawn(move || {
            let mut request = Request::new(Operation::CreateSecret).project(project.clone());
            request.payload = Some(metadata);
            request.sensitive_value = Some(value);
            let mut result =
                client.perform(&request).map(drop).map_err(|e| format!("Couldn’t save the login: {}", e.message));
            if result.is_ok()
                && let Some(old) = again
            {
                let mut request = Request::new(Operation::DeleteSecret).project(project);
                request.secret_id = Some(old);
                if let Err(e) = client.perform(&request) {
                    result = Err(format!("The new login is saved, but the old one couldn’t be removed: {}", e.message));
                }
            }
            Msg::Identity(Box::new(Update::Saved { host, generation, login: who, result }))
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
        assert!(value["accessTokenExpiresAt"].as_str().is_some_and(|d| d.contains('T')));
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
            ("/user", 200, r#"{"login":"wmaxwell","type":"User"}"#.into()),
        ])
        .await;
        let shown = std::sync::Mutex::new(Vec::new());
        let signed =
            sign_in(&fake.endpoints, "Iv23abc", |c, u| shown.lock().unwrap().push((c, u)), false, None).await.unwrap();
        assert_eq!(
            shown.lock().unwrap().as_slice(),
            [("WDJB-MJHT".to_owned(), "https://github.com/login/device".to_owned())]
        );
        assert_eq!((signed.login.login.as_str(), signed.installs.clone()), ("wmaxwell", vec!["acme".to_owned()]));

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
