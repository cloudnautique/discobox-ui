//! A working prototype of the onboarding and day-one design (docs/design/onboarding), in demo
//! mode only. Everything here is fake: no request reaches a server. The prototype has its own
//! manager, credentials and approvals, and a clock that plays the first assessment and the
//! workers that follow it. `ui::psycho::prototype` turns this into the script's model, and the
//! script asks for changes with [`Op`].

use rune::TextEdit;
use serde::{Deserialize, Serialize};

/// Seconds each step of the first assessment takes.
pub const STEP_SECONDS: f64 = 1.8;
/// How many steps the first assessment has (`STEPS` in psycho/prototype/copy.ts). Steps 1 and 2
/// read pull requests and issues, and need GitHub.
pub const STEP_COUNT: usize = 6;
/// The grant lifetimes on offer, in hours (`DURATIONS` in copy.ts).
pub const DURATION_HOURS: [u32; 4] = [1, 8, 24, 720];
/// How many schedules, starter jobs and report suggestions the script offers (copy.ts).
pub const SCHEDULE_COUNT: u8 = 3;
pub const JOB_COUNT: u8 = 4;
pub const SUGGESTION_COUNT: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Screen {
    Home,
    Setup,
    Manager,
    Inbox,
    Credentials,
    Explainer,
    /// The classic box list and workspace, inside the new shell.
    Boxes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Repo,
    Name,
    Token,
}

/// What the prototype's script may ask for, inside `Action::Proto`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum Op {
    Nav {
        screen: Screen,
    },
    /// Starts the setup walkthrough, from a repo or without one.
    Begin {
        with_repo: bool,
    },
    Next {},
    Back {},
    CancelSetup {},
    SkipRepo {},
    PickRecent {
        repo: String,
    },
    PickJob {
        index: u8,
    },
    PickSchedule {
        index: u8,
    },
    DecideLater {},
    AddCredential {},
    SetSource {
        index: u8,
    },
    ToggleScope {
        index: u8,
    },
    SetDuration {
        index: u8,
    },
    ToggleShare {},
    SaveCredential {},
    CloseSheet {},
    Explain {},
    StartManager {},
    SetTab {
        tab: u8,
    },
    AddRepo {},
    Review {
        id: String,
    },
    Approve {},
    Deny {},
    MakeJob {
        index: u8,
    },
    /// Opens the box a worker task runs in, in Boxes.
    OpenTask {
        manager: u8,
        index: u8,
    },
    /// Opens the manager's own box, in Boxes.
    OpenManagerBox {},
    /// Shows another manager's page.
    OpenManager {
        index: u8,
    },
    /// Opens any box from the sidebar, in Boxes.
    SelectBox {
        id: String,
    },
    /// The open box's header: show its files or its terminal, toggle the inspector, open its
    /// desktop, and its primary action (start, stop or restore). The shell carries these out on
    /// the classic app's state.
    BoxFiles {},
    BoxInspector {},
    BoxDesktop {},
    BoxPrimary {},
    Classic {},
    Restart {},
}

/// Where GitHub stands during setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Need {
    Missing,
    Ready,
    Later,
}

pub struct Setup {
    pub step: u8,
    pub with_repo: bool,
    pub job: u8,
    pub schedule: u8,
    pub github: Need,
    /// The GitHub grant chosen in setup, once `github` is `Ready`.
    pub grant: Option<Grant>,
}

#[derive(Clone)]
pub struct CredentialDraft {
    pub source: u8,
    pub scopes: [bool; 3],
    pub duration: u8,
    pub share: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Requester {
    /// The manager at this index itself, for the first assessment.
    Assessment(usize),
    /// A worker, the manager's task at this index, asking for access its manager shares.
    Worker(usize, usize),
}

/// What a box asks to do with GitHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Access {
    /// Read code, pull requests and issues.
    ReadRepo,
    /// Edit the repository's labels.
    EditLabels,
}

#[derive(Clone)]
pub struct Approval {
    pub id: String,
    pub requester: Requester,
    pub box_name: String,
    /// The agent's own words.
    pub reason: String,
    pub access: Access,
    /// The credential it would use.
    pub credential: String,
    pub asked_at: f64,
    pub duration: u8,
    pub share: bool,
    /// Asking to use access its manager shares (delegation), rather than its own.
    pub delegated: bool,
}

pub enum Sheet {
    Credential(CredentialDraft),
    Approval(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum TaskState {
    Working,
    /// Paused on an approval.
    Waiting,
    Done,
    /// Ended without the access it asked for.
    Denied,
}

#[derive(Clone)]
pub struct Task {
    pub title: String,
    pub box_name: String,
    /// The demo box it runs in, once the demo computer made it.
    pub box_id: Option<String>,
    pub link: String,
    pub state: TaskState,
    pub since: f64,
}

/// A manager's job: the one picked in setup, or one made from a report suggestion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Job {
    Picked { job: u8, schedule: u8 },
    Suggested { index: u8 },
}

/// One line of a manager's activity.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Activity {
    Created,
    RepoAdded,
    ReportReady,
    Answered { approved: bool, box_name: String, access: Access },
    JobAdded { index: u8 },
    Started { box_name: String, title: String },
    Finished { box_name: String, title: String },
}

