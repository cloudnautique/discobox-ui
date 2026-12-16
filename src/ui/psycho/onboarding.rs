//! Onboarding of the new shell (docs/design/new-shell/SPEC.md §10 and §11), drawn by
//! `psycho/onboarding/`. Step 1, the harness: pick one, sign it in, check that it runs.

use super::Action;
use super::harnesses::{CheckStep, steps};
use crate::app::State;
use crate::features::harness::Outcome;
use crate::features::onboarding::Step;
use crate::features::shell::Page;
use serde::Serialize;

/// A harness to pick on step 1.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub host: String,
    pub id: String,
    pub name: String,
    /// Which agent it runs, for its icon.
    pub agent: crate::features::harness::AgentKind,
    /// *Own sign-in*, or *Not set up*; with the computer's name when there are several.
    pub by: String,
    pub selected: bool,
}

/// A computer a new manager can run on, on step 1.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ComputerChoice {
    pub host: String,
    pub name: String,
    pub selected: bool,
}

/// A Getting started box on a computer other than the one picked.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Elsewhere {
    pub host: String,
    pub computer: String,
    pub title: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HarnessStepModel {
    /// Several computers are in scope: pick the one the manager runs on.
    pub computers: Vec<ComputerChoice>,
    /// The computer a new manager runs on, named whenever more than one computer is known.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// Getting started boxes on the other computers: continue one there, or start here.
    pub elsewhere: Vec<Elsewhere>,
    /// A box here that is only named Getting started: ask before continuing it.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_only: Option<String>,
    /// The harnesses are read.
    pub loaded: bool,
    pub choices: Vec<Choice>,
    /// The picked harness: its computer, id and name.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub name: String,
    /// The picked harness is signed in.
    pub signed_in: bool,
    /// A sign-in for it is under way: the button goes back to it.
    pub signing_in: bool,
    /// How it is signed in, as the server says: *Signed in (saved login)*, *Uses a credential*, *No
    /// sign-in needed*, *Not signed in* or *Sign-in unknown*.
    pub sign_in: String,
    /// The check's steps, once it has been run.
    pub steps: Vec<CheckStep>,
    pub checking: bool,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// The check passed: onboarding can start.
    pub ready: bool,
    /// Cancel goes back to Home: there are managers to go back to.
    pub can_cancel: bool,
    /// *Continue with <Agent>*.
    pub start: String,
    /// Why Start is off, when it is.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_note: Option<String>,
    /// Continue works: the check passed or a Getting started box exists. A note that only
    /// informs (where the conversation continues) never turns it off.
    pub can_start: bool,
    /// Starting is under way.
    pub starting: bool,
    /// Why it couldn't start.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub animate: bool,
}

pub fn shown(s: &State) -> Option<Step> {
    match s.shell.page() {
        Page::Onboarding(step) => Some(step),
        _ => None,
    }
}

