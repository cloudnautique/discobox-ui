//! A working prototype of the onboarding and day-one design (docs/design/onboarding), in demo
//! mode only. Everything here is fake: no request reaches a server. The prototype has its own
//! manager, credentials and approvals, and a clock that plays the first assessment and the
//! workers that follow it. `ui::psycho::prototype` turns this into the script's model, and the
//! script asks for changes with [`Op`].

use rune::TextEdit;
use serde::{Deserialize, Serialize};

/// Seconds each step of the first assessment takes.
pub const STEP_SECONDS: f64 = 1.8;
/// The assessment's steps, in order. Steps 1 and 2 need GitHub.
pub const STEPS: [&str; 6] = [
    "Clone the repository",
    "Read open pull requests",
    "Read open issues",
    "Look at how labels are used",
    "Find what’s going stale",
    "Write the report",
];
pub const DURATIONS: [&str; 4] = ["1 hour", "8 hours", "24 hours", "30 days"];
pub const SCHEDULES: [&str; 3] = ["Every day at 09:00", "Weekdays at 09:00", "Mondays at 09:00"];
pub const JOBS: [&str; 4] = ["Triage new issues", "Keep pull requests moving", "Watch CI on main", "My own job"];
pub const SUGGESTIONS: [(&str, &str, &str); 3] = [
    ("Nudge reviews over 7 days", "Pings the requested reviewers on Mondays and Thursdays.", "Mon, Thu"),
    ("Triage new issues daily", "Labels and asks for repro details.", "Daily · 09:00"),
    ("Clean up stale issues", "Weekly. Proposes closes and asks you first.", "Weekly"),
];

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
    Classic {},
    Restart {},
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    /// The duration chosen for GitHub, and whether workers may use it.
    pub github_duration: u8,
    pub github_share: bool,
}