pub struct Assessment {
    pub step: usize,
    pub step_started: f64,
    pub waiting: bool,
    /// GitHub was denied: the PR and issue steps were skipped.
    pub limited: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Grant {
    pub credential: String,
    pub duration: u8,
    pub share: bool,
}

pub struct Report {
    pub at: f64,
    /// Written without GitHub.
    pub limited: bool,
}

pub struct Manager {
    pub name: String,
    pub repo: Option<String>,
    pub tab: u8,
    pub jobs: Vec<Job>,
    pub assessment: Option<Assessment>,
    pub report: Option<Report>,
    pub github: Option<Grant>,
    pub tasks: Vec<Task>,
    pub activity: Vec<(f64, Activity)>,
    /// How many of the scripted worker events have happened.
    pub events: usize,
    /// The demo box the manager runs in, once the demo computer made it.
    pub box_id: Option<String>,
}

/// Whose demo box one is: a manager's, or a worker task's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Manager(usize),
    Task(usize, usize),
}

/// A demo box the prototype wants made, for the shell to ask the demo computer for.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub owner: Owner,
    pub title: String,
    pub prompt: String,
    pub repo: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Source {
    Pasted,
    Server,
}

pub struct Credential {
    pub name: String,
    pub source: Source,
    /// When it was added, as the server dates it; `None` for one added this session.
    pub added: Option<&'static str>,
    pub route: String,
    pub expires_in_hours: Option<u32>,
    /// Boxes using it other than the prototype's manager.
    pub used_by: Vec<String>,
}

pub struct Prototype {
    /// Showing the classic app instead.
    pub classic: bool,
    pub screen: Screen,
    /// Where the explainer's Back goes.
    pub explained_from: Screen,
    pub setup: Option<Setup>,
    pub managers: Vec<Manager>,
    /// The manager whose page shows.
    pub current: usize,
    pub sheet: Option<Sheet>,
    pub approvals: Vec<Approval>,
    pub credentials: Vec<Credential>,
    pub repo: TextEdit,
    pub name: TextEdit,
    pub token: TextEdit,
    pub now: f64,
    /// A demo box to select, and whether to show its files, for the shell to carry out.
    pub focus: Option<(String, Option<bool>)>,
    /// The classic selection last seen, once the inventory loaded; `None` before.
    pub seen: Option<Option<String>>,
    /// The worker task whose box is open in Boxes, when it was opened as that task.
    pub opened_task: Option<(usize, usize)>,
    /// Demo boxes to make, and the ones made, for Start over to remove.
    pub wanted: Vec<Wanted>,
    pub made: Vec<String>,
    /// Demo boxes Start over left for the shell to remove.
    pub discard: Vec<String>,
    /// A box opened before the demo computer had made it: it opens once made.
    pub awaiting: Option<Owner>,
}

/// The saved GitHub credential, and the server's.
pub const PERSONAL: &str = "GitHub · personal";
pub const SERVER: &str = "GitHub · acme-org";
/// What a pasted token is saved as.
pub const PASTED: &str = "GitHub · acme";

impl Default for Prototype {
    fn default() -> Self {
        Prototype {
            classic: false,
            screen: Screen::Home,
            explained_from: Screen::Home,
            setup: None,
            managers: Vec::new(),
            current: 0,
            sheet: None,
            approvals: Vec::new(),
            credentials: vec![
                Credential {
                    name: PERSONAL.into(),
                    source: Source::Pasted,
                    added: Some("Nov 12"),
                    route: "api.github.com/**".into(),
                    expires_in_hours: None,
                    used_by: Vec::new(),
                },
                Credential {
                    name: SERVER.into(),
                    source: Source::Server,
                    added: Some("Oct 3"),
                    route: "api.github.com/repos/acme/**".into(),
                    expires_in_hours: None,
                    used_by: Vec::new(),
                },
                Credential {
                    name: "Terraform Cloud".into(),
                    source: Source::Server,
                    added: Some("Oct 3"),
                    route: "app.terraform.io/api/v2/**".into(),
                    expires_in_hours: Some(6),
                    used_by: vec!["infra-live-box".into()],
                },
            ],
            repo: TextEdit::default(),
            name: TextEdit::default(),
            token: TextEdit::default().secure(),
            now: 0.0,
            focus: None,
            seen: None,
            opened_task: None,
            wanted: Vec::new(),
            made: Vec::new(),
            discard: Vec::new(),
            awaiting: None,
        }
    }
}

/// `owner/repo`, an https URL or an scp-style Git URL, reduced to `owner/repo`.
pub fn repo_slug(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches('/').trim_end_matches(".git");
    let t = t
        .strip_prefix("https://github.com/")
        .or_else(|| t.strip_prefix("http://github.com/"))
        .or_else(|| t.strip_prefix("git@github.com:"))
        .or_else(|| t.strip_prefix("github.com/"))
        .unwrap_or(t);
    let mut parts = t.split('/');
    let (owner, name) = (parts.next()?, parts.next()?);
    let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
    (parts.next().is_none() && ok(owner) && ok(name)).then(|| format!("{owner}/{name}"))
}

/// `acme/terraform-provider-acme` → `terraform-manager`.
pub fn default_name(slug: Option<&str>) -> String {
    match slug.and_then(|s| s.split('/').nth(1)) {
        Some(repo) => format!("{}-manager", repo.split(['-', '_', '.']).next().unwrap_or(repo)),
        None => "my-manager".into(),
    }
}

impl Prototype {
    pub fn field(&mut self, field: Field) -> &mut TextEdit {
        match field {
            Field::Repo => &mut self.repo,
            Field::Name => &mut self.name,
            Field::Token => &mut self.token,
        }
    }