pub fn harness_step(s: &State, animate: bool) -> HarnessStepModel {
    let offered = s.offered_harnesses();
    let many = s.scoped_hosts().filter(|h| h.connection().is_connected()).count() > 1;
    let picked = s.onboarding_harness();
    let target = s.onboarding_computer();
    let computer =
        (s.hosts.len() > 1).then(|| target.as_deref().and_then(|t| s.host(t)).map(|h| h.name().to_owned())).flatten();
    let computers: Vec<ComputerChoice> = if many {
        s.onboarding_computers()
            .into_iter()
            .map(|(host, name)| ComputerChoice { selected: target.as_deref() == Some(&host), host, name })
            .collect()
    } else {
        Vec::new()
    };
    let elsewhere = s
        .onboarding_box_elsewhere()
        .into_iter()
        .map(|(b, title, computer)| Elsewhere { host: b.host, computer, title })
        .collect();
    let choices: Vec<Choice> = offered
        .iter()
        // With several computers, the picker decides where; the harnesses shown are that one's.
        .filter(|o| !many || target.as_deref() == Some(o.host))
        .map(|o| {
            // The same words as the Harnesses page, from the same read.
            let by = if o.config.configured == Some(false) {
                "Not set up"
            } else {
                s.harness_login(o.host, o.config).title()
            };
            let computer = many.then(|| s.host(o.host).map(|h| h.name().to_owned())).flatten();
            Choice {
                host: o.host.to_owned(),
                id: o.config.id.clone(),
                name: o.config.name.clone(),
                agent: crate::features::harness::AgentKind::of(o.config),
                by: computer.map_or_else(|| by.to_owned(), |c| format!("{by} \u{b7} {c}")),
                selected: picked.as_ref().is_some_and(|(h, i)| h == o.host && *i == o.config.id),
            }
        })
        .collect();
    let chosen = offered.iter().find(|o| picked.as_ref().is_some_and(|(h, i)| h == o.host && *i == o.config.id));
    let name = chosen.map_or_else(String::new, |o| o.config.name.clone());
    let login = chosen.map(|o| s.harness_login(o.host, o.config));
    let signed_in = chosen.is_some_and(|o| o.config.configured != Some(false))
        && !login.is_some_and(crate::features::harness::Login::needs_sign_in);
    let sign_in = login.map_or_else(String::new, |l| l.title().to_owned());
    let signing_in = picked.as_ref().is_some_and(|(h, i)| s.signing_in(h, i));
    let check = picked.as_ref().and_then(|(h, i)| s.harness_check(h, i));
    let ready = check.is_some_and(|c| c.outcome() == Outcome::Passed);
    let (start, blocker) = start_button(s, &name, ready, computer.as_deref());
    let can_start = blocker.is_none();
    let start_note = blocker.or_else(|| s.onboarding.note().clone());
    HarnessStepModel {
        computers,
        computer,
        elsewhere,
        name_only: s.onboarding_name_only().map(|(_, title)| title),
        loaded: s.harness_health() != crate::features::harness::Health::Loading,
        choices,
        host: picked.as_ref().map(|(h, _)| h.clone()),
        id: picked.as_ref().map(|(_, i)| i.clone()),
        name,
        signed_in,
        signing_in,
        sign_in,
        steps: check.map(steps).unwrap_or_default(),
        checking: check.is_some_and(|c| c.outcome() == Outcome::Running),
        problem: check.and_then(|c| c.failure().as_ref().map(|(_, why)| why.clone()).or_else(|| c.cleanup().clone())),
        ready,
        can_cancel: !crate::features::managers::derive(s.scoped_hosts()).managers.is_empty(),
        start,
        start_note,
        can_start,
        starting: s.onboarding.starting(),
        error: s.onboarding.error().clone(),
        animate,
    }
}

/// The Start button's label, and why it is off.
fn start_button(s: &State, name: &str, ready: bool, computer: Option<&str>) -> (String, Option<String>) {
    // A Getting started box that exists (found from the server) is continued, not started again.
    let started = s.onboarding_box().is_some();
    let on = computer.map_or_else(String::new, |c| format!(" on {c}"));
    let label = if started { format!("Continue in Getting started{on}") } else { format!("Continue with {name}{on}") };
    let note = if started || ready {
        None
    } else {
        Some("Run the check first: onboarding starts once the harness has answered.".to_owned())
    };
    (label, note)
}

/// One line of *So far*.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SoFar {
    pub label: String,
    /// `done`, `waiting` or `todo`.
    pub state: String,
    /// What was settled, when it is.
    pub value: String,
}

/// Step 2 of 2: what surrounds the onboarding box's terminal. The terminal is Rust's.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AgentStepModel {
    /// The harness: *Getting started with <Agent>*.
    pub agent: String,
    /// The computer the box and the manager run on, named whenever more than one is known.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computer: Option<String>,
    /// Requests the agent raised that wait on you, as cards under the terminal.
    pub needs: Vec<super::shell::Need>,
    pub so_far: Vec<SoFar>,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposal: Option<ProposalCard>,
    /// Set when the agent creates the manager itself (the box has the Discobox API): what it
    /// drafted, and the manager once it is made and let go.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hand_over: Option<HandOver>,
    /// Why the terminal isn't live: the box is `stopped`, `starting` or `failed`. Empty when it runs.
    pub resting: String,
    /// *Start it* is offered.
    pub can_start: bool,
    pub animate: bool,
    /// What the terminal slot shows (not sent to the script). The script draws again only when its
    /// model changes, and the slot is Rust's: without this, the slot stays on "Loading the terminal…".
    #[serde(skip)]
    #[cfg_attr(test, ts(skip))]
    pub terminal: u64,
}