#[derive(Clone)]
pub struct CredentialDraft {
    pub source: u8,
    pub scopes: [bool; 3],
    pub duration: u8,
    pub share: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Requester {
    /// The manager itself, for the first assessment.
    Assessment,
    /// A worker asking for access its manager shares.
    Worker(usize),
}

#[derive(Clone)]
pub struct Approval {
    pub id: String,
    pub requester: Requester,
    pub box_name: String,
    pub title: String,
    pub reason: String,
    pub scope: String,
    pub route: String,
    pub while_running: String,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskState {
    Working,
    Waiting,
    Done,
}

#[derive(Clone)]
pub struct Task {
    pub title: String,
    pub box_name: String,
    pub link: String,
    pub state: TaskState,
    pub since: f64,
    pub note: String,
}

#[derive(Clone)]
pub struct Job {
    pub title: String,
    pub when: String,
    pub last: String,
}

pub struct Assessment {
    pub step: usize,
    pub step_started: f64,
    pub waiting: bool,
    /// GitHub was denied: the PR and issue steps were skipped.
    pub limited: bool,
}

pub struct Grant {
    pub duration: u8,
    pub share: bool,
}

pub struct Manager {
    pub name: String,
    pub repo: Option<String>,
    pub tab: u8,
    pub jobs: Vec<Job>,
    pub assessment: Option<Assessment>,
    /// When the first report finished, and whether it lacked GitHub.
    pub report: Option<(f64, bool)>,
    pub github: Option<Grant>,
    pub tasks: Vec<Task>,
    pub activity: Vec<(f64, String)>,
    pub made_jobs: [bool; 3],
    /// How many of the scripted worker events have happened.
    pub events: usize,
}

pub struct Credential {
    pub name: String,
    pub source: String,
    pub scope: String,
    pub expiry: String,
}

pub struct Prototype {
    /// Showing the classic app instead.
    pub classic: bool,
    pub screen: Screen,
    /// Where the explainer's Back goes.
    pub explained_from: Screen,
    pub setup: Option<Setup>,
    pub manager: Option<Manager>,
    pub sheet: Option<Sheet>,
    pub approvals: Vec<Approval>,
    pub credentials: Vec<Credential>,
    pub repo: TextEdit,
    pub name: TextEdit,
    pub token: TextEdit,
    pub now: f64,
}

impl Default for Prototype {
    fn default() -> Self {
        Prototype {
            classic: false,
            screen: Screen::Home,
            explained_from: Screen::Home,
            setup: None,
            manager: None,
            sheet: None,
            approvals: Vec::new(),
            credentials: vec![
                Credential {
                    name: "GitHub · personal".into(),
                    source: "Pasted Nov 12".into(),
                    scope: "api.github.com/**".into(),
                    expiry: "No expiry".into(),
                },
                Credential {
                    name: "Terraform Cloud".into(),
                    source: "Server · set by admin".into(),
                    scope: "app.terraform.io/api/v2/**".into(),
                    expiry: "In 6 hours".into(),
                },
            ],
            repo: TextEdit::default(),
            name: TextEdit::default(),
            token: TextEdit::default().secure(),
            now: 0.0,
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
                if screen == Screen::Manager && self.manager.is_none() {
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
                    github_duration: 3,
                    github_share: true,
                });
                if !with_repo {
                    self.repo = TextEdit::default();
                }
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
                self.screen = if self.manager.is_some() { Screen::Manager } else { Screen::Home };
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
                setup.job = index.min(JOBS.len() as u8 - 1);
            }
            Op::PickSchedule { index } => {
                let Some(setup) = &mut self.setup else { return false };
                setup.schedule = index.min(SCHEDULES.len() as u8 - 1);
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
                self.sheet = Some(Sheet::Credential(CredentialDraft {
                    source: 0,
                    scopes: [true, true, false],
                    duration: 3,
                    share: true,
                }));
            }
            Op::SetSource { index } => {
                let Some(Sheet::Credential(d)) = &mut self.sheet else { return false };
                d.source = index.min(2);
            }
            Op::ToggleScope { index } => {
                let Some(Sheet::Credential(d)) = &mut self.sheet else { return false };
                let Some(on) = d.scopes.get_mut(index as usize) else { return false };
                *on = !*on;
            }
            Op::SetDuration { index } => {
                let index = index.min(DURATIONS.len() as u8 - 1);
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
                if d.source == 0 {
                    self.credentials.insert(
                        0,
                        Credential {
                            name: "GitHub · acme".into(),
                            source: "Pasted just now".into(),
                            scope: self.github_scope(&d),
                            expiry: format!("In {}", DURATIONS[d.duration as usize]),
                        },
                    );
                }
                self.token = TextEdit::default().secure();
                if let Some(setup) = &mut self.setup {
                    setup.github = Need::Ready;
                    setup.github_duration = d.duration;
                    setup.github_share = d.share;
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
                let Some(m) = &mut self.manager else { return false };
                m.tab = tab.min(4);
            }
            Op::AddRepo {} => {
                let Some(slug) = self.slug() else { return false };
                let Some(m) = &mut self.manager else { return false };
                if m.repo.is_some() {
                    return false;
                }
                m.repo = Some(slug);
                m.tab = 0;
                m.assessment = Some(Assessment { step: 0, step_started: now, waiting: false, limited: false });
                m.activity.insert(0, (now, "Repository added · first assessment started".into()));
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
                let Some(m) = &mut self.manager else { return false };
                let Some((title, _, when)) = SUGGESTIONS.get(index as usize) else { return false };
                if m.made_jobs[index as usize] {
                    return false;
                }
                m.made_jobs[index as usize] = true;
                if !m.jobs.iter().any(|j| j.title == *title) {
                    m.jobs.push(Job {
                        title: (*title).into(),
                        when: (*when).into(),
                        last: "From the first report · not run yet".into(),
                    });
                }
                m.activity.insert(0, (now, format!("Added job “{title}”")));
            }
            Op::Classic {} => self.classic = true,
            Op::Restart {} => *self = Prototype { now, ..Prototype::default() },
        }
        true
    }

    pub fn credential_ready(&self) -> bool {
        match &self.sheet {
            Some(Sheet::Credential(d)) => d.source != 0 || self.token.text.trim().len() >= 8,
            _ => false,
        }
    }

    fn github_scope(&self, d: &CredentialDraft) -> String {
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
        let mut jobs = Vec::new();
        if repo.is_some() {
            jobs.push(Job {
                title: JOBS[setup.job as usize].into(),
                when: SCHEDULES[setup.schedule as usize].replace(" at ", " · "),
                last: "Starts after the first assessment".into(),
            });
        }
        let github = (setup.github == Need::Ready)
            .then_some(Grant { duration: setup.github_duration, share: setup.github_share });
        let assessment =
            repo.as_ref().map(|_| Assessment { step: 0, step_started: now, waiting: false, limited: false });
        self.manager = Some(Manager {
            name,
            repo,
            tab: 0,
            jobs,
            assessment,
            report: None,
            github,
            tasks: Vec::new(),
            activity: vec![(now, "Manager created".into())],
            made_jobs: [false; 3],
            events: 0,
        });
        self.screen = Screen::Manager;
    }

