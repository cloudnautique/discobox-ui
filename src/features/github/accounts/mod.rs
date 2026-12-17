//! GitHub accounts: the logins Discobox may act as, kept on the computer as `oauth` secrets the
//! server refreshes by itself.
//!
//! Setup makes the person's own GitHub App (`github_app.rs`, manifest flow), checks Device Flow is
//! on, and notes where it is installed. A login is then connected by the device flow: the app
//! holds the tokens only long enough to hand them to the server (`create-secret`, type `oauth`),
//! which refreshes them from then on, with this app closed. In the offline demo every GitHub step
//! is a stand-in the page can advance.

use crate::features::github::app::{self as gh, Failure};
use crate::jobs::Jobs;
use crate::prefs::GithubApp;
use crate::settings_catalog::Project;
use serde_json::Value;
use std::time::Duration;

mod act;
mod existing;
mod flow;
mod form;
mod manage;
mod secrets;
#[cfg(test)]
mod tests;
mod update;

pub use act::{IdentityAction, act};
pub use form::Form;
pub use manage::app_through;
pub use secrets::{account_of, is_github_account, is_github_host, is_github_secret, reaches_github, valid_scope};
use secrets::{accounts_of, demo_apps, read_job, secret_routes, secret_value, sign_in, token_routes};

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
    pub(crate) id: String,
    /// The secret's name: `github-<login>`, `github-bot-<login>` or the pasted token's.
    name: String,
    pub(crate) login: String,
    pub(crate) kind: Kind,
    pub(crate) orgs: Vec<String>,
    pub(crate) status: Status,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Flow {
    #[default]
    Idle,
    /// The code is on screen and the person has not approved it on GitHub yet.
    Code { bot: bool, client_id: String, code: String, uri: String, opened: bool, again: Option<String> },
    /// More than one App could sign this login in: which?
    /// `scope` and `login` are the computer and the login being reconnected, as they were when the
    /// question was asked: the answer is applied only to those.
    /// `question` numbers the asking: a replacement question for the same App is another one.
    Choose { bot: bool, again: Option<String>, scope: String, login: String, question: u32 },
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
    setup: Setup,
    /// The setup card is open (for the App in `app`, or a new one).
    card: bool,
    accounts: Vec<Account>,
    flow: Flow,
    /// What went wrong, in words, until the next step.
    error: Option<String>,
    /// What the app is waiting on (the browser, GitHub), in words.
    busy: Option<String>,
    /// The accounts have been read from the computer this visit.
    pub(crate) read: bool,
    /// Logins the offline demo has "ended" (the server would record a refusal).
    demo_rejected: Vec<String>,
    next: u32,
    /// How many times *Which GitHub app?* was asked.
    questions: u32,
    /// Every App on this desktop, as saved in preferences; changes are handed back when
    /// `apps_changed` is set.
    apps: Vec<GithubApp>,
    /// The App in the setup card (also in `apps` once GitHub has made it).
    app: Option<GithubApp>,
    /// Who will own the App being made, from the Owner field.
    making_owner: String,
    making_public: bool,
    making_admin: bool,
    /// Set when `apps` changed and preferences should be written.
    apps_changed: bool,
    /// The saved Apps have been taken from preferences.
    loaded: bool,
    /// Logins made through an App that was removed here (saved with the Apps).
    removed_logins: Vec<String>,
    /// The offline demo's two Apps have been put in the list.
    demo_seeded: bool,
    /// The computer these accounts were last shown for is the offline demo (kept while another
    /// tab, which has no computer, is showing): nothing done to a demo's Apps is saved to disk.
    on_demo: bool,
    /// Apps already asked about this visit, so a broken login asks once.
    probed: Vec<String>,
    /// Apps one background probe was told were gone. One answer is not enough to say so (a proxy,
    /// a captive portal or an outage answers 404 too): it is only shown, never saved.
    suspected: Vec<String>,
    /// Apps a "Check again" is asking about.
    checking: Vec<String>,
    probes: Vec<crate::jobs::Task>,
    /// The computer the accounts, flow and form below belong to.
    scope: Option<crate::settings_catalog::Scope>,
    /// The number of the current setup or sign-in attempt.
    attempt: u64,
    /// Every read of the computer's logins has a number, and one older than a read already
    /// applied is dropped: a read begun before a removal can't bring the login back.
    reads: std::sync::Arc<std::sync::atomic::AtomicU64>,
    read_seen: u64,
    /// Add a token: the form is open.
    token_form: bool,
    /// The running browser or sign-in wait; dropping it stops it.
    task: Option<crate::jobs::Task>,
    /// The right to run the flow `task` is running (see `github::flows`).
    lease: Option<crate::features::github::flows::FlowLease>,
    /// The card asks for an App the person already has instead of making one.
    existing: bool,
    /// The manifest flow is waiting on the browser. GitHub makes the App whichever computer is
    /// showing, so a change of computer doesn't end the wait: the App it brings back is saved.
    making_app: bool,
}