/// The agent makes the manager: its draft configuration (read-only here), the manager's own
/// repository copy, and the manager once it exists.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HandOver {
    /// The manager's name, once the agent knows it.
    pub name: String,
    /// Its own copy of the manager repository (`owner/manager-<name>`), or empty.
    pub repo: String,
    /// `manager.yaml` as drafted, or empty.
    pub draft: String,
    /// What the draft changes against the upstream `manager.yaml`, or empty.
    pub diff: String,
    /// Every file the agent changed in the manager's copy.
    pub files: Vec<String>,
    /// The manager the agent made and released, when it exists.
    pub created: bool,
}

/// The manager the agent proposed, and where *Create it* stands.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ProposalCard {
    /// A retry of the naming would only be refused: the button says *Dismiss* and drops it.
    pub retry_blocked: bool,
    pub name: String,
    pub repo: String,
    pub job: String,
    pub factory: String,
    /// Every repository it watches.
    pub watch: Vec<String>,
    /// What its work does with a fork, in words.
    pub fork: String,
    /// Its own configuration repository, or empty.
    pub config_repo: String,
    /// `ready`, `creating` or `created`.
    pub state: String,
    /// Why it can't be made, when it can't.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// How copying the agent's edited files into the manager went.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_note: Option<String>,
    pub github: GithubCard,
    /// The files the agent edited that will be copied into the manager, one line each, cleaned
    /// (a path that can't be copied says why). Shown before *Create it* uploads them.
    pub files: Vec<String>,
    /// What the card shows, for *Create it* to send back: a proposal that changed since isn't made.
    pub signature: String,
    /// Key suffix of *Create it* (`ui::bound::suffix`): a press begun on one confirmation can't land
    /// on another.
    pub bind: String,
}

/// How the manager gets GitHub, on the proposal card.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct GithubCard {
    pub choices: Vec<GithubChoice>,
    /// What the picked choice grants, in plain words.
    pub grants: String,
    /// The token field shows (the choice is to paste one).
    pub paste: bool,
    /// `idle` or `done`.
    pub state: String,
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The secret made from the pasted token, when a create failed after making it: *Try again*
    /// reuses it, and it can be deleted.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept: Option<String>,
    /// The id of that secret, for *Delete the saved secret* to name, and the key suffix that follows it.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kept_id: Option<String>,
    pub kept_bind: String,
    pub discarding: bool,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model.ts"))]
#[serde(rename_all = "camelCase")]
pub struct GithubChoice {
    /// `none`, `paste`, or a secret's id.
    pub id: String,
    pub label: String,
    pub selected: bool,
}

/// The onboarding box, when step 2 is showing.
pub fn agent_box(s: &State) -> Option<(&crate::app::Host, &crate::model::Sandbox)> {
    if !s.on_onboarding_agent() {
        return None;
    }
    s.selected_box()
}