    fn answer(&mut self, id: &str, approve: bool, now: f64) {
        let Some(index) = self.approvals.iter().position(|a| a.id == id) else { return };
        let a = self.approvals.remove(index);
        let Some(m) = &mut self.manager else { return };
        let verb = if approve { "Approved" } else { "Denied" };
        m.activity.insert(0, (now, format!("{verb}: {} · {}", a.box_name, a.scope)));
        match a.requester {
            Requester::Assessment => {
                if approve {
                    m.github = Some(Grant { duration: a.duration, share: a.share });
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
            Requester::Worker(task) => {
                if let Some(t) = m.tasks.get_mut(task) {
                    t.since = now;
                    if approve {
                        t.state = TaskState::Working;
                        t.note = String::new();
                    } else {
                        t.state = TaskState::Done;
                        t.note = "skipped: access denied".into();
                    }
                }
            }
        }
    }

    /// When the prototype next needs a frame.
    pub fn next_wake(&self) -> Option<f64> {
        let m = self.manager.as_ref()?;
        if m.assessment.as_ref().is_some_and(|a| !a.waiting) {
            return Some(self.now + 0.2);
        }
        let report = m.report?.0;
        (m.events < EVENTS.len()).then(|| report + EVENTS[m.events].0).or_else(|| {
            m.tasks.iter().filter(|t| t.state == TaskState::Working).map(|t| t.since + WORK_SECONDS).reduce(f64::min)
        })
    }

    /// Runs the fake clock. True when anything the view shows changed.
    pub fn tick(&mut self, now: f64) -> bool {
        self.now = now;
        let Some(m) = &mut self.manager else { return false };
        let mut changed = false;
        let mut ask = None;
        if let Some(a) = &mut m.assessment {
            changed = true;
            while !a.waiting && a.step < STEPS.len() && now - a.step_started >= STEP_SECONDS {
                a.step += 1;
                a.step_started += STEP_SECONDS;
                if a.step == 1 && m.github.is_none() && !a.limited {
                    a.waiting = true;
                    ask = Some(a.step_started);
                }
            }
            if a.step >= STEPS.len() {
                let limited = a.limited;
                m.assessment = None;
                m.report = Some((now, limited));
                m.tab = 1;
                m.activity.insert(0, (now, "First report ready".into()));
                for job in &mut m.jobs {
                    job.last = "Next run tomorrow · 09:00".into();
                }
            }
        }
        if let (Some(at), Some(repo)) = (ask, m.repo.clone()) {
            self.approvals.push(Approval {
                id: "assess-github".into(),
                requester: Requester::Assessment,
                box_name: m.name.clone(),
                title: format!("{} wants to use GitHub", m.name),
                reason: "Read open pull requests and issues to write the first assessment.".into(),
                scope: format!("Read code, pull requests and issues on {repo}"),
                route: format!("GET  api.github.com/repos/{repo}/**"),
                while_running: "while running “Assess the repo”".into(),
                asked_at: at,
                duration: 1,
                share: false,
                delegated: false,
            });
        }
        let Some(m) = &mut self.manager else { return changed };
        if let Some((report, limited)) = m.report
            && m.repo.is_some()
            && !limited
        {
            while m.events < EVENTS.len() && now >= report + EVENTS[m.events].0 {
                let event = EVENTS[m.events].1;
                m.events += 1;
                changed = true;
                let repo = m.repo.clone().unwrap_or_default();
                match event {
                    Event::Worker { title, box_name, link } => {
                        m.tasks.push(Task {
                            title: title.into(),
                            box_name: box_name.into(),
                            link: link.into(),
                            state: TaskState::Working,
                            since: now,
                            note: String::new(),
                        });
                        m.activity.insert(0, (now, format!("Started {box_name}: {title}")));
                    }
                    Event::Ask => {
                        let task = m.tasks.len();
                        m.tasks.push(Task {
                            title: "Sync label colours".into(),
                            box_name: "worker-label-sync".into(),
                            link: String::new(),
                            state: TaskState::Waiting,
                            since: now,
                            note: "needs approval".into(),
                        });
                        self.approvals.push(Approval {
                            id: "label-sync".into(),
                            requester: Requester::Worker(task),
                            box_name: "worker-label-sync".into(),
                            title: format!("worker-label-sync wants GitHub access from {}", m.name),
                            reason: "Recolour 9 labels so “bug” and “panic” match, as the first report suggested."
                                .into(),
                            scope: format!("Edit labels on {repo}"),
                            route: format!("PATCH  api.github.com/repos/{repo}/labels/**"),
                            while_running: format!("started by {}", m.name),
                            asked_at: now,
                            duration: 0,
                            share: false,
                            delegated: true,
                        });
                    }
                }
            }
        }
        let Some(m) = &mut self.manager else { return changed };
        for t in m.tasks.iter_mut().filter(|t| t.state == TaskState::Working && now >= t.since + WORK_SECONDS) {
            t.state = TaskState::Done;
            t.since = now;
            m.activity.insert(0, (now, format!("Finished {}: {}", t.box_name, t.title)));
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
    /// A worker asks for GitHub access its manager can share.
    Ask,
}

/// What happens after the first report, in seconds after it.
const EVENTS: [(f64, Event); 3] = [
    (4.0, Event::Worker { title: "Triage 4 new issues", box_name: "worker-triage", link: "Issue #1193" }),
    (7.0, Event::Worker { title: "Rebase #1174 on main", box_name: "worker-rebase", link: "PR #1174" }),
    (11.0, Event::Ask),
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
        assert_eq!(p.credentials[0].name, "GitHub · acme");
        for i in 1..=8 {
            p.tick(i as f64 * STEP_SECONDS);
        }
        let m = p.manager.as_ref().unwrap();
        assert!(p.approvals.is_empty());
        assert_eq!(m.report.map(|r| r.1), Some(false));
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
        assert!(p.manager.as_ref().unwrap().assessment.as_ref().unwrap().waiting, "paused until answered");
        run(&mut p, [Op::Review { id: "assess-github".into() }, Op::SetDuration { index: 2 }, Op::Approve {}]);
        assert!(p.approvals.is_empty() && p.sheet.is_none());
        assert_eq!(p.manager.as_ref().unwrap().github.as_ref().map(|g| g.duration), Some(2));
        for i in 1..=6 {
            p.tick(10.0 + i as f64 * STEP_SECONDS);
        }
        assert_eq!(p.manager.as_ref().unwrap().report.map(|r| r.1), Some(false));
    }

    #[test]
    fn denying_skips_the_github_steps() {
        let mut p = Prototype::default();
        setup_with_repo(&mut p);
        run(&mut p, [Op::DecideLater {}, Op::StartManager {}]);
        p.tick(STEP_SECONDS);
        run(&mut p, [Op::Review { id: "assess-github".into() }, Op::Deny {}]);
        for i in 1..=4 {
            p.tick(STEP_SECONDS + i as f64 * STEP_SECONDS);
        }
        assert_eq!(p.manager.as_ref().unwrap().report.map(|r| r.1), Some(true));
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
        let report = p.manager.as_ref().unwrap().report.unwrap().0;
        p.tick(report + 12.0);
        let m = p.manager.as_ref().unwrap();
        assert_eq!(m.tasks.len(), 3);
        assert_eq!(m.tasks[2].state, TaskState::Waiting);
        run(&mut p, [Op::Review { id: "label-sync".into() }]);
        assert!(!p.apply(Op::ToggleShare {}, p.now), "a delegated grant can't be shared on");
        run(&mut p, [Op::Approve {}]);
        p.tick(report + 12.0 + WORK_SECONDS);
        assert!(p.manager.as_ref().unwrap().tasks.iter().all(|t| t.state == TaskState::Done));
    }

    #[test]
    fn a_manager_without_a_repo_waits_for_one() {
        let mut p = Prototype::default();
        run(&mut p, [Op::Begin { with_repo: false }]);
        assert!(!p.apply(Op::Back {}, 0.0), "the repository step was skipped");
        run(&mut p, [Op::Next {}, Op::Next {}, Op::StartManager {}]);
        let m = p.manager.as_ref().unwrap();
        assert!(m.repo.is_none() && m.assessment.is_none());
        assert_eq!(m.name, "my-manager");
        assert!(!p.apply(Op::AddRepo {}, 0.0), "needs a repository");
        p.repo = TextEdit::new("acme/web");
        run(&mut p, [Op::AddRepo {}]);
        assert!(p.manager.as_ref().unwrap().assessment.is_some());
    }
}
