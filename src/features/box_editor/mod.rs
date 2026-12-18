//! Editor launch confirmation and navigation for links received from the OS.

use crate::app::{BoxRef, Msg};
use crate::cx::{Cx, View};
use crate::editor::{self, CliFailure, Editor};
use crate::model::{Lifecycle, Sandbox, SandboxList};
use crate::net::peerid::PeerId;
use std::path::PathBuf;

mod link;
#[cfg(test)]
mod tests;

use link::LinkRequest;
pub use link::{Destination, register_links};

#[derive(Clone)]
pub struct Intent {
    target: BoxRef,
    pub(crate) title: String,
    pub(crate) computer: String,
    pub(crate) editor: Editor,
    launcher: PathBuf,
    generation: u64,
    project: String,
    cli: Option<PathBuf>,
    pub(crate) stage: Stage,
}

#[derive(Clone)]
pub enum Stage {
    Locate,
    InvalidCli,
    Ssh,
    Start,
    Running,
    Error(String),
    Enroll { command: String, detail: String },
}

#[derive(Default)]
pub struct EditorState {
    pub(crate) intent: Option<Intent>,
    pub(crate) installed: Vec<Editor>,
    pub(crate) revision: u64,
    discovery_id: u64,
    discovering: bool,
    discovered: bool,
    pending_open: Option<PendingOpen>,
    discovery_prefs: DiscoveryPrefs,
    launchers: Vec<(Editor, PathBuf)>,
    cli: Option<PathBuf>,
    pub(crate) link_error: Option<String>,
    pub(crate) link_input: Option<rune::TextEdit>,
    link: Option<LinkRequest>,
    link_ticket: u64,
}

struct PendingOpen {
    target: BoxRef,
    /// The box that was open when it was asked: moving to another one drops the launch.
    selected: Option<BoxRef>,
    generation: u64,
    editor: Editor,
}

impl EditorState {
    pub fn looking_for_editors(&self) -> bool {
        !self.discovered
    }

    /// The editor the header offers by name: the last one used while it is still installed, else
    /// the only one installed.
    pub fn preferred(&self, last: Option<&str>) -> Option<Editor> {
        let installed = self.installed.as_slice();
        last.and_then(|last| installed.iter().find(|e| e.id() == last))
            .or(if let [only] = installed { Some(only) } else { None })
            .copied()
    }
}

impl Intent {
    /// What a confirmation was drawn for (docs/REVIEW.md, P3): its button's key ends with this,
    /// and the press carries it back.
    pub fn bind(&self) -> String {
        crate::ui::bound::suffix(&[
            &self.target.host,
            &self.target.id,
            &self.generation.to_string(),
            &self.project,
            &self.title,
            &self.computer,
            self.editor.id(),
        ])
    }
}

#[derive(Default, PartialEq)]
struct DiscoveryPrefs {
    apps: std::collections::BTreeMap<String, String>,
    cli: Option<String>,
}

impl Update {
    /// The connection it was asked of, where it says: a link that failed to resolve was not asked
    /// of one.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self {
            Update::Link { result: Ok(d), .. } => Some((&d.host, d.generation)),
            // A finished launch always reaches the sheet, which would stay "Running" for ever
            // otherwise, and lets go of the box it held awake (cc2:H3).
            Update::Opened { .. } | Update::Discovered { .. } | Update::Link { .. } | Update::Registered(_) => None,
        }
    }
}

pub enum Update {
    Discovered { id: u64, launchers: Vec<(Editor, PathBuf)>, cli: Option<PathBuf> },
    Opened { intent: Intent, result: Result<(), Stage> },
    Link { number: u64, source: Option<BoxRef>, result: Result<Destination, String> },
    Registered(Result<(), String>),
}

/// What a finished discovery asks of the window.
pub struct Discovered {
    pub(crate) changed: bool,
    /// An editor a person asked for while discovery was still running, now found.
    pub(crate) begin: Option<(BoxRef, Editor)>,
}