pub fn agent_step(s: &State, h: &crate::app::Host, b: &crate::model::Sandbox, animate: bool) -> AgentStepModel {
    let agent = b
        .config
        .harness_config_id
        .as_ref()
        .and_then(|id| {
            s.harness.configs(h.id()).and_then(|c| c.configs().as_ref()).and_then(|c| c.iter().find(|c| c.id == *id))
        })
        .map(|c| c.name.clone())
        .or_else(|| b.harness_name())
        .unwrap_or_else(|| "its harness".to_owned());
    let needs: Vec<super::shell::Need> = s
        .approvals
        .host_items(h.id())
        .filter(|item| item.sandbox() == b.id)
        .map(|item| super::shell::need_of(h, item))
        .collect();
    let read = if !needs.is_empty() {
        ("waiting", "Waiting for you")
    } else if s.onboarding.seen_request() {
        ("done", "Answered")
    } else {
        ("todo", "")
    };
    let o = &s.onboarding;
    let row =
        |label: &str, state: &str, value: &str| SoFar { label: label.into(), state: state.into(), value: value.into() };
    let known = |label: &str, value: Option<&str>| match value {
        Some(v) => row(label, "done", v),
        None => row(label, "todo", ""),
    };
    let p = o.proposal().as_ref();
    let created = o.created().is_some();
    let hand_over = s.agent_creates().then(|| HandOver {
        name: p.map(|p| p.name.clone()).unwrap_or_default(),
        repo: p.map(|p| p.config_repo.clone()).unwrap_or_default(),
        draft: o.drafts().yaml.clone().unwrap_or_default(),
        diff: o.drafts().diff.clone().unwrap_or_default(),
        files: p.map(|p| file_lines(&p.files)).unwrap_or_default(),
        created,
    });
    let old_so_far = vec![
        known("Repositories", p.map(|p| p.watch.join(", ")).filter(|r| !r.is_empty()).as_deref()),
        match p.filter(|p| !p.watch.is_empty()) {
            Some(p) => row("Fork", "done", &p.fork_words()),
            None => row("Fork", "todo", ""),
        },
        known("Its own repo", p.map(|p| p.config_repo.as_str()).filter(|r| !r.is_empty())),
        row("Read access", read.0, read.1),
        known("What to work on", p.map(|p| p.job.as_str()).filter(|j| !j.is_empty())),
        match p {
            Some(p) if created => row("Manager", "done", &p.name),
            Some(p) if o.creating() => row("Manager", "waiting", &format!("Creating {}", p.name)),
            Some(p) if p.can_create() => row("Manager", "waiting", &format!("{} is ready to create", p.name)),
            Some(p) if !p.name.is_empty() => row("Manager", "waiting", &format!("Planning {}", p.name)),
            _ => row("Manager", "todo", ""),
        },
        // Exactly what Create it grants: the Discobox API (it acts only on the boxes it leads), and
        // no secrets, because none is delegated unless the person picks it.
        match p {
            Some(_) if created => row("Its access", "done", &access_line(&s.github)),
            Some(p) if p.can_create() => row("Its access", "waiting", &access_line(&s.github)),
            _ => row("Its access", "todo", ""),
        },
    ];
    let so_far = if let Some(ho) = &hand_over {
        vec![
            known("Its name", p.map(|p| p.name.as_str()).filter(|n| !n.is_empty())),
            known("Repositories", p.map(|p| p.watch.join(", ")).filter(|r| !r.is_empty()).as_deref()),
            known("Its own copy", Some(ho.repo.as_str()).filter(|r| !r.is_empty())),
            budget_row(p.and_then(|p| p.policies)),
            match (ho.draft.is_empty(), ho.diff.is_empty()) {
                (true, _) => row("manager.yaml", "todo", ""),
                (false, true) => row("manager.yaml", "waiting", "Drafting"),
                (false, false) => row("manager.yaml", "done", "Ready to review"),
            },
            if created {
                row("Manager", "done", &ho.name)
            } else if ho.draft.is_empty() {
                row("Manager", "todo", "")
            } else {
                row("Manager", "waiting", "Waiting for you to say yes in the chat")
            },
            if created {
                row("Its access", "waiting", "It asks for GitHub itself: approve it once in Needs you")
            } else {
                row("Its access", "todo", "")
            },
        ]
    } else {
        old_so_far
    };
    let signature = s.confirmation().unwrap_or_default();
    let github = {
        use crate::features::github::{Choice, Progress, grants};
        let g = &s.github;
        let reach = p.map(crate::features::github::Reach::of).unwrap_or_default();
        let mut choices = vec![GithubChoice {
            id: "none".into(),
            label: "No GitHub access".into(),
            selected: *g.choice() == Choice::None,
        }];
        choices.extend(g.secrets().iter().map(|(id, name)| GithubChoice {
            id: id.clone(),
            label: format!("Use {name}"),
            selected: *g.choice() == Choice::Existing(id.clone()),
        }));
        choices.push(GithubChoice {
            id: "paste".into(),
            label: "Paste a token".into(),
            selected: *g.choice() == Choice::Paste,
        });
        let named = match g.choice() {
            Choice::Existing(id) => g.secrets().iter().find(|(s, _)| s == id).map(|(_, n)| n.as_str()),
            _ => None,
        };
        let (state, note) = match g.progress() {
            Progress::Idle => ("idle", g.discard_error().map(str::to_owned)),
            Progress::Done(name) => ("done", Some(format!("Gave it {name} as {}.", crate::features::github::ENV))),
        };
        let kept = g.made().filter(|_| !created).map(|(_, name)| name.clone());
        let kept_id = g.made().filter(|_| !created).map(|(id, _)| id.clone());
        let kept_bind = kept_id
            .as_ref()
            .map(|id| crate::ui::bound::suffix(&[id, kept.as_deref().unwrap_or_default()]))
            .unwrap_or_default();
        GithubCard {
            choices,
            grants: grants(p.map_or("", |p| p.repo.as_str()), &reach, g.choice(), named),
            paste: *g.choice() == Choice::Paste && !created,
            state: state.into(),
            note,
            kept,
            kept_id,
            kept_bind,
            discarding: g.discarding(),
        }
    };
    let proposal = p.filter(|p| p.can_create() && hand_over.is_none()).map(|p| ProposalCard {
        github,
        name: p.name.clone(),
        repo: p.repo.clone(),
        job: p.job.clone(),
        factory: p.factory.clone(),
        watch: p.watch.clone(),
        fork: p.fork_words(),
        config_repo: p.config_repo.clone(),
        state: if created {
            "created"
        } else if o.creating() {
            "creating"
        } else {
            "ready"
        }
        .into(),
        note: o.create_error().clone(),
        retry_blocked: o.naming_blocked(&s.view()),
        files_note: o.files_note().clone(),
        files: file_lines(&p.files),
        bind: crate::ui::bound::suffix(&[&signature]),
        signature,
    });
    let target = crate::app::BoxRef::new(h.id(), &b.id);
    let (resting, can_start) = if b.has_running_runtime() {
        ("", false)
    } else if b.is_transitioning() || s.is_pending(&target) {
        ("starting", false)
    } else if b.runtime.state == "failed" {
        ("failed", false)
    } else {
        ("stopped", true)
    };
    let terminal = terminal_key(s, &target);
    let computer = (s.hosts.len() > 1).then(|| h.name().to_owned());
    AgentStepModel {
        agent,
        computer,
        needs,
        so_far,
        proposal,
        hand_over,
        resting: resting.into(),
        can_start,
        animate,
        terminal,
    }
}