/// What saving a login did beyond saving it.
#[derive(Clone, Debug, Default)]
pub struct Aftermath {
    /// The login's secret was renewed in place: this id stays, and boxes bound to it keep working.
    rotated: Option<String>,
    /// It could only be saved as a new secret, replacing the old: boxes bound to the old one
    /// need binding again.
    rebind: bool,
    /// ... because the login now reaches organisations the old secret's routes don't.
    new_routes: bool,
    /// The login was made on the offline demo's computer: nothing about it is remembered.
    demo: bool,
    /// The App this login came through and its secret's name: linked once the save is known to
    /// have worked.
    link: Option<(String, String)>,
    /// The id of the secret the login was saved as, once the server said.
    secret_id: Option<String>,
    /// The new secret exists on the server, whatever came after (a replace whose old secret
    /// couldn't be removed): the login is linked and the list read again, not hidden.
    new_saved: bool,
}

impl Aftermath {
    /// The id of the secret the login was saved as, once the server said.
    pub fn secret_id(&self) -> Option<&str> {
        self.secret_id.as_deref()
    }
}

pub enum Update {
    /// Every setup or sign-in attempt has a number; an update from one that was cancelled or
    /// replaced is dropped (the queue can still hold it after its task is aborted).
    AppMade(u64, Result<gh::App, String>),
    /// Device Flow was checked for the App with this client ID.
    DeviceChecked(u64, String, Result<(), Failure>),
    /// GitHub was asked about an App the person already had.
    ExistingChecked(u64, Box<GithubApp>, Result<(), Failure>),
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
        /// Which read this is, numbered when it was dispatched (`Accounts::next_read`).
        seq: u64,
        /// The login whose delete the server accepted just before this read: gone whatever
        /// else this read says (it is applied apart from the read's number).
        removed: Option<String>,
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

impl Accounts {
    /// Where the person is in setting up their own App.
    pub fn setup(&self) -> Setup {
        self.setup
    }

    /// The App card is open.
    pub fn card(&self) -> bool {
        self.card
    }

    pub fn accounts(&self) -> &[Account] {
        &self.accounts
    }

    pub fn flow(&self) -> &Flow {
        &self.flow
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn busy(&self) -> Option<&str> {
        self.busy.as_deref()
    }

    pub fn apps(&self) -> &[GithubApp] {
        &self.apps
    }

    /// The App being set up or chosen.
    pub fn app(&self) -> Option<&GithubApp> {
        self.app.as_ref()
    }

    pub fn removed_logins(&self) -> &[String] {
        &self.removed_logins
    }

    /// Everything shown is the offline demo's stand-in.
    pub fn on_demo(&self) -> bool {
        self.on_demo
    }

    /// Logins whose App GitHub no longer seems to know.
    pub fn suspected(&self) -> &[String] {
        &self.suspected
    }

    /// Apps being asked about right now.
    pub fn checking(&self) -> &[String] {
        &self.checking
    }

    pub fn scope(&self) -> Option<&crate::settings_catalog::Scope> {
        self.scope.as_ref()
    }

    /// The pasted-token form is open.
    pub fn token_form(&self) -> bool {
        self.token_form
    }

    /// Whether the saved Apps or removed logins changed since last asked (and forgets it).
    pub fn take_apps_changed(&mut self) -> bool {
        std::mem::take(&mut self.apps_changed)
    }

    pub fn close_token_form(&mut self) {
        self.token_form = false;
    }

    pub fn toggle_token_form(&mut self) {
        self.error = None;
        self.token_form = !self.token_form;
    }

    /// Says `line` where the setup says what went wrong.
    pub fn tell(&mut self, line: String) {
        self.error = Some(line);
    }

    /// A saved App to show (the `--snap` scenes).
    pub fn add_app(&mut self, app: GithubApp) {
        self.apps.push(app);
    }
}

/// What the accounts need from the window that shows them.
pub struct Env {
    /// The computer whose secrets these are (None when none is connected).
    pub(in crate::features::github) project: Option<Project>,
    /// The offline demo: every GitHub step is a stand-in.
    pub(in crate::features::github) demo: bool,
    /// The name to give the app on GitHub, from its field.
    pub(in crate::features::github) app_name: String,
    /// Who should own it, from its field: an org's login, or empty or your own login for you.
    pub(in crate::features::github) app_owner: String,
    /// "Let other accounts install it" is ticked.
    pub(in crate::features::github) app_public: bool,
    /// "Let it create repositories and forks" is ticked: the app also asks for administration.
    pub(in crate::features::github) app_admin: bool,
}

/// What a call that talks to the server needs from the window: its `Env`, its job queue and how
/// to wrap an `Update` as that window's message. The Settings window runs on its own message type,
/// so the accounts are generic over it; this is the one place that bundles the three.
pub struct Ax<'a, M> {
    env: &'a Env,
    jobs: &'a mut Jobs<M>,
    wrap: fn(Update) -> M,
}

impl<'a, M> Ax<'a, M> {
    pub fn new(env: &'a Env, jobs: &'a mut Jobs<M>, wrap: fn(Update) -> M) -> Self {
        Ax { env, jobs, wrap }
    }

    fn parts(&mut self) -> (&Env, &mut Jobs<M>, fn(Update) -> M) {
        (self.env, &mut *self.jobs, self.wrap)
    }
}

impl Env {
    fn scope(&self) -> Option<&crate::settings_catalog::Scope> {
        self.project.as_ref().map(|p| &p.scope)
    }
}