/// What an editor launch that finished asks of the window.
pub struct Opened {
    /// The box held awake for the launch: let it go.
    pub(crate) release: BoxRef,
    /// The computer whose inventory should be read again.
    pub(crate) refresh: Option<String>,
}

impl EditorState {
    pub fn modal(&self) -> bool {
        self.intent.is_some() || self.link_error.is_some() || self.link_input.is_some()
    }

    pub fn discover(&mut self, cx: &mut Cx, force: bool) {
        let prefs =
            DiscoveryPrefs { apps: cx.prefs().editor_apps.clone(), cli: cx.prefs().editor_discobox_cli.clone() };
        if self.discovery_prefs == prefs && (!force || self.discovering) {
            return;
        }
        self.discovery_prefs = prefs;
        self.discovering = true;
        self.discovery_id = self.discovery_id.wrapping_add(1);
        let id = self.discovery_id;
        let prefs = cx.prefs().clone();
        cx.spawn(move || {
            let launchers = Editor::ALL.into_iter().filter_map(|e| e.find(&prefs).map(|path| (e, path))).collect();
            let cli = editor::find_cli(&prefs);
            Msg::Editor(Box::new(Update::Discovered { id, launchers, cli }))
        });
    }

    pub fn discovered(
        &mut self,
        cx: &Cx,
        pending: &[BoxRef],
        id: u64,
        launchers: Vec<(Editor, PathBuf)>,
        cli: Option<PathBuf>,
    ) -> Discovered {
        if id != self.discovery_id {
            return Discovered { changed: false, begin: None };
        }
        self.discovering = false;
        let installed: Vec<_> = launchers.iter().map(|(editor, _)| *editor).collect();
        let changed = self.looking_for_editors() || self.installed != installed;
        self.discovered = true;
        if changed {
            self.revision = self.revision.wrapping_add(1);
        }
        self.installed = installed;
        self.launchers = launchers;
        self.cli = cli;
        if let Some(wanted) = self.pending_open.take()
            && cx.selected() == wanted.selected.as_ref()
            && cx.host(&wanted.target.host).is_some_and(|h| h.generation() == wanted.generation)
            && self.can_open(&cx.view(), pending, &wanted.target)
        {
            return Discovered { changed: true, begin: Some((wanted.target, wanted.editor)) };
        }
        Discovered { changed, begin: None }
    }

    /// Scenes: these editors are installed, whatever this computer has.
    pub fn demo_installed(&mut self, editors: &[Editor]) {
        self.installed = editors.to_vec();
        self.discovered = true;
    }

    pub fn demo_confirmation(&mut self, view: &View, stage: Stage) {
        let Some((h, b)) = view.selected_box().filter(|(h, _)| h.is_demo()) else { return };
        self.intent = Some(Intent {
            target: BoxRef::new(h.id(), &b.id),
            title: b.title().into(),
            computer: h.name().to_owned(),
            editor: Editor::VSCode,
            launcher: PathBuf::new(),
            generation: h.generation(),
            project: h.project_id().map(str::to_owned).unwrap_or_default(),
            cli: None,
            stage,
        });
    }

    pub fn can_open(&self, view: &View, pending: &[BoxRef], target: &BoxRef) -> bool {
        view.host(&target.host).and_then(|h| Some((h, h.find(&target.id)?))).is_some_and(|(h, b)| {
            !h.is_demo()
                && h.connection().is_connected()
                && h.project_id().is_some()
                && h.editor_server().is_some()
                && !pending.contains(target)
                && !b.is_archived()
                && !b.is_transitioning()
                && can_start_or_open(b)
                && self.intent.is_none()
        })
    }