    pub fn slug(&self) -> Option<String> {
        repo_slug(&self.repo.text)
    }

    pub fn manager_name(&self) -> String {
        let typed = self.name.text.trim();
        if typed.is_empty() { default_name(self.slug().as_deref()) } else { typed.to_owned() }
    }

    /// Whether the current setup step's Continue is enabled.
    pub fn can_continue(&self) -> bool {
        match &self.setup {
            Some(setup) if setup.step == 0 && setup.with_repo => self.slug().is_some(),
            Some(setup) if setup.step == 2 => setup.github != Need::Missing || !setup.with_repo,
            Some(_) => true,
            None => false,
        }
    }

    /// The manager whose page shows.
    pub fn manager(&self) -> Option<&Manager> {
        self.managers.get(self.current)
    }

    fn manager_mut(&mut self) -> Option<&mut Manager> {
        self.managers.get_mut(self.current)
    }

    /// The task opened in Boxes, if any.
    pub fn opened(&self) -> Option<&Task> {
        let (m, t) = self.opened_task?;
        self.managers.get(m)?.tasks.get(t)
    }

    /// The demo box an owner runs in, once made.
    pub fn box_of(&self, owner: Owner) -> Option<&str> {
        match owner {
            Owner::Manager(m) => self.managers.get(m)?.box_id.as_deref(),
            Owner::Task(m, t) => self.managers.get(m)?.tasks.get(t)?.box_id.as_deref(),
        }
    }

    /// Opens an owner's box in Boxes, or waits for the demo computer to make it.
    fn open(&mut self, owner: Owner, files: bool) {
        match self.box_of(owner) {
            Some(id) => {
                self.focus = Some((id.to_owned(), Some(files)));
                self.awaiting = None;
            }
            None => self.awaiting = Some(owner),
        }
    }

    /// The demo computer made a box the prototype asked for.
    pub fn placed(&mut self, owner: Owner, id: String) {
        let slot = match owner {
            Owner::Manager(m) => self.managers.get_mut(m).map(|m| &mut m.box_id),
            Owner::Task(m, t) => self.managers.get_mut(m).and_then(|m| m.tasks.get_mut(t)).map(|t| &mut t.box_id),
        };
        let Some(slot) = slot else { return };
        *slot = Some(id.clone());
        self.made.push(id);
        if self.awaiting == Some(owner) {
            let files = matches!(owner, Owner::Manager(m) if self.screen == Screen::Manager && m == self.current
                && self.managers[m].tab == 4);
            self.open(owner, files);
        }
    }

    /// What a prototype box's agent terminal opens on: the manager's watch, or a worker's task.
    pub fn terminal_intro(&self, box_id: &str) -> Option<String> {
        const HEAD: &str = "\x1b[38;5;183mClaude Code\x1b[m\n";
        let (ok, dot, dim, end) = ("\x1b[36m✓\x1b[m", "\x1b[32m●\x1b[m", "\x1b[2m", "\x1b[m");
        for m in &self.managers {
            let dir = m.repo.as_deref().and_then(|r| r.split('/').nth(1)).unwrap_or("workspace");
            if m.box_id.as_deref() == Some(box_id) {
                let mut lines = vec![format!("{dim}~/{dir}{end}\n")];
                match &m.repo {
                    None => lines.push(format!("  {dot} {} is waiting for a repository to watch.", m.name)),
                    Some(repo) => {
                        lines.push(format!("  {dot} Managing {repo}"));
                        lines.push(format!("    {ok} Cloned {repo}"));
                        if m.report.is_some() {
                            lines.push(format!("    {ok} Wrote the first report"));
                        } else {
                            lines.push("    … Assessing the repository".into());
                        }
                        for t in &m.tasks {
                            lines.push(format!("    {ok} Started {} for “{}”", t.box_name, t.title));
                        }
                        lines.push(String::new());
                        lines.push("  Ask me to run a job, or what any worker is doing.".into());
                    }
                }
                return Some(format!("{HEAD}{}", lines.join("\n")));
            }
            if let Some(t) = m.tasks.iter().find(|t| t.box_id.as_deref() == Some(box_id)) {
                let what = if t.link.is_empty() { t.title.clone() } else { format!("{} · {}", t.title, t.link) };
                let mut lines = vec![
                    format!("{dim}~/{dir} · started by {}{end}\n", m.name),
                    format!("  {dot} {what}"),
                    format!("    {ok} Checked out main"),
                ];
                lines.push(match t.state {
                    TaskState::Waiting => "    … Waiting for you to approve GitHub access".into(),
                    TaskState::Denied => "    ✗ GitHub access denied: skipped the label changes".into(),
                    TaskState::Working => "    … Working".into(),
                    TaskState::Done => format!("    {ok} Done. Reported back to {}", m.name),
                });
                return Some(format!("{HEAD}{}", lines.join("\n")));
            }
        }
        None
    }

    pub fn approval(&self, id: &str) -> Option<&Approval> {
        self.approvals.iter().find(|a| a.id == id)
    }

