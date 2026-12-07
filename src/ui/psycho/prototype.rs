//! The onboarding prototype's model (`app::prototype`), drawn full-window by `psycho/prototype/`.
//! The model is the prototype's state as data: what exists, its ids, counts and how many seconds
//! ago things happened. Every word on screen is the script's (psycho/prototype/copy.ts and the
//! views). The script asks for changes with `Action::Proto`. Text fields and the modal sheet stay
//! in Rust: `protoField` host nodes bound to the prototype's `TextEdit`s, and `widgets::sheet`.

use crate::app::prototype::{
    AGENT_APPROVE, ASK_FACTORY, ASK_JOB, ASK_REPO, Access, Activity, CONFIRM_BOX, Field, Grant, Job, Need, Op,
    Prototype, Purpose, Requester, STEP_SECONDS, Screen, Sheet, Source, TaskState, factory_private,
};
use crate::app::{BoxRef, State};
use crate::theme::Palette;
use rune::{El, TextEdit};
use serde::Serialize;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};

/// The setup walkthrough.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SetupModel {
    /// 0 Factory, 1 The factory's questions, 2 Access, 3 Review & start.
    pub step: u8,
    /// From a factory repo; otherwise an empty manager, which skips step 0.
    pub from_factory: bool,
    pub can_continue: bool,
    /// The factory typed so far, as `owner/repo`, when it reads as one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub factory: Option<String>,
    pub factory_typed: bool,
    /// The factory is private: it needs a credential to be cloned.
    pub factory_private: bool,
    /// The credential it will be cloned with, once added.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub clone: Option<Grant>,
    /// Discobox API access is allowed: it may create and manage its own worker boxes.
    pub boxes: bool,
    /// The repository typed so far, as `owner/repo`, when it reads as one.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repo: Option<String>,
    /// Something is typed in the repository field.
    pub repo_typed: bool,
    /// The manager's name: what was typed, or the suggestion.
    pub name: String,
    pub job: u8,
    pub schedule: u8,
    pub github: Need,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub grant: Option<Grant>,
}