    pub fn begin(&mut self, cx: &mut Cx, pending: &[BoxRef], target: BoxRef, chosen: Editor) {
        if !self.can_open(&cx.view(), pending, &target) {
            return;
        }
        let (generation, title, computer, running, project, server_direct_only) = {
            let Some(h) = cx.host(&target.host) else { return };
            let Some(b) = h.find(&target.id) else { return };
            let (Some(server), Some(project)) = (h.editor_server(), h.project_id()) else { return };
            (
                h.generation(),
                b.title().into_owned(),
                h.name().to_owned(),
                b.is_running(),
                project.to_owned(),
                server.direct_only,
            )
        };
        let Some((_, program)) = self.launchers.iter().find(|(editor, _)| *editor == chosen) else {
            if self.looking_for_editors() || self.discovering {
                let selected = cx.selected().cloned();
                self.pending_open = Some(PendingOpen { target, selected, generation, editor: chosen });
                self.discover(cx, true);
            } else {
                cx.notice(format!("{} was not found. Use Locate Editor… to choose its launcher.", chosen.name()), true);
            }
            return;
        };
        let cli = self.cli.clone();
        let stage = if server_direct_only {
            Stage::Error(
                "The Discobox CLI cannot enforce this connection’s direct-only Iroh setting for editor SSH sessions."
                    .into(),
            )
        } else if cli.is_none() {
            Stage::Locate
        } else if !editor::ssh_configured(cx.prefs()) {
            Stage::Ssh
        } else if !running {
            Stage::Start
        } else {
            Stage::Running
        };
        self.intent = Some(Intent {
            target,
            title,
            computer,
            editor: chosen,
            launcher: program.clone(),
            generation,
            project,
            cli,
            stage: stage.clone(),
        });
        self.pending_open = None;
        if matches!(stage, Stage::Running) {
            self.send(cx, pending, false);
        }
    }

    pub fn located_cli(&mut self, cx: &mut Cx, pending: &[BoxRef], path: PathBuf) {
        let Some(intent) = &mut self.intent else { return };
        if !matches!(intent.stage, Stage::Locate) {
            return;
        }
        let Some(path) = editor::valid_cli(path) else {
            intent.stage = Stage::InvalidCli;
            return;
        };
        let saved = path.to_string_lossy().into_owned();
        cx.patch_prefs(|p| p.editor_discobox_cli = Some(saved));
        intent.cli = Some(path);
        self.advance(cx, pending);
    }

    /// `bind` is the confirmation that was pressed ([`Intent::bind`]); any other is dropped.
    pub fn ssh_ready(&mut self, cx: &mut Cx, pending: &[BoxRef], bind: &str) {
        if self.intent.as_ref().is_some_and(|i| matches!(i.stage, Stage::Ssh) && i.bind() == bind) {
            cx.patch_prefs(|p| p.editor_ssh_configured = true);
            self.advance(cx, pending);
        }
    }

    fn advance(&mut self, cx: &mut Cx, pending: &[BoxRef]) {
        let Some(intent) = self.intent.as_ref() else { return };
        let running = cx.view().find_box(&intent.target).is_some_and(Sandbox::is_running);
        if !editor::ssh_configured(cx.prefs()) {
            self.intent.as_mut().unwrap().stage = Stage::Ssh;
        } else if !running {
            self.intent.as_mut().unwrap().stage = Stage::Start;
        } else {
            self.send(cx, pending, false);
        }
    }

    /// Starts the box and opens the editor; the box to hold awake until the launch answers.
    /// `bind` is the confirmation that was pressed ([`Intent::bind`]); any other is dropped.
    pub fn start_and_open(&mut self, cx: &mut Cx, pending: &[BoxRef], bind: &str) -> Option<BoxRef> {
        if self.intent.as_ref().is_some_and(|i| matches!(i.stage, Stage::Start) && i.bind() == bind) {
            return self.send(cx, pending, true);
        }
        None
    }

    pub fn dismiss(&mut self) {
        if self.intent.as_ref().is_some_and(|i| !matches!(i.stage, Stage::Running)) {
            self.intent = None;
        }
    }