    /// Runs one request from the script. Returns false for one that doesn't apply now.
    pub fn apply(&mut self, op: Op, now: f64) -> bool {
        self.now = now;
        match op {
            Op::Nav { screen } => {
                if screen == Screen::Setup && self.setup.is_none() {
                    return false;
                }
                if screen == Screen::Manager && self.manager().is_none() {
                    return false;
                }
                self.screen = screen;
            }
            Op::Begin { with_repo } => {
                self.setup = Some(Setup {
                    step: if with_repo { 0 } else { 1 },
                    with_repo,
                    job: 0,
                    schedule: 0,
                    github: Need::Missing,
                    grant: None,
                });
                self.repo = TextEdit::default();
                self.name = TextEdit::default();
                self.screen = Screen::Setup;
            }
            Op::Next {} => {
                if !self.can_continue() {
                    return false;
                }
                let Some(setup) = &mut self.setup else { return false };
                setup.step = (setup.step + 1).min(3);
            }
            Op::Back {} => {
                let Some(setup) = &mut self.setup else { return false };
                let first = if setup.with_repo { 0 } else { 1 };
                if setup.step <= first {
                    return false;
                }
                setup.step -= 1;
            }
            Op::CancelSetup {} => {
                self.setup = None;
                self.screen = if self.manager().is_some() { Screen::Manager } else { Screen::Home };
            }
            Op::SkipRepo {} => {
                let Some(setup) = &mut self.setup else { return false };
                setup.with_repo = false;
                setup.step = 1;
                self.repo = TextEdit::default();
            }
            Op::PickRecent { repo } => self.repo = TextEdit::new(&repo),
            Op::PickJob { index } => {
                let Some(setup) = &mut self.setup else { return false };
                setup.job = index.min(JOB_COUNT - 1);
            }
            Op::PickSchedule { index } => {
                let Some(setup) = &mut self.setup else { return false };
                setup.schedule = index.min(SCHEDULE_COUNT - 1);
            }
            Op::DecideLater {} => {
                let Some(setup) = &mut self.setup else { return false };
                if setup.github == Need::Missing {
                    setup.github = Need::Later;
                }
                setup.step = 3;
            }
            Op::AddCredential {} => {
                self.token = TextEdit::default().secure();
                let grant = self.setup.as_ref().and_then(|s| s.grant.clone());
                self.sheet = Some(Sheet::Credential(CredentialDraft {
                    source: 0,
                    scopes: [true, true, false],
                    duration: grant.as_ref().map_or(3, |g| g.duration),
                    share: grant.as_ref().is_none_or(|g| g.share),
                }));
            }
            Op::SetSource { index } => {
                let Some(Sheet::Credential(d)) = &mut self.sheet else { return false };
                d.source = index.min(2);
            }
            Op::ToggleScope { index } => {
                let Some(Sheet::Credential(d)) = &mut self.sheet else { return false };
                // Reading the repo is what every job needs; it can't be turned off.
                if index == 0 {
                    return false;
                }
                let Some(on) = d.scopes.get_mut(index as usize) else { return false };
                *on = !*on;
            }
            Op::SetDuration { index } => {
                let index = index.min(DURATION_HOURS.len() as u8 - 1);
                match &mut self.sheet {
                    Some(Sheet::Credential(d)) => d.duration = index,
                    Some(Sheet::Approval(id)) => {
                        let id = id.clone();
                        let Some(a) = self.approvals.iter_mut().find(|a| a.id == id) else { return false };
                        a.duration = index;
                    }
                    None => return false,
                }
            }
            Op::ToggleShare {} => match &mut self.sheet {
                Some(Sheet::Credential(d)) => d.share = !d.share,
                Some(Sheet::Approval(id)) => {
                    let id = id.clone();
                    let Some(a) = self.approvals.iter_mut().find(|a| a.id == id) else { return false };
                    if a.delegated {
                        return false;
                    }
                    a.share = !a.share;
                }
                None => return false,
            },
            Op::SaveCredential {} => {
                let Some(Sheet::Credential(d)) = &self.sheet else { return false };
                if !self.credential_ready() {
                    return false;
                }
                let d = d.clone();
                let credential = match d.source {
                    0 => {
                        let route = self.github_route(&d);
                        self.credentials.retain(|c| c.name != PASTED);
                        self.credentials.insert(
                            0,
                            Credential {
                                name: PASTED.into(),
                                source: Source::Pasted,
                                added: None,
                                route,
                                expires_in_hours: Some(DURATION_HOURS[d.duration as usize]),
                                used_by: Vec::new(),
                            },
                        );
                        PASTED
                    }
                    1 => PERSONAL,
                    _ => SERVER,
                };
                self.token = TextEdit::default().secure();
                if let Some(setup) = &mut self.setup {
                    setup.github = Need::Ready;
                    setup.grant = Some(Grant { credential: credential.into(), duration: d.duration, share: d.share });
                }
                self.sheet = None;
            }
            Op::CloseSheet {} => self.sheet = None,
            Op::Explain {} => {
                if self.screen != Screen::Explainer {
                    self.explained_from = self.screen;
                }
                self.sheet = None;
                self.screen = Screen::Explainer;
            }
            Op::StartManager {} => {
                let Some(setup) = self.setup.take() else { return false };
                self.start_manager(setup, now);
            }
            Op::SetTab { tab } => {
                let current = self.current;
                let Some(m) = self.manager_mut() else { return false };
                m.tab = tab.min(4);
                let tab = m.tab;
                if tab >= 3 {
                    self.open(Owner::Manager(current), tab == 4);
                }
            }
            Op::OpenTask { manager, index } => {
                let owner = (manager as usize, index as usize);
                if self.managers.get(owner.0).and_then(|m| m.tasks.get(owner.1)).is_none() {
                    return false;
                }
                self.current = owner.0;
                self.open(Owner::Task(owner.0, owner.1), false);
                self.screen = Screen::Boxes;
                self.opened_task = Some(owner);
            }
            Op::OpenManagerBox {} => {
                if self.manager().is_none() {
                    return false;
                }
                self.open(Owner::Manager(self.current), false);
                self.screen = Screen::Boxes;
                self.opened_task = None;
            }
            Op::OpenManager { index } => {
                if index as usize >= self.managers.len() {
                    return false;
                }
                self.current = index as usize;
                self.screen = Screen::Manager;
                if self.managers[self.current].tab >= 3 {
                    self.managers[self.current].tab = 0;
                }
            }
            Op::SelectBox { id } => {
                self.focus = Some((id, Some(false)));
                self.awaiting = None;
                self.screen = Screen::Boxes;
                self.opened_task = None;
            }
            Op::BoxFiles {} | Op::BoxInspector {} | Op::BoxDesktop {} | Op::BoxPrimary {} => {}
            Op::AddRepo {} => {
                let Some(slug) = self.slug() else { return false };
                let Some(m) = self.manager_mut() else { return false };
                if m.repo.is_some() {
                    return false;
                }
                m.repo = Some(slug);
                m.tab = 0;
                m.assessment = Some(Assessment { step: 0, step_started: now, waiting: false, limited: false });
                m.activity.insert(0, (now, Activity::RepoAdded));
            }
            Op::Review { id } => {
                if self.approval(&id).is_none() {
                    return false;
                }
                self.sheet = Some(Sheet::Approval(id));
            }
            Op::Approve {} | Op::Deny {} => {
                let Some(Sheet::Approval(id)) = &self.sheet else { return false };
                let id = id.clone();
                let approve = matches!(op, Op::Approve {});
                self.answer(&id, approve, now);
                self.sheet = None;
            }
            Op::MakeJob { index } => {
                let Some(m) = self.manager_mut() else { return false };
                if index as usize >= SUGGESTION_COUNT {
                    return false;
                }
                let job = Job::Suggested { index };
                if m.jobs.contains(&job) {
                    return false;
                }
                m.jobs.push(job);
                m.activity.insert(0, (now, Activity::JobAdded { index }));
            }
            Op::Classic {} => self.classic = true,
            Op::Restart {} => {
                let mut discard = std::mem::take(&mut self.made);
                discard.append(&mut self.discard);
                *self = Prototype { now, seen: self.seen.take(), discard, ..Prototype::default() }
            }
        }
        true
    }

