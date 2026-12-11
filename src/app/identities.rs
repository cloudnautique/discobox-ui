//! GitHub identities: a MOCKED prototype (no server, no GitHub). Credentials becomes "GitHub
//! accounts": connect a user login or a bot login by the device flow, or keep a pasted token.

use super::State;
use super::shell::Page;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    User,
    Bot,
    Token,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// An oauth secret the server refreshes by itself.
    Refreshes,
    /// A token with an end date, or a refresh token that lapses unless a box uses it.
    ReconnectBy(String),
    Expired,
    /// A login GitHub no longer accepts: the access token ran out and the refresh failed.
    Ended,
}

#[derive(Clone, Debug)]
pub struct Account {
    pub id: u32,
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
    Code { bot: bool, code: String, opened: bool, again: Option<u32> },
    /// Approved: the account that was made (or reconnected).
    Connected { id: u32 },
}

/// Where the person is in setting up their own GitHub App.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Setup {
    /// No app yet.
    #[default]
    Start,
    /// Created from the manifest; Device Flow still has to be turned on in its settings.
    DeviceFlow,
    /// Device Flow works; the app has to be installed on the orgs it should reach.
    Install,
    Ready,
}

#[derive(Clone, Debug)]
pub struct Identities {
    pub setup: Setup,
    pub accounts: Vec<Account>,
    pub flow: Flow,
    next: u32,
}

const CODES: [&str; 4] = ["WDJB-MJHT", "K2QF-9PLM", "TR4X-ZZ8B", "H7NC-3VQD"];

impl Default for Identities {
    fn default() -> Self {
        let a = |id, login: &str, kind, orgs: &[&str], status| Account {
            id,
            login: login.into(),
            kind,
            orgs: orgs.iter().map(|o| (*o).into()).collect(),
            status,
        };
        Identities {
            setup: Setup::Start,
            accounts: vec![
                a(1, "ibuildthecloud", Kind::User, &["acme", "discobox-ai"], Status::Refreshes),
                a(2, "acme-bot", Kind::Bot, &["acme"], Status::Refreshes),
                a(3, "web-deploy", Kind::Token, &["acme/web"], Status::ReconnectBy("Dec 28".into())),
                a(4, "old-ci", Kind::Token, &["acme/legacy"], Status::Expired),
            ],
            flow: Flow::Idle,
            next: 5,
        }
    }
}

impl Identities {
    fn code(&self) -> String {
        CODES[self.next as usize % CODES.len()].into()
    }

    pub fn connect(&mut self, bot: bool, again: Option<u32>) {
        let bot = again.and_then(|id| self.accounts.iter().find(|a| a.id == id)).map_or(bot, |a| a.kind == Kind::Bot);
        self.flow = Flow::Code { bot, code: self.code(), opened: false, again };
    }

    pub fn open_device(&mut self) {
        if let Flow::Code { opened, .. } = &mut self.flow {
            *opened = true;
        }
    }

    /// The prototype's stand-in for approving the code on github.com.
    pub fn approve(&mut self) {
        let Flow::Code { bot, again, .. } = self.flow.clone() else { return };
        if let Some(id) = again {
            if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
                a.status = Status::Refreshes;
            }
            self.flow = Flow::Connected { id };
            return;
        }
        let id = self.next;
        self.next += 1;
        let (login, orgs): (String, &[&str]) =
            if bot { (format!("acme-bot-{id}"), &["acme"]) } else { ("wmaxwell".into(), &["acme", "discobox-ai"]) };
        let kind = if bot { Kind::Bot } else { Kind::User };
        self.accounts.push(Account {
            id,
            login,
            kind,
            orgs: orgs.iter().map(|o| (*o).into()).collect(),
            status: Status::Refreshes,
        });
        self.flow = Flow::Connected { id };
    }

    pub fn add_token(&mut self) {
        let id = self.next;
        self.next += 1;
        self.accounts.push(Account {
            id,
            login: format!("pasted-token-{id}"),
            kind: Kind::Token,
            orgs: vec!["acme/web".into()],
            status: Status::ReconnectBy("Mar 3".into()),
        });
        self.flow = Flow::Connected { id };
    }

    /// The prototype's stand-in for a login ending: the first one that refreshes itself.
    pub fn break_one(&mut self) {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.kind != Kind::Token && a.status == Status::Refreshes) {
            a.status = Status::Ended;
        }
    }

    /// The prototype's stand-in for each step of the setup, as the app would see it complete.
    pub fn advance_setup(&mut self) {
        self.setup = match self.setup {
            Setup::Start => Setup::DeviceFlow,
            Setup::DeviceFlow => Setup::Install,
            Setup::Install | Setup::Ready => Setup::Ready,
        };
    }

    pub fn remove(&mut self, id: u32) {
        self.accounts.retain(|a| a.id != id);
    }
}

impl State {
    pub fn open_identities(&mut self) {
        self.shell.page = Page::Identities;
        self.selected = None;
        self.live_selection = None;
        self.box_selection.clear();
    }
}