    fn send(&mut self, cx: &mut Cx, pending: &[BoxRef], allow_start: bool) -> Option<BoxRef> {
        let mut intent = self.intent.clone()?;
        let host = cx.host(&intent.target.host).filter(|h| {
            !h.is_demo()
                && h.connection().is_connected()
                && h.generation() == intent.generation
                && h.project_id() == Some(intent.project.as_str())
                && !pending.contains(&intent.target)
        });
        let current = host.and_then(|h| Some((h, h.find(&intent.target.id)?, h.editor_server()?.clone())));
        let Some((h, b, server)) = current.filter(|(_, b, server)| {
            !server.direct_only
                && !b.is_archived()
                && !b.is_transitioning()
                && (b.is_running() || allow_start && can_start_or_open(b))
        }) else {
            self.intent.as_mut().unwrap().stage =
                Stage::Error("The task or its connection changed. Check its current state and try again.".into());
            return None;
        };
        let cli = intent.cli.clone()?;
        let client = h.transport().clone();
        let candidates = editor::cli_candidates(cx.prefs());
        let start = !b.is_running();
        let args =
            editor::arguments(intent.editor, &intent.launcher, &server.address, &intent.project, &intent.target.id);
        intent.stage = Stage::Running;
        self.intent = Some(intent.clone());
        let held = start.then(|| intent.target.clone());
        cx.spawn(move || {
            let result = (|| {
                if start {
                    let api = crate::api::Api::new(client.clone(), intent.project.clone());
                    api.start(&intent.target.id).map_err(|e| Stage::Error(e.message().to_owned()))?;
                    let boxes: SandboxList = api.sandboxes().map_err(|e| Stage::Error(e.message().to_owned()))?;
                    if !boxes.sandboxes.iter().any(|b| b.id == intent.target.id && b.is_running()) {
                        return Err(Stage::Error(
                            "The task is still starting. Open it in the editor once it is running.".into(),
                        ));
                    }
                }
                let (detail, exited) = match editor::run_cli(&cli, &args, &server.relays) {
                    Ok((true, _)) => return Ok(()),
                    Ok((false, detail)) => (detail, true),
                    Err(detail) => (detail, false),
                };
                let error = editor::cli_failure_detail(intent.editor, &cli, &candidates, &detail);
                let lower = detail.to_ascii_lowercase();
                if exited
                    && server.remote
                    && editor::classify_cli_failure(&detail) == CliFailure::Other
                    && ["not authorized", "not enrolled", "unauthorized", "access refused", "403"]
                        .iter()
                        .any(|word| lower.contains(word))
                    && let Ok((true, peer)) =
                        editor::run_cli(&cli, &["admin".into(), "peer".into(), "id".into()], &server.relays)
                    && let Ok(id) = PeerId::parse(&peer)
                {
                    return Err(Stage::Enroll {
                        command: crate::settings::enrollment_command(
                            &id.display(),
                            &format!("{} CLI", crate::prefs::system_computer_name()),
                        ),
                        detail: error,
                    });
                }
                Err(Stage::Error(error))
            })();
            Msg::Editor(Box::new(Update::Opened { intent, result }))
        });
        held
    }

    /// The launch finished.
    pub fn opened(&mut self, cx: &mut Cx, mut intent: Intent, result: Result<(), Stage>) -> Opened {
        let release = intent.target.clone();
        if cx.host(&intent.target.host).is_none_or(|h| h.generation() != intent.generation) {
            // Only this launch's sheet closes: a newer one is not this answer's to end.
            if self.intent.as_ref().is_some_and(|i| i.target == intent.target && i.generation == intent.generation) {
                self.intent = None;
            }
            return Opened { release, refresh: None };
        }
        let refresh = Some(intent.target.host.clone());
        match result {
            Ok(()) => {
                let id = intent.editor.id().to_owned();
                cx.patch_prefs(|p| p.last_box_editor = Some(id));
                self.intent = None;
            }
            Err(stage) => {
                intent.stage = stage;
                self.intent = Some(intent);
            }
        }
        Opened { release, refresh }
    }
}

fn can_start_or_open(b: &Sandbox) -> bool {
    b.is_running() || b.runtime.state == "ready" && matches!(b.lifecycle(), Lifecycle::Stopped | Lifecycle::Paused)
}
