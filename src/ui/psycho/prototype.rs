//! The onboarding prototype (`app::prototype`), drawn full-window by `psycho/prototype/`. Rust
//! works out every label from the prototype's state; the script lays it out and asks for
//! changes with `Action::Proto`. Text fields are Rust host nodes (`protoField`), bound to the
//! prototype's `TextEdit`s.

use crate::app::State;
use crate::app::prototype::{self as proto, Field, Need, Op, Prototype, Requester, STEPS, Screen, Sheet, TaskState};
use crate::theme::Palette;
use rune::{El, TextEdit};
use serde::Serialize;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SideItem {
    pub title: String,
    pub sub: String,
    /// `attention`, `working`, `idle` or `done`.
    pub light: String,
    /// An approval to review when pressed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub review: Option<String>,
    pub selected: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub label: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SetupModel {
    /// 0 Repository, 1 Job, 2 Credentials, 3 Review & start.
    pub step: u8,
    pub with_repo: bool,
    pub can_continue: bool,
    /// What the repository lookup says: `Found · acme/web`, or why not.
    pub lookup: String,
    pub found: bool,
    pub name: String,
    pub initials: String,
    pub job: u8,
    pub schedule: u8,
    /// `missing`, `ready` or `later`.
    pub github: String,
    pub github_scope: String,
    pub done: Vec<String>,
    pub summary: Vec<Row>,
    pub review: Vec<Row>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct StepModel {
    pub title: String,
    /// `done`, `now`, `waiting`, `skipped` or `next`.
    pub state: String,
    pub detail: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AssessmentModel {
    pub steps: Vec<StepModel>,
    pub left: String,
    pub log: Vec<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskModel {
    pub title: String,
    pub sub: String,
    /// `working`, `waiting` or `done`.
    pub state: String,
    pub link: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub review: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Banner {
    pub id: String,
    pub title: String,
    pub body: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerModel {
    pub name: String,
    pub initials: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repo: Option<String>,
    pub subtitle: String,
    pub status: String,
    pub status_accent: bool,
    pub tab: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub assessment: Option<AssessmentModel>,
    /// The first report is ready: `Finished 2 min ago`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub report: Option<String>,
    /// The report was written without GitHub.
    pub limited: bool,
    pub jobs: Vec<Row>,
    pub tasks: Vec<TaskModel>,
    pub activity: Vec<Row>,
    pub access: Vec<String>,
    pub made: Vec<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub waiting: Option<Banner>,
    pub shared: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CredentialRow {
    pub tile: String,
    pub name: String,
    pub source: String,
    pub used: String,
    pub scope: String,
    pub expiry: String,
    pub warn: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ApprovalRow {
    pub id: String,
    pub title: String,
    pub sub: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SheetModel {
    Credential {
        manager: String,
        source: u8,
        scopes: Vec<bool>,
        duration: u8,
        share: bool,
        ready: bool,
        checked: String,
        routes: Vec<String>,
    },
    Approval {
        id: String,
        initials: String,
        title: String,
        sub: String,
        reason: String,
        credential: String,
        scope: String,
        route: String,
        duration: u8,
        share: bool,
        delegated: bool,
        means: Vec<String>,
        has: Vec<String>,
        approve: String,
    },
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PrototypeModel {
    pub screen: Screen,
    pub explained_from: Screen,
    pub computer: String,
    pub has_manager: bool,
    pub inbox_count: u32,
    pub needs_you: Vec<SideItem>,
    pub managers: Vec<SideItem>,
    pub working: Vec<SideItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub setup: Option<SetupModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub manager: Option<ManagerModel>,
    pub approvals: Vec<ApprovalRow>,
    pub credentials: Vec<CredentialRow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub sheet: Option<SheetModel>,
    pub durations: Vec<String>,
    pub schedules: Vec<String>,
    /// Changes whenever a text field's text, caret or focus does, so the memoized view redraws.
    pub fields: String,
}

fn ago(now: f64, at: f64) -> String {
    let s = (now - at).max(0.0);
    if s < 10.0 {
        "just now".into()
    } else if s < 60.0 {
        format!("{} s ago", s as u64)
    } else {
        format!("{} min ago", (s / 60.0) as u64)
    }
}

fn initials(name: &str) -> String {
    let mut parts = name.split(['-', '_', ' ']).filter(|p| !p.is_empty());
    let a = parts.next().and_then(|p| p.chars().next());
    let b = parts.next().and_then(|p| p.chars().next());
    [a, b].into_iter().flatten().collect::<String>().to_lowercase()
}

fn fields_rev(p: &Prototype) -> String {
    let mut h = std::hash::DefaultHasher::new();
    for e in [&p.repo, &p.name, &p.token] {
        (e.text.len(), e.anchor, e.focus, e.focused).hash(&mut h);
        e.text.hash(&mut h);
    }
    format!("{:x}", h.finish())
}

fn setup_model(p: &Prototype) -> Option<SetupModel> {
    let setup = p.setup.as_ref()?;
    let slug = p.slug();
    let repo_text = p.repo.text.trim();
    let lookup = match (&slug, repo_text.is_empty()) {
        (_, true) => String::new(),
        (Some(slug), _) => format!("Found · {slug}"),
        (None, _) => "Use owner/repository or a GitHub URL".into(),
    };
    let repo = slug.clone().unwrap_or_else(|| "acme/terraform-provider-acme".into());
    let job = proto::JOBS[setup.job as usize];
    let schedule = proto::SCHEDULES[setup.schedule as usize];
    let github = match setup.github {
        Need::Missing => "missing",
        Need::Ready => "ready",
        Need::Later => "later",
    };
    let duration = proto::DURATIONS[setup.github_duration as usize];
    let credentials = match setup.github {
        Need::Ready => format!(
            "GitHub, for this repo only, for {duration}{}",
            if setup.github_share { " · shared with workers" } else { "" }
        ),
        Need::Later => "None yet. It asks when a job needs access.".into(),
        Need::Missing => String::new(),
    };
    let watches =
        if setup.with_repo { slug.clone().map(|s| format!("{s} · main")) } else { Some("Nothing yet".into()) };
    let jobs_text = if setup.with_repo {
        format!("1. Assess the repo (runs once, now)\n2. {job} · {}", schedule.to_lowercase())
    } else {
        "One-off jobs until it has a repo".into()
    };
    let summary = vec![
        Row { label: "Watches".into(), value: watches.unwrap_or_default(), detail: None },
        Row {
            label: "Jobs".into(),
            value: if setup.step >= 2 { jobs_text.clone() } else { String::new() },
            detail: None,
        },
        Row {
            label: "Credentials".into(),
            value: if setup.step >= 3 { credentials.clone() } else { String::new() },
            detail: None,
        },
    ];
    let mut review = Vec::new();
    review.push(Row {
        label: "Repository".into(),
        value: if setup.with_repo { format!("{repo} · main") } else { "None yet: add one later".into() },
        detail: None,
    });
    review.push(if setup.with_repo {
        Row {
            label: "Jobs".into(),
            value: "Assess the repo, now".into(),
            detail: Some(format!("Then: {job}, {}", schedule.to_lowercase())),
        }
    } else {
        Row {
            label: "Jobs".into(),
            value: "None yet".into(),
            detail: Some("Give it one-off jobs from its page.".into()),
        }
    });
    review.push(Row {
        label: "Agent".into(),
        value: "Claude · Automatic placement".into(),
        detail: Some("Stays running while it has jobs".into()),
    });
    review.push(Row {
        label: "Credentials".into(),
        value: if credentials.is_empty() { "None".into() } else { credentials },
        detail: Some("Anything else, it asks you first.".into()),
    });
    review.push(Row {
        label: "Discobox API".into(),
        value: "On".into(),
        detail: Some("Lets the manager start and stop its own worker boxes.".into()),
    });
    let done = vec![
        if setup.with_repo { slug.clone().unwrap_or_default() } else { "Skipped".into() },
        if setup.with_repo { format!("Assess, then {}", job.to_lowercase()) } else { "One-off jobs".into() },
        match setup.github {
            Need::Ready => "GitHub".into(),
            Need::Later => "When it asks".into(),
            Need::Missing => String::new(),
        },
        String::new(),
    ];
    Some(SetupModel {
        step: setup.step,
        with_repo: setup.with_repo,
        can_continue: p.can_continue(),
        found: slug.is_some(),
        lookup,
        name: p.manager_name(),
        initials: initials(&p.manager_name()),
        job: setup.job,
        schedule: setup.schedule,
        github: github.into(),
        github_scope: format!("GET, POST, PATCH  api.github.com/repos/{repo}/**"),
        done,
        summary,
        review,
    })
}

fn manager_model(p: &Prototype, now: f64) -> Option<ManagerModel> {
    let m = p.manager.as_ref()?;
    let assessment = m.assessment.as_ref().map(|a| {
        let into = ((now - a.step_started) / proto::STEP_SECONDS).clamp(0.0, 0.99);
        let steps = STEPS
            .iter()
            .enumerate()
            .map(|(i, title)| {
                let skipped = a.limited && (i == 1 || i == 2);
                let (state, detail) = if skipped {
                    ("skipped", "Skipped: no GitHub access".to_string())
                } else if i < a.step {
                    ("done", ["412 MB · 14 s", "14 found", "63 found", "27 labels", "21 stale", ""][i].to_string())
                } else if i == a.step && a.waiting {
                    ("waiting", "Waiting for GitHub access".to_string())
                } else if i == a.step {
                    let detail = match i {
                        2 => format!("{} of 63", (into * 63.0) as u32),
                        1 => format!("{} of 14", (into * 14.0) as u32),
                        _ => String::new(),
                    };
                    ("now", detail)
                } else {
                    ("next", String::new())
                };
                StepModel { title: (*title).into(), state: state.into(), detail }
            })
            .collect();
        let remaining = ((STEPS.len() - a.step) as f64 - into) * proto::STEP_SECONDS;
        let left = if a.waiting { "Paused".into() } else { format!("About {} s left", remaining.ceil() as u32) };
        let log = match a.step {
            0 => vec!["› git clone --filter=blob:none …".into(), "› Resolving deltas: 81%".into()],
            1 if a.waiting => vec!["› gh pr list --state open".into(), "› needs GitHub access: asked you".into()],
            1 => vec!["› gh pr list --state open --json number,reviewDecision,updatedAt".into()],
            2 => vec![
                "› gh issue list --state open --limit 100 --json number,labels,updatedAt".into(),
                "› Reading #1190 “Provider panics on empty tags block”…".into(),
            ],
            3 => vec!["› gh label list --json name,description".into(), "› 9 labels unused for a year".into()],
            _ => vec!["› Writing report.md".into()],
        };
        AssessmentModel { steps, left, log }
    });
    let waiting = p.approvals.iter().find(|a| matches!(a.requester, Requester::Worker(_) | Requester::Assessment)).map(|a| {
        Banner {
            id: a.id.clone(),
            title: format!("{} is waiting for you", a.box_name),
            body: if a.delegated {
                format!(
                    "It wants {}’s GitHub access, shared, to {}. Until you answer, that task is paused. The others carry on.",
                    m.name,
                    a.scope.to_lowercase()
                )
            } else {
                "It needs GitHub to read pull requests and issues. The assessment is paused until you answer.".into()
            },
        }
    });
    let status = if m.repo.is_none() {
        "Idle"
    } else if m.assessment.as_ref().is_some_and(|a| a.waiting) {
        "Waiting for you"
    } else if m.assessment.is_some() {
        "Running first job"
    } else {
        "Watching"
    };
    let tasks = m
        .tasks
        .iter()
        .enumerate()
        .rev()
        .map(|(i, t)| {
            let state = match t.state {
                TaskState::Working => "working",
                TaskState::Waiting => "waiting",
                TaskState::Done => "done",
            };
            let when = if t.note.is_empty() { ago(now, t.since) } else { t.note.clone() };
            TaskModel {
                title: t.title.clone(),
                sub: format!("{} · {when}", t.box_name),
                state: state.into(),
                link: t.link.clone(),
                review: p.approvals.iter().find(|a| a.requester == Requester::Worker(i)).map(|a| a.id.clone()),
            }
        })
        .collect();
    let mut access = Vec::new();
    if let Some(g) = &m.github {
        access.push(format!(
            "GitHub · this repo · {}{}",
            proto::DURATIONS[g.duration as usize],
            if g.share { " · shared" } else { "" }
        ));
    }
    let shared_workers =
        m.tasks.iter().filter(|t| t.box_name == "worker-label-sync" && t.state != TaskState::Waiting).count();
    Some(ManagerModel {
        name: m.name.clone(),
        initials: initials(&m.name),
        repo: m.repo.clone(),
        subtitle: match &m.repo {
            Some(r) => format!("Watching {r} · main · Claude"),
            None => "No repository yet · Claude".into(),
        },
        status: status.into(),
        status_accent: status != "Watching" && status != "Idle",
        tab: m.tab,
        assessment,
        report: m.report.map(|(at, _)| format!("Finished {}", ago(now, at))),
        limited: m.report.is_some_and(|r| r.1),
        jobs: m
            .jobs
            .iter()
            .map(|j| Row { label: j.title.clone(), value: j.when.clone(), detail: Some(j.last.clone()) })
            .collect(),
        tasks,
        activity: m
            .activity
            .iter()
            .take(6)
            .map(|(at, what)| Row { label: ago(now, *at), value: what.clone(), detail: None })
            .collect(),
        access,
        made: m.made_jobs.to_vec(),
        waiting,
        shared: if shared_workers > 0 {
            "GitHub labels → worker-label-sync".into()
        } else {
            "Nothing shared yet".into()
        },
    })
}

fn sheet_model(p: &Prototype, now: f64) -> Option<SheetModel> {
    let manager = p.manager.as_ref().map(|m| m.name.clone()).unwrap_or_else(|| p.manager_name());
    match p.sheet.as_ref()? {
        Sheet::Credential(d) => {
            let repo = p.slug().unwrap_or_else(|| "acme/terraform-provider-acme".into());
            let mut routes = vec![format!("GET          api.github.com/repos/{repo}/**")];
            if d.scopes[1] {
                routes.push("POST, PATCH  …/issues/**  …/labels/**".into());
            }
            if d.scopes[2] {
                routes.push(format!("POST         github.com/{repo}.git/**  …/pulls"));
            }
            Some(SheetModel::Credential {
                manager,
                source: d.source,
                scopes: d.scopes.to_vec(),
                duration: d.duration,
                share: d.share,
                ready: p.credential_ready(),
                checked: if d.source == 0 && p.token.text.trim().len() >= 8 {
                    "Checked · acme".into()
                } else {
                    String::new()
                },
                routes,
            })
        }
        Sheet::Approval(id) => {
            let a = p.approval(id)?;
            let duration = proto::DURATIONS[a.duration as usize];
            let mut means = vec![format!("{} can {}, for {duration}.", a.box_name, lower_first(&a.scope))];
            means.push(if a.delegated {
                format!("It’s {manager}’s access, passed on. It can never be more than {manager} has.")
            } else {
                "It can’t push code, read other repos, or see your token.".into()
            });
            means.push("Deny, and it carries on without it and tells you what it skipped.".into());
            let has = match (&p.manager, a.delegated) {
                (Some(m), true) => vec![format!("{} holds GitHub · shared with its workers", m.name)],
                (Some(m), false) if m.github.is_some() => vec!["GitHub read".into()],
                _ => vec!["Nothing yet".into()],
            };
            Some(SheetModel::Approval {
                id: a.id.clone(),
                initials: initials(&a.box_name),
                title: a.title.clone(),
                sub: format!("It asked {}, {}.", ago(now, a.asked_at), a.while_running),
                reason: a.reason.clone(),
                credential: if a.delegated {
                    format!("GitHub · from {manager}")
                } else {
                    p.credentials.first().map(|c| c.name.clone()).unwrap_or_else(|| "GitHub · personal".into())
                },
                scope: a.scope.clone(),
                route: a.route.clone(),
                duration: a.duration,
                share: a.share,
                delegated: a.delegated,
                means,
                has,
                approve: format!("Approve for {duration}"),
            })
        }
    }
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_lowercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

pub fn model(s: &State, p: &Prototype) -> PrototypeModel {
    let now = s.now;
    let manager = manager_model(p, now);
    let needs_you: Vec<SideItem> = p
        .approvals
        .iter()
        .map(|a| SideItem {
            title: if a.delegated { "Approve GitHub sharing".into() } else { "Approve GitHub access".into() },
            sub: format!("{} · {}", a.box_name, ago(now, a.asked_at)),
            light: "attention".into(),
            review: Some(a.id.clone()),
            selected: false,
        })
        .collect();
    let managers = p
        .manager
        .iter()
        .map(|m| SideItem {
            title: m.name.clone(),
            sub: m.repo.clone().unwrap_or_else(|| "No repository yet".into()),
            light: if m.repo.is_none() { "idle" } else { "working" }.into(),
            review: None,
            selected: p.screen == Screen::Manager,
        })
        .collect();
    let working = p
        .manager
        .iter()
        .flat_map(|m| m.tasks.iter())
        .filter(|t| t.state != TaskState::Done)
        .map(|t| SideItem {
            title: t.title.clone(),
            sub: format!(
                "{} · {}",
                t.box_name,
                if t.state == TaskState::Waiting { "waiting".into() } else { ago(now, t.since) }
            ),
            light: if t.state == TaskState::Waiting { "attention" } else { "working" }.into(),
            review: None,
            selected: false,
        })
        .collect();
    let used_by = p.manager.as_ref().map(|m| m.name.clone()).unwrap_or_default();
    let credentials = p
        .credentials
        .iter()
        .map(|c| CredentialRow {
            tile: if c.name.starts_with("GitHub") { "GH".into() } else { "TF".into() },
            name: c.name.clone(),
            source: c.source.clone(),
            used: if c.source == "Pasted just now" && !used_by.is_empty() {
                format!("{used_by} and the workers it starts")
            } else if c.name.starts_with("Terraform") {
                "infra-live-box".into()
            } else {
                "Not in use".into()
            },
            scope: c.scope.clone(),
            expiry: c.expiry.clone(),
            warn: c.expiry.contains("hours"),
        })
        .collect();
    PrototypeModel {
        screen: p.screen,
        explained_from: p.explained_from,
        computer: s.active_host().map(|h| h.name.clone()).unwrap_or_else(|| "Demo computer".into()),
        has_manager: p.manager.is_some(),
        inbox_count: p.approvals.len() as u32,
        needs_you,
        managers,
        working,
        setup: setup_model(p),
        manager,
        approvals: p
            .approvals
            .iter()
            .map(|a| ApprovalRow {
                id: a.id.clone(),
                title: a.title.clone(),
                sub: format!("{} · {}", a.reason, ago(now, a.asked_at)),
            })
            .collect(),
        credentials,
        sheet: sheet_model(p, now),
        durations: proto::DURATIONS.iter().map(|d| (*d).into()).collect(),
        schedules: proto::SCHEDULES.iter().map(|d| (*d).into()).collect(),
        fields: fields_rev(p),
    }
}

thread_local! {
    /// The prototype's text fields as the current frame shows them, for the `protoField` host node.
    static FIELDS: RefCell<[TextEdit; 3]> = RefCell::new(Default::default());
}

/// The whole window, drawn by the script.
pub fn view(s: &State, p: &Prototype, _app: &Palette) -> El {
    // The prototype is light only for now (docs/design/onboarding/README.md).
    let palette = &Palette::new(false);
    FIELDS.with(|f| *f.borrow_mut() = [p.repo.clone(), p.name.clone(), p.token.clone()]);
    let m = model(s, p);
    let mut root = rune::col().key("root").w_full().h_full().child(
        rune::col().key("proto-page").w_full().grow(1.0).min_h(0.0).child(s.psycho.render("prototype", &m, palette)),
    );
    if let Some(sheet) = &m.sheet {
        let width = if matches!(sheet, SheetModel::Approval { .. }) { 860.0 } else { 600.0 };
        let content = s.psycho.render("prototypeSheet", &m, palette);
        root = root.child(super::super::widgets::sheet("proto-sheet", width, content, palette, |s: &mut State| {
            if let Some(p) = &mut s.prototype {
                p.sheet = None;
            }
        }));
    }
    root
}

/// The `protoField` host node: the app's text field, bound to one of the prototype's fields.
pub fn field_node(field: &str, placeholder: &str, mono: bool, _app: &Palette) -> Result<El, String> {
    let palette = &Palette::new(false);
    let which = match field {
        "repo" => Field::Repo,
        "name" => Field::Name,
        "token" => Field::Token,
        other => return Err(format!("no prototype field {other:?}")),
    };
    let edit = FIELDS.with(|f| f.borrow()[which as usize].clone());
    let key = format!("proto-field-{field}");
    Ok(super::super::widgets::field(&key, &edit, placeholder, mono, palette)
        .color(palette.text)
        .fill(hex_white())
        .w_full()
        .py(8.0)
        .on_edit(move |s: &mut State| s.prototype.get_or_insert_with(Default::default).field(which)))
}

/// Runs a request from the script.
pub fn apply(s: &mut State, op: Op) {
    let now = s.now;
    if let Some(p) = &mut s.prototype {
        p.apply(op, now);
    }
}

fn hex_white() -> rune::Color {
    rune::Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }
}