    pub fn credential_ready(&self) -> bool {
        match &self.sheet {
            Some(Sheet::Credential(d)) => d.source != 0 || self.token.text.trim().len() >= 8,
            _ => false,
        }
    }

    /// The route a pasted GitHub token is held to, from the scopes ticked.
    pub fn github_route(&self, d: &CredentialDraft) -> String {
        let repo = self.slug().unwrap_or_else(|| "acme/terraform-provider-acme".into());
        let mut methods = vec!["GET"];
        if d.scopes[1] || d.scopes[2] {
            methods.extend(["POST", "PATCH"]);
        }
        format!("{} api.github.com/repos/{repo}/**", methods.join(", "))
    }

    fn start_manager(&mut self, setup: Setup, now: f64) {
        let repo = if setup.with_repo { self.slug() } else { None };
        let name = self.manager_name();
        let jobs =
            if repo.is_some() { vec![Job::Picked { job: setup.job, schedule: setup.schedule }] } else { Vec::new() };
        let assessment =
            repo.as_ref().map(|_| Assessment { step: 0, step_started: now, waiting: false, limited: false });
        let index = self.managers.len();
        let prompt = match &repo {
            Some(repo) => format!("You manage {repo}. Run its jobs, and start a worker box for each piece of work."),
            None => "You are a manager. Wait for a repository to watch.".to_owned(),
        };
        self.wanted.push(Wanted { owner: Owner::Manager(index), title: name.clone(), prompt, repo: repo.clone() });
        self.managers.push(Manager {
            name,
            repo,
            tab: 0,
            jobs,
            assessment,
            report: None,
            github: setup.grant.filter(|_| setup.github == Need::Ready),
            tasks: Vec::new(),
            activity: vec![(now, Activity::Created)],
            events: 0,
            box_id: None,
        });
        self.current = index;
        self.screen = Screen::Manager;
    }

    fn answer(&mut self, id: &str, approve: bool, now: f64) {
        let Some(index) = self.approvals.iter().position(|a| a.id == id) else { return };
        let a = self.approvals.remove(index);
        let owner = match a.requester {
            Requester::Assessment(m) | Requester::Worker(m, _) => m,
        };
        let Some(m) = self.managers.get_mut(owner) else { return };
        m.activity
            .insert(0, (now, Activity::Answered { approved: approve, box_name: a.box_name.clone(), access: a.access }));
        match a.requester {
            Requester::Assessment(_) => {
                if approve {
                    m.github = Some(Grant { credential: a.credential.clone(), duration: a.duration, share: a.share });
                }
                if let Some(assessment) = &mut m.assessment {
                    assessment.waiting = false;
                    assessment.step_started = now;
                    if !approve {
                        assessment.limited = true;
                        assessment.step = 3;
                    }
                }
            }
            Requester::Worker(_, task) => {
                if let Some(t) = m.tasks.get_mut(task) {
                    t.since = now;
                    t.state = if approve { TaskState::Working } else { TaskState::Denied };
                }
            }
        }
    }