/// The first assessment, while it runs.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AssessmentModel {
    /// The step running now (`STEPS` in copy.ts).
    pub step: u8,
    /// How far into it, 0 to 99.
    pub percent: u8,
    pub waiting: bool,
    /// GitHub was denied: steps 1 and 2 were skipped.
    pub limited: bool,
    pub seconds_left: u32,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ReportModel {
    pub age: u32,
    pub limited: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskModel {
    pub title: String,
    pub box_name: String,
    /// What it works on, `PR #1174`; empty for none.
    pub link: String,
    pub state: TaskState,
    /// Seconds since its state last changed.
    pub age: u32,
    /// The demo box it runs in, once made.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub box_id: Option<String>,
}

/// The box open in Boxes, for its scripted header.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OpenBoxModel {
    pub id: String,
    pub files: bool,
    pub inspector: bool,
    pub desktop_opening: bool,
    /// An action on it is in flight.
    pub pending: bool,
    /// Its primary action, `start`, `stop` or `restore`, when it has one, and whether it can run now.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub primary: Option<String>,
    pub primary_enabled: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ActivityModel {
    pub age: u32,
    pub what: Activity,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ManagerModel {
    pub name: String,
    /// The factory repo it was made from.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub factory: Option<String>,
    /// It may create and manage its own worker boxes.
    pub boxes: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repo: Option<String>,
    /// 0 Overview, 1 Reports, 2 Jobs, 3 Terminal, 4 Files.
    pub tab: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub assessment: Option<AssessmentModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub report: Option<ReportModel>,
    /// The GitHub access it holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub github: Option<Grant>,
    pub jobs: Vec<Job>,
    /// Its workers, oldest first.
    pub tasks: Vec<TaskModel>,
    /// Newest first.
    pub activity: Vec<ActivityModel>,
    /// The demo box it runs in, once made.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub box_id: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ApprovalModel {
    pub id: String,
    pub box_name: String,
    /// The manager it belongs to, by index into `managers`; none for the one Claude is still
    /// setting up.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub manager: Option<u32>,
    /// The manager's worker task that asked, by index; none when the manager itself asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub task: Option<u32>,
    pub reason: String,
    pub access: Access,
    pub credential: String,
    pub age: u32,
    /// Index into `DURATIONS`.
    pub duration: u8,
    pub share: bool,
    pub delegated: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CredentialModel {
    pub name: String,
    pub source: Source,
    /// When it was added, `Nov 12`; none for one added just now.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub added: Option<String>,
    pub route: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub expires_in_hours: Option<u32>,
    pub used_by: Vec<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum SheetModel {
    /// Adding GitHub access, or clone access to a private factory, during setup.
    Credential {
        purpose: Purpose,
        /// 0 paste a token, 1 the saved one, 2 the server's.
        source: u8,
        /// Read the repo, push branches and open PRs, review and approve PRs.
        scopes: Vec<bool>,
        duration: u8,
        share: bool,
        /// A pasted token looks long enough to be one.
        token_ok: bool,
        ready: bool,
        /// The route the chosen scopes come to.
        route: String,
    },
    /// Reviewing one of `approvals`.
    Approval { id: String },
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PrototypeModel {
    pub screen: Screen,
    pub explained_from: Screen,
    /// The computers (`connections` area); the prototype runs on the one demo computer.
    pub connections: super::connections::ConnectionsModel,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub setup: Option<SetupModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub manager: Option<ManagerModel>,
    /// Every manager, in the order they were made; `manager` is the one at `current`.
    pub managers: Vec<ManagerModel>,
    pub current: u32,
    /// Requests waiting for an answer, oldest first.
    pub approvals: Vec<ApprovalModel>,
    pub credentials: Vec<CredentialModel>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub sheet: Option<SheetModel>,
    /// Every box on the computer, parents before their children (`boxes` area items).
    pub boxes: Vec<super::boxes::BoxItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub open_box: Option<OpenBoxModel>,
    /// The worker task the open box was opened as: its manager's index, and its own.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub opened_task: Option<(u32, u32)>,
    /// The agent that runs onboarding, once picked.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub harness: Option<HarnessModel>,
    /// Onboarding with that agent, once started.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub agent: Option<AgentModel>,
    /// Changes whenever a text field's text, caret or focus does, so the memoized view redraws.
    pub fields: String,
}

/// The agent that runs onboarding, and how far its setup got.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessModel {
    /// Index into `AGENTS` in copy.ts.
    pub agent: u8,
    /// 0 the agent's own sign-in, 1 an API key held as a credential.
    pub auth: u8,
    pub signed_in: bool,
    /// The credential holding its key, once attached.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub key: Option<String>,
    /// A pasted key looks long enough to be one.
    pub key_ok: bool,
    /// Steps of the check done (`CHECKS` in copy.ts); none before it starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub checked: Option<u8>,
    pub ready: bool,
    /// Onboarding with it has started, so the agent is fixed.
    pub started: bool,
}

/// What the onboarding agent waits on the user for.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub enum AgentAsk {
    Factory,
    Repo,
    Job,
    /// To confirm the manager box it proposed.
    Confirm,
    /// To answer the access it asked for.
    Approve,
}

/// Onboarding with the agent: its conversation so far, and what it has set up.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AgentModel {
    pub agent: u8,
    /// Lines of the conversation shown (`agentLines` in copy.ts).
    pub said: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub asking: Option<AgentAsk>,
    /// The answers, by index into the choices it offered.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub factory: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub repo: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub job: Option<u8>,
    /// The manager's name, from the repository.
    pub name: String,
    pub boxes: Need,
    pub github: Need,
    /// The manager it started, by index into `managers`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, ts(optional))]
    pub manager: Option<u32>,
    pub terminal: bool,
}

fn age(now: f64, at: f64) -> u32 {
    (now - at).max(0.0) as u32
}

fn fields_rev(p: &Prototype) -> String {
    let mut h = std::hash::DefaultHasher::new();
    for e in [&p.repo, &p.name, &p.token, &p.factory] {
        (e.text.len(), e.anchor, e.focus, e.focused).hash(&mut h);
        e.text.hash(&mut h);
    }
    format!("{:x}", h.finish())
}

fn setup_model(p: &Prototype) -> Option<SetupModel> {
    let setup = p.setup.as_ref()?;
    Some(SetupModel {
        step: setup.step,
        from_factory: setup.from_factory,
        can_continue: p.can_continue(),
        factory: p.factory_slug(),
        factory_typed: !p.factory.text.trim().is_empty(),
        factory_private: p.factory_slug().is_some_and(|f| factory_private(&f)),
        clone: setup.clone.clone(),
        boxes: setup.boxes,
        repo: p.slug(),
        repo_typed: !p.repo.text.trim().is_empty(),
        name: p.manager_name(),
        job: setup.job,
        schedule: setup.schedule,
        github: setup.github,
        grant: setup.grant.clone(),
    })
}

fn manager_model(m: &crate::app::prototype::Manager, now: f64) -> ManagerModel {
    let assessment = m.assessment.as_ref().map(|a| {
        let into = if a.waiting { 0.0 } else { ((now - a.step_started) / STEP_SECONDS).clamp(0.0, 0.99) };
        let left = ((crate::app::prototype::STEP_COUNT - a.step) as f64 - into) * STEP_SECONDS;
        AssessmentModel {
            step: a.step as u8,
            percent: (into * 100.0) as u8,
            waiting: a.waiting,
            limited: a.limited,
            seconds_left: left.ceil() as u32,
        }
    });
    ManagerModel {
        name: m.name.clone(),
        factory: m.factory.clone(),
        boxes: m.boxes,
        repo: m.repo.clone(),
        tab: m.tab,
        assessment,
        report: m.report.as_ref().map(|r| ReportModel { age: age(now, r.at), limited: r.limited }),
        github: m.github.clone(),
        jobs: m.jobs.clone(),
        tasks: m
            .tasks
            .iter()
            .map(|t| TaskModel {
                title: t.title.clone(),
                box_name: t.box_name.clone(),
                link: t.link.clone(),
                state: t.state,
                age: age(now, t.since),
                box_id: t.box_id.clone(),
            })
            .collect(),
        activity: m
            .activity
            .iter()
            .map(|(at, what)| ActivityModel { age: age(now, *at), what: what.clone() })
            .collect(),
        box_id: m.box_id.clone(),
    }
}

fn sheet_model(p: &Prototype) -> Option<SheetModel> {
    Some(match p.sheet.as_ref()? {
        Sheet::Credential(d) => SheetModel::Credential {
            purpose: d.purpose,
            source: d.source,
            scopes: d.scopes.to_vec(),
            duration: d.duration,
            share: d.share,
            token_ok: p.token.text.trim().len() >= 8,
            ready: p.credential_ready(),
            route: p.github_route(d),
        },
        Sheet::Approval(id) => SheetModel::Approval { id: id.clone() },
    })
}

pub fn model(s: &State, p: &Prototype) -> PrototypeModel {
    let now = s.now;
    PrototypeModel {
        screen: p.screen,
        explained_from: p.explained_from,
        connections: super::connections::model(s),
        setup: setup_model(p),
        manager: p.manager().map(|m| manager_model(m, now)),
        managers: p.managers.iter().map(|m| manager_model(m, now)).collect(),
        current: p.current as u32,
        approvals: p
            .approvals
            .iter()
            .map(|a| ApprovalModel {
                id: a.id.clone(),
                box_name: a.box_name.clone(),
                manager: match a.requester {
                    Requester::Worker(m, _) | Requester::Assessment(m) => Some(m as u32),
                    Requester::Agent => None,
                },
                task: match a.requester {
                    Requester::Worker(_, i) => Some(i as u32),
                    Requester::Assessment(_) | Requester::Agent => None,
                },
                reason: a.reason.clone(),
                access: a.access,
                credential: a.credential.clone(),
                age: age(now, a.asked_at),
                duration: a.duration,
                share: a.share,
                delegated: a.delegated,
            })
            .collect(),
        credentials: p
            .credentials
            .iter()
            .map(|c| CredentialModel {
                name: c.name.clone(),
                source: c.source,
                added: c.added.map(Into::into),
                route: c.route.clone(),
                expires_in_hours: c.expires_in_hours,
                used_by: c.used_by.clone(),
            })
            .collect(),
        sheet: sheet_model(p),
        boxes: boxes(s),
        open_box: open_box(s),
        opened_task: p.opened_task.map(|(m, t)| (m as u32, t as u32)),
        harness: p.harness.as_ref().map(|h| HarnessModel {
            agent: h.agent,
            auth: h.auth,
            signed_in: h.signed_in,
            key: h.key.clone(),
            key_ok: p.token.text.trim().len() >= 8,
            checked: h.check.map(|_| h.checked(now) as u8),
            ready: h.ready(now),
            started: p.agent.is_some(),
        }),
        agent: p.agent.as_ref().map(|a| {
            let pending = p.approvals.iter().any(|r| r.requester == Requester::Agent);
            AgentModel {
                agent: a.agent,
                said: a.said as u8,
                asking: match a.said {
                    ASK_FACTORY => Some(AgentAsk::Factory),
                    ASK_REPO => Some(AgentAsk::Repo),
                    ASK_JOB => Some(AgentAsk::Job),
                    CONFIRM_BOX => Some(AgentAsk::Confirm),
                    AGENT_APPROVE if pending => Some(AgentAsk::Approve),
                    _ => None,
                },
                factory: a.factory,
                repo: a.repo,
                job: a.job,
                name: a.name(),
                boxes: a.boxes,
                github: a.github,
                manager: a.manager.map(|m| m as u32),
                terminal: a.terminal,
            }
        }),
        fields: fields_rev(p),
    }
}

fn boxes(s: &State) -> Vec<super::boxes::BoxItem> {
    let Some(h) = s.active_host() else { return Vec::new() };
    let live: Vec<_> = h.boxes.iter().filter(|b| !b.archived_or_deleted()).collect();
    let parent = |b: &crate::model::Sandbox| b.parent_sandbox_id.clone().filter(|p| live.iter().any(|o| &o.id == p));
    let mut out = Vec::new();
    for b in live.iter().filter(|b| parent(b).is_none()) {
        out.push(super::boxes::item(s, h, b));
        out.extend(
            live.iter().filter(|c| c.parent_sandbox_id.as_deref() == Some(&b.id)).map(|c| super::boxes::item(s, h, c)),
        );
    }
    out
}

fn open_box(s: &State) -> Option<OpenBoxModel> {
    let (h, b) = s.selected_box()?;
    let target = BoxRef::new(&h.id, &b.id);
    let primary = crate::ui::psycho::workspace::primary_action(b);
    Some(OpenBoxModel {
        id: b.id.clone(),
        files: s.files.visible,
        inspector: s.prefs.inspector_open,
        desktop_opening: s.desktops.is_opening(),
        pending: s.is_pending(&target),
        primary: primary.available(b).then(|| primary.id().trim_start_matches("box-").to_string()),
        primary_enabled: s.can_box_action(&target, primary),
    })
}

thread_local! {
    /// The prototype's text fields as the current frame shows them, for the `protoField` host node.
    static FIELDS: RefCell<[TextEdit; 4]> = RefCell::new(Default::default());
}

/// The sidebar's width (`Sidebar` in psycho/prototype/shell.tsx, plus its hairline).
pub const SIDEBAR_WIDTH: f32 = 233.0;

/// The whole window: the scripted sidebar (`prototypeNav`) beside the scripted page
/// (`prototype`). `live`, the classic surfaces `ui::prototype_live` hands in, goes under the
/// page: in Boxes, the open box's terminal, files and inspector under its scripted header; on a
/// manager's Terminal and Files tabs, the same under the manager's header.
pub fn view(s: &State, p: &Prototype, live: Option<El>) -> El {
    // The prototype is light only for now (docs/design/onboarding/README.md).
    let palette = &Palette::new(false);
    FIELDS.with(|f| *f.borrow_mut() = [p.repo.clone(), p.name.clone(), p.token.clone(), p.factory.clone()]);
    let m = model(s, p);
    let page = s.psycho.render("prototype", &m, palette);
    let page = match live {
        Some(live) => rune::col().w_full().h_full().child(page).child(live),
        None => page,
    };
    let mut body = rune::row().key("proto-body").w_full().grow(1.0).min_h(0.0);
    if !matches!(p.screen, Screen::Setup | Screen::Harness) {
        body =
            body.child(s.psycho.render("prototypeNav", &m, palette)).child(super::super::widgets::hairline_v(palette));
    }
    body = body.child(rune::col().key("proto-page").grow(1.0).min_w(0.0).h_full().child(page));
    let mut root = rune::col().key("root").w_full().h_full().fill(palette.surface).child(body);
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
        "factory" => Field::Factory,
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
    // The open box's header acts on the classic app's own state.
    match op {
        Op::BoxFiles {} => return s.toggle_files(),
        Op::BoxInspector {} => return s.toggle_inspector(),
        Op::BoxDesktop {} => return s.open_desktop(),
        Op::BoxPrimary {} => {
            let Some((h, b)) = s.selected_box() else { return };
            let target = BoxRef::new(&h.id, &b.id);
            let primary = crate::ui::psycho::workspace::primary_action(b);
            if !s.can_box_action(&target, primary) {
                return;
            }
            return if primary == crate::app::actions::Action::Start {
                s.start_selected()
            } else {
                s.open_box_action(primary, vec![target])
            };
        }
        _ => {}
    }
    let Some(p) = &mut s.prototype else { return };
    p.apply(op, now);
    s.prototype_focus();
}

fn hex_white() -> rune::Color {
    rune::Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }
}