/// A hash of what the terminal slot would show now: the model hashes it, so the slot is drawn
/// again when the terminal loads, connects, drops or ends.
pub(super) fn terminal_key(s: &State, target: &crate::app::BoxRef) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    let slot = crate::features::terminals::Slot::Workspace;
    s.terminal().map(|t| (t.revision(), t.size().cols, t.size().rows)).hash(&mut h);
    format!("{:?}", s.terminal_status(slot)).hash(&mut h);
    s.previous_terminal(slot).is_some().hash(&mut h);
    if let Some(d) = s.details.current().filter(|d| d.target() == target) {
        d.loaded().hash(&mut h);
        d.error().hash(&mut h);
        d.shown().map(|e| (&e.id, e.is_running())).hash(&mut h);
        d.screen.as_ref().map(|x| (&x.lines, &x.scrollback, x.exited)).hash(&mut h);
        d.screen_error.hash(&mut h);
    }
    h.finish()
}

pub fn apply(s: &mut State, action: Action) {
    match action {
        Action::OnboardingCancel {} => s.open_home(),
        Action::Onboarding { action } => s.act_onboarding(action),
        Action::Github { action } => s.act_github(action),
        _ => {}
    }
}

/// Each file the agent edited as a line: its path cleaned and cut short (the agent wrote it), and
/// why it can't be copied when it can't.
fn file_lines(files: &[String]) -> Vec<String> {
    files
        .iter()
        .map(|path| {
            let shown = crate::activity::clean_text(path, 120);
            match crate::features::onboarding::copy_problem(path) {
                Some(why) => format!("{shown} {why}"),
                None => shown,
            }
        })
        .collect()
}

/// What the manager gets, for the "Its access" row: the Discobox API, and GitHub when chosen.
fn access_line(github: &crate::features::github::Github) -> String {
    use crate::features::github::{Choice, Progress};
    match (github.choice(), github.progress()) {
        (Choice::None, _) => crate::features::onboarding::ACCESS.into(),
        (_, Progress::Done(name)) => format!("Discobox API access, and {name} as GH_TOKEN."),
        _ => "Discobox API access, on the tasks it leads only, and GitHub as GH_TOKEN for the repository.".into(),
    }
}

/// The access request's policy budget: one request holds at most 32, and the manager's first
/// one carries a 32nd policy to create its repository, so the file itself may hold 31. Each
/// watched repository takes several, so the person hears it before the agent runs out.
fn budget_row(policies: Option<u32>) -> SoFar {
    let limit = crate::features::onboarding::POLICY_LIMIT - 1;
    let (state, value) = match policies {
        None => ("todo", String::new()),
        Some(n) if n > limit => (
            "waiting",
            format!("{n} of {limit} policies: over the limit. Drop a repository, or it can’t be asked for."),
        ),
        Some(n) if n + 4 > limit => ("waiting", format!("{n} of {limit} policies: close to the limit.")),
        Some(n) => ("done", format!("{n} of {limit} policies")),
    };
    SoFar { label: "Access budget".into(), state: state.into(), value }
}