    /// Follows the classic selection: a box chosen with the chooser, the palette or the arrow keys
    /// opens in Boxes. The selection the inventory restores on load is only noted.
    pub fn follow(&mut self, selected: Option<String>, loaded: bool) -> bool {
        if !loaded {
            return false;
        }
        let Some(seen) = &self.seen else {
            self.seen = Some(selected);
            return false;
        };
        if *seen == selected {
            return false;
        }
        self.seen = Some(selected.clone());
        self.awaiting = None;
        let live = self.screen == Screen::Manager && self.manager().is_some_and(|m| m.tab >= 3);
        self.opened_task = None;
        if selected.is_some() && self.screen != Screen::Boxes && !live && !self.classic {
            self.screen = Screen::Boxes;
        }
        true
    }

    /// When the prototype next needs a frame.
    pub fn next_wake(&self) -> Option<f64> {
        self.managers.iter().filter_map(|m| self.wake_for(m)).reduce(f64::min)
    }

    fn wake_for(&self, m: &Manager) -> Option<f64> {
        if m.assessment.as_ref().is_some_and(|a| !a.waiting) {
            return Some(self.now + 0.2);
        }
        let report = m.report.as_ref()?.at;
        (m.events < EVENTS.len()).then(|| report + EVENTS[m.events].0).or_else(|| {
            m.tasks.iter().filter(|t| t.state == TaskState::Working).map(|t| t.since + WORK_SECONDS).reduce(f64::min)
        })
    }

    /// Runs the fake clock. True when anything the view shows changed.
    pub fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        let mut changed = false;
        for i in 0..self.managers.len() {
            changed |= self.tick_manager(i, now);
        }
        changed
    }

    fn tick_manager(&mut self, index: usize, now: f64) -> bool {
        let m = &mut self.managers[index];
        let mut changed = false;
        let mut ask = None;
        if let Some(a) = &mut m.assessment {
            changed = true;
            while !a.waiting && a.step < STEP_COUNT && now - a.step_started >= STEP_SECONDS {
                a.step += 1;
                a.step_started += STEP_SECONDS;
                if a.step == 1 && m.github.is_none() && !a.limited {
                    a.waiting = true;
                    ask = Some(a.step_started);
                }
            }
            if a.step >= STEP_COUNT {
                let limited = a.limited;
                m.assessment = None;
                m.report = Some(Report { at: now, limited });
                m.tab = 1;
                m.activity.insert(0, (now, Activity::ReportReady));
            }
        }
        if let Some(at) = ask {
            let box_name = m.name.clone();
            self.approvals.push(Approval {
                id: format!("assess-{index}"),
                requester: Requester::Assessment(index),
                box_name,
                reason: "Read open pull requests and issues to write the first assessment.".into(),
                access: Access::ReadRepo,
                credential: PERSONAL.into(),
                asked_at: at,
                duration: 1,
                share: false,
                delegated: false,
            });
        }
        let m = &mut self.managers[index];
        if let Some(report) = &m.report
            && m.repo.is_some()
            && !report.limited
        {
            let at = report.at;
            while m.events < EVENTS.len() && now >= at + EVENTS[m.events].0 {
                let event = EVENTS[m.events].1;
                m.events += 1;
                changed = true;
                let (title, box_name, link) = match event {
                    Event::Worker { title, box_name, link } => (title, box_name, link),
                    Event::Ask { title, box_name } => (title, box_name, ""),
                };
                let task = m.tasks.len();
                let ask = matches!(event, Event::Ask { .. });
                m.tasks.push(Task {
                    title: title.into(),
                    box_name: box_name.into(),
                    box_id: None,
                    link: link.into(),
                    state: if ask { TaskState::Waiting } else { TaskState::Working },
                    since: now,
                });
                m.activity.insert(0, (now, Activity::Started { box_name: box_name.into(), title: title.into() }));
                let prompt = if link.is_empty() { title.to_owned() } else { format!("{title} ({link})") };
                self.wanted.push(Wanted {
                    owner: Owner::Task(index, task),
                    title: title.into(),
                    prompt: format!("{prompt}. You were started by {}.", m.name),
                    repo: m.repo.clone(),
                });
                if ask {
                    self.approvals.push(Approval {
                        id: format!("label-sync-{index}"),
                        requester: Requester::Worker(index, task),
                        box_name: box_name.into(),
                        reason: "Recolour 9 labels so “bug” and “panic” match, as the first report suggested.".into(),
                        access: Access::EditLabels,
                        credential: m.github.as_ref().map(|g| g.credential.clone()).unwrap_or_default(),
                        asked_at: now,
                        duration: 0,
                        share: false,
                        delegated: true,
                    });
                }
            }
        }
        for t in m.tasks.iter_mut().filter(|t| t.state == TaskState::Working && now >= t.since + WORK_SECONDS) {
            t.state = TaskState::Done;
            t.since = now;
            m.activity.insert(0, (now, Activity::Finished { box_name: t.box_name.clone(), title: t.title.clone() }));
            changed = true;
        }
        changed
    }
}

/// How long a fake worker works.
pub const WORK_SECONDS: f64 = 14.0;

#[derive(Clone, Copy)]
enum Event {
    Worker {
        title: &'static str,
        box_name: &'static str,
        link: &'static str,
    },
    /// A worker that asks for GitHub access its manager can share before it starts.
    Ask {
        title: &'static str,
        box_name: &'static str,
    },
}

/// What happens after the first report, in seconds after it. Each worker gets a demo box of its
/// own, under its manager's, so "Open box" lands on a real workspace.
const EVENTS: [(f64, Event); 3] = [
    (4.0, Event::Worker { title: "Triage 4 new issues", box_name: "worker-triage", link: "Issue #1193" }),
    (7.0, Event::Worker { title: "Rebase #1174 on main", box_name: "worker-rebase", link: "PR #1174" }),
    (11.0, Event::Ask { title: "Sync label colours", box_name: "worker-label-sync" }),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn run(p: &mut Prototype, ops: impl IntoIterator<Item = Op>) {
        for op in ops {
            assert!(p.apply(op.clone(), p.now), "{op:?} refused");
        }
    }

    fn setup_with_repo(p: &mut Prototype) {
        run(p, [Op::Begin { with_repo: true }]);
        assert!(!p.can_continue(), "Continue needs a repository");
        p.repo = TextEdit::new("https://github.com/acme/terraform-provider-acme.git");
        run(p, [Op::Next {}, Op::PickJob { index: 0 }, Op::Next {}]);
    }

    #[test]
    fn repo_slugs_and_names() {
        assert_eq!(repo_slug("acme/web").as_deref(), Some("acme/web"));
        assert_eq!(repo_slug("git@github.com:acme/web.git").as_deref(), Some("acme/web"));
        assert_eq!(repo_slug("acme"), None);
        assert_eq!(repo_slug("a/b/c"), None);
        assert_eq!(default_name(Some("acme/terraform-provider-acme")), "terraform-manager");
        assert_eq!(default_name(None), "my-manager");
    }

    #[test]
    fn granting_up_front_runs_the_assessment_straight_through() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        assert!(!p.can_continue(), "GitHub is needed before Continue");
        run(&mut p, [Op::AddCredential {}]);
        assert!(!p.apply(Op::SaveCredential {}, 0.0), "a paste source needs a token");
        p.token = TextEdit::new("github_pat_example");
        run(&mut p, [Op::SaveCredential {}, Op::Next {}, Op::StartManager {}]);
        assert_eq!(p.screen, Screen::Manager);
        assert_eq!(p.credentials[0].name, PASTED);
        assert_eq!(p.manager().unwrap().github.as_ref().map(|g| g.credential.as_str()), Some(PASTED));
        for i in 1..=8 {
            p.tick(i as f64 * STEP_SECONDS);
        }
        let m = p.manager().unwrap();
        assert!(p.approvals.is_empty());
        assert_eq!(m.report.as_ref().map(|r| r.limited), Some(false));
        assert_eq!(m.tab, 1, "the report opens");
    }

    #[test]
    fn deciding_later_asks_during_the_assessment() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::DecideLater {}, Op::StartManager {}]);
        p.tick(STEP_SECONDS);
        assert_eq!(p.approvals.len(), 1);
        p.tick(10.0);
        assert!(p.manager().unwrap().assessment.as_ref().unwrap().waiting, "paused until answered");
        run(&mut p, [Op::Review { id: "assess-0".into() }, Op::SetDuration { index: 2 }, Op::Approve {}]);
        assert!(p.approvals.is_empty() && p.sheet.is_none());
        assert_eq!(p.manager().unwrap().github.as_ref().map(|g| g.duration), Some(2));
        for i in 1..=6 {
            p.tick(10.0 + i as f64 * STEP_SECONDS);
        }
        assert_eq!(p.manager().unwrap().report.as_ref().map(|r| r.limited), Some(false));
    }

    #[test]
    fn denying_skips_the_github_steps() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::DecideLater {}, Op::StartManager {}]);
        p.tick(STEP_SECONDS);
        run(&mut p, [Op::Review { id: "assess-0".into() }, Op::Deny {}]);
        for i in 1..=4 {
            p.tick(STEP_SECONDS + i as f64 * STEP_SECONDS);
        }
        assert_eq!(p.manager().unwrap().report.as_ref().map(|r| r.limited), Some(true));
    }

    #[test]
    fn workers_follow_the_report_and_one_asks_to_share() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::AddCredential {}, Op::SetSource { index: 1 }, Op::SaveCredential {}, Op::Next {}]);
        run(&mut p, [Op::StartManager {}]);
        for i in 1..=7 {
            p.tick(i as f64 * STEP_SECONDS);
        }
        let report = p.manager().unwrap().report.as_ref().unwrap().at;
        p.tick(report + 12.0);
        let m = p.manager().unwrap();
        assert_eq!(m.tasks.len(), 3);
        assert_eq!(m.tasks[2].state, TaskState::Waiting);
        run(&mut p, [Op::Review { id: "label-sync-0".into() }]);
        assert!(!p.apply(Op::ToggleShare {}, p.now), "a delegated grant can't be shared on");
        assert_eq!(p.approvals[0].credential, PERSONAL, "it asks for the credential its manager was given");
        run(&mut p, [Op::Approve {}]);
        p.tick(report + 12.0 + WORK_SECONDS);
        assert!(p.manager().unwrap().tasks.iter().all(|t| t.state == TaskState::Done));
    }

    #[test]
    fn a_denied_worker_ends_without_access() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::AddCredential {}, Op::SetSource { index: 2 }, Op::SaveCredential {}, Op::Next {}]);
        run(&mut p, [Op::StartManager {}]);
        for i in 1..=7 {
            p.tick(i as f64 * STEP_SECONDS);
        }
        let report = p.manager().unwrap().report.as_ref().unwrap().at;
        p.tick(report + 12.0);
        assert_eq!(p.approvals[0].credential, SERVER);
        run(&mut p, [Op::Review { id: "label-sync-0".into() }, Op::Deny {}]);
        let m = p.manager().unwrap();
        assert_eq!(m.tasks[2].state, TaskState::Denied);
        assert!(matches!(m.activity[0].1, Activity::Answered { approved: false, access: Access::EditLabels, .. }));
    }

    #[test]
    fn report_suggestions_become_jobs_once() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::DecideLater {}, Op::StartManager {}, Op::MakeJob { index: 2 }]);
        assert!(!p.apply(Op::MakeJob { index: 2 }, 0.0), "already a job");
        assert!(!p.apply(Op::MakeJob { index: 9 }, 0.0));
        let m = p.manager().unwrap();
        assert_eq!(m.jobs, [Job::Picked { job: 0, schedule: 0 }, Job::Suggested { index: 2 }]);
    }

    #[test]
    fn choosing_a_box_elsewhere_opens_boxes() {
        let mut p = Prototype::default();
        assert!(!p.follow(Some("demo-ui".into()), false), "nothing before the inventory loads");
        assert!(!p.follow(Some("demo-ui".into()), true), "the restored selection is only noted");
        assert_eq!(p.screen, Screen::Home);
        assert!(p.follow(Some("demo-api".into()), true));
        assert_eq!(p.screen, Screen::Boxes);
    }

    #[test]
    fn managers_and_workers_get_demo_boxes_of_their_own() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::AddCredential {}, Op::SetSource { index: 1 }, Op::SaveCredential {}, Op::Next {}]);
        run(&mut p, [Op::StartManager {}]);
        let wanted = std::mem::take(&mut p.wanted);
        assert_eq!(wanted.len(), 1);
        assert_eq!((wanted[0].owner, wanted[0].title.as_str()), (Owner::Manager(0), "terraform-manager"));
        run(&mut p, [Op::SetTab { tab: 4 }]);
        assert_eq!((p.focus.clone(), p.awaiting), (None, Some(Owner::Manager(0))), "it opens once made");
        p.placed(Owner::Manager(0), "box-m".into());
        assert_eq!(p.focus.take(), Some(("box-m".into(), Some(true))), "Files shows the manager's box");
        assert!(!p.apply(Op::OpenTask { manager: 0, index: 0 }, 0.0), "no workers yet");
        for i in 1..=7 {
            p.tick(i as f64 * STEP_SECONDS);
        }
        let report = p.manager().unwrap().report.as_ref().unwrap().at;
        p.tick(report + 8.0);
        let wanted = std::mem::take(&mut p.wanted);
        assert_eq!(wanted.iter().map(|w| w.owner).collect::<Vec<_>>(), [Owner::Task(0, 0), Owner::Task(0, 1)]);
        p.placed(Owner::Task(0, 1), "box-w".into());
        run(&mut p, [Op::OpenTask { manager: 0, index: 1 }]);
        assert_eq!(
            (p.screen, p.focus.take(), p.opened_task),
            (Screen::Boxes, Some(("box-w".into(), Some(false))), Some((0, 1)))
        );
        run(&mut p, [Op::Restart {}]);
        assert_eq!(p.discard, ["box-m", "box-w"], "Start over removes them");
        assert!(p.managers.is_empty());
    }

    #[test]
    fn another_manager_starts_beside_the_first() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::DecideLater {}, Op::StartManager {}, Op::Begin { with_repo: true }]);
        assert!(p.repo.text.is_empty(), "a new manager starts from an empty form");
        p.repo = TextEdit::new("acme/docs");
        run(&mut p, [Op::Next {}, Op::Next {}, Op::DecideLater {}, Op::StartManager {}]);
        assert_eq!(p.managers.len(), 2);
        assert_eq!((p.current, p.manager().unwrap().name.as_str()), (1, "docs-manager"));
        p.tick(STEP_SECONDS);
        assert_eq!(p.approvals.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["assess-0", "assess-1"]);
        run(&mut p, [Op::OpenManager { index: 0 }, Op::Review { id: "assess-1".into() }, Op::Approve {}]);
        assert!(
            p.managers[1].github.is_some() && p.managers[0].github.is_none(),
            "each answer goes to its own manager"
        );
        assert!(!p.apply(Op::OpenManager { index: 2 }, 0.0));
    }

    #[test]
    fn a_manager_without_a_repo_waits_for_one() {
        let mut p = Prototype::default();
        run(&mut p, [Op::Begin { with_repo: false }]);
        assert!(!p.apply(Op::Back {}, 0.0), "the repository step was skipped");
        run(&mut p, [Op::Next {}, Op::Next {}, Op::StartManager {}]);
        let m = p.manager().unwrap();
        assert!(m.repo.is_none() && m.assessment.is_none());
        assert_eq!(m.name, "my-manager");
        assert!(!p.apply(Op::AddRepo {}, 0.0), "needs a repository");
        p.repo = TextEdit::new("acme/web");
        run(&mut p, [Op::AddRepo {}]);
        assert!(p.manager().unwrap().assessment.is_some());
    }
}
