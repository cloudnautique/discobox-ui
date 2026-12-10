//! Editor launch confirmation and navigation for links received from the OS.

use super::{BoxRef, Connection, Msg, State};
use crate::client::{Operation, Request, SharedClient, decode};
use crate::editor::{self, CliFailure, Editor};
use crate::model::{Lifecycle, Sandbox, SandboxList};
use crate::net::{endpoint::Endpoint, peerid::PeerId};
use std::path::PathBuf;

#[derive(Clone)]
pub struct Intent {
    pub target: BoxRef,
    pub title: String,
    pub computer: String,
    pub editor: Editor,
    pub launcher: PathBuf,
    generation: u64,
    project: String,
    pub cli: Option<PathBuf>,
    pub stage: Stage,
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
    pub intent: Option<Intent>,
    pub installed: Vec<Editor>,
    pub revision: u64,
    discovery_id: u64,
    discovering: bool,
    discovered: bool,
    pending_open: Option<PendingOpen>,
    discovery_prefs: DiscoveryPrefs,
    launchers: Vec<(Editor, PathBuf)>,
    cli: Option<PathBuf>,
    pub link_error: Option<String>,
    pub link_input: Option<rune::TextEdit>,
    link: Option<LinkRequest>,
    link_ticket: u64,
}

struct PendingOpen {
    target: BoxRef,
    generation: u64,
    editor: Editor,
}

impl EditorState {
    pub fn looking_for_editors(&self) -> bool {
        !self.discovered
    }
}

#[derive(Default, PartialEq)]
struct DiscoveryPrefs {
    apps: std::collections::BTreeMap<String, String>,
    cli: Option<String>,
}

#[derive(Clone)]
struct Link {
    box_id: String,
    server: Option<Endpoint>,
}

struct LinkRequest {
    number: u64,
    link: Link,
    source: Option<BoxRef>,
    reader: Option<String>,
    reading: bool,
}

struct Candidate {
    host: String,
    address: String,
    name: String,
    generation: u64,
    project: String,
    client: SharedClient,
    ids: Vec<String>,
}

pub struct Destination {
    host: String,
    generation: u64,
    id: String,
    found: Option<Box<Sandbox>>,
}

pub enum Update {
    Discovered { id: u64, launchers: Vec<(Editor, PathBuf)>, cli: Option<PathBuf> },
    Opened { intent: Intent, result: Result<(), Stage> },
    Link { number: u64, source: Option<BoxRef>, result: Result<Destination, String> },
    Registered(Result<(), String>),
}

impl State {
    pub(crate) fn discover_editors(&mut self, force: bool) {
        let prefs =
            DiscoveryPrefs { apps: self.prefs.editor_apps.clone(), cli: self.prefs.editor_discobox_cli.clone() };
        if self.editor.discovery_prefs == prefs && (!force || self.editor.discovering) {
            return;
        }
        self.editor.discovery_prefs = prefs;
        self.editor.discovering = true;
        self.editor.discovery_id = self.editor.discovery_id.wrapping_add(1);
        let id = self.editor.discovery_id;
        let prefs = self.prefs.clone();
        self.jobs.spawn(move || {
            let launchers = Editor::ALL.into_iter().filter_map(|e| e.find(&prefs).map(|path| (e, path))).collect();
            let cli = editor::find_cli(&prefs);
            Msg::Editor(Box::new(Update::Discovered { id, launchers, cli }))
        });
    }

    pub(super) fn apply_editor_discovery(
        &mut self,
        id: u64,
        launchers: Vec<(Editor, PathBuf)>,
        cli: Option<PathBuf>,
    ) -> bool {
        if id != self.editor.discovery_id {
            return false;
        }
        self.editor.discovering = false;
        let installed: Vec<_> = launchers.iter().map(|(editor, _)| *editor).collect();
        let changed = self.editor.looking_for_editors() || self.editor.installed != installed;
        self.editor.discovered = true;
        if changed {
            self.editor.revision = self.editor.revision.wrapping_add(1);
        }
        self.editor.installed = installed;
        self.editor.launchers = launchers;
        self.editor.cli = cli;
        if let Some(pending) = self.editor.pending_open.take()
            && self.selected.as_ref() == Some(&pending.target)
            && self.host(&pending.target.host).is_some_and(|h| h.generation == pending.generation)
            && self.can_open_editor()
        {
            self.begin_editor(pending.editor);
            return true;
        }
        changed
    }

    pub(crate) fn demo_editor_confirmation(&mut self, stage: Stage) {
        let Some((h, b)) = self.selected_box().filter(|(h, _)| h.is_demo()) else { return };
        self.editor.intent = Some(Intent {
            target: BoxRef::new(&h.id, &b.id),
            title: b.title().into(),
            computer: h.name.clone(),
            editor: Editor::VSCode,
            launcher: PathBuf::new(),
            generation: h.generation,
            project: h.project_id.clone().unwrap_or_default(),
            cli: None,
            stage,
        });
    }

    pub fn editor_modal(&self) -> bool {
        self.editor.intent.is_some() || self.editor.link_error.is_some() || self.editor.link_input.is_some()
    }

    pub fn can_open_editor(&self) -> bool {
        self.selected_box().is_some_and(|(h, b)| {
            !h.is_demo()
                && h.connection.is_connected()
                && h.project_id.is_some()
                && h.editor_server.is_some()
                && !self.selected.as_ref().is_some_and(|id| self.is_pending(id))
                && !b.is_archived()
                && !b.is_transitioning()
                && can_start_or_open(b)
                && self.editor.intent.is_none()
        })
    }

    pub fn begin_editor(&mut self, chosen: Editor) {
        if !self.can_open_editor() {
            return;
        }
        let Some((h, b)) = self.selected_box() else { return };
        let Some((_, program)) = self.editor.launchers.iter().find(|(editor, _)| *editor == chosen) else {
            if self.editor.looking_for_editors() || self.editor.discovering {
                self.editor.pending_open =
                    Some(PendingOpen { target: BoxRef::new(&h.id, &b.id), generation: h.generation, editor: chosen });
                self.discover_editors(true);
            } else {
                self.notice = Some((
                    format!("{} was not found. Use Locate Editor… to choose its launcher.", chosen.name()),
                    true,
                ));
            }
            return;
        };
        let (Some(server), Some(project)) = (&h.editor_server, &h.project_id) else { return };
        let cli = self.editor.cli.clone();
        let stage = if server.direct_only {
            Stage::Error(
                "The Discobox CLI cannot enforce this connection’s direct-only Iroh setting for editor SSH sessions."
                    .into(),
            )
        } else if cli.is_none() {
            Stage::Locate
        } else if !editor::ssh_configured(&self.prefs) {
            Stage::Ssh
        } else if !b.is_running() {
            Stage::Start
        } else {
            Stage::Running
        };
        self.editor.intent = Some(Intent {
            target: BoxRef::new(&h.id, &b.id),
            title: b.title().into(),
            computer: h.name.clone(),
            editor: chosen,
            launcher: program.clone(),
            generation: h.generation,
            project: project.clone(),
            cli,
            stage: stage.clone(),
        });
        self.editor.pending_open = None;
        if matches!(stage, Stage::Running) {
            self.send_editor(false);
        }
    }

    pub fn editor_located_cli(&mut self, path: PathBuf) {
        let Some(intent) = &mut self.editor.intent else { return };
        if !matches!(intent.stage, Stage::Locate) {
            return;
        }
        let Some(path) = editor::valid_cli(path) else {
            intent.stage = Stage::InvalidCli;
            return;
        };
        self.prefs.editor_discobox_cli = Some(path.to_string_lossy().into_owned());
        intent.cli = Some(path);
        self.prefs_changed();
        self.advance_editor();
    }

    pub fn editor_ssh_ready(&mut self) {
        if self.editor.intent.as_ref().is_some_and(|i| matches!(i.stage, Stage::Ssh)) {
            self.prefs.editor_ssh_configured = true;
            self.prefs_changed();
            self.advance_editor();
        }
    }

    fn advance_editor(&mut self) {
        let Some(intent) = self.editor.intent.as_ref() else { return };
        let running = self.find_box(&intent.target).is_some_and(Sandbox::is_running);
        if !editor::ssh_configured(&self.prefs) {
            self.editor.intent.as_mut().unwrap().stage = Stage::Ssh;
        } else if !running {
            self.editor.intent.as_mut().unwrap().stage = Stage::Start;
        } else {
            self.send_editor(false);
        }
    }

    pub fn editor_start_and_open(&mut self) {
        if self.editor.intent.as_ref().is_some_and(|i| matches!(i.stage, Stage::Start)) {
            self.send_editor(true);
        }
    }

    pub fn dismiss_editor(&mut self) {
        if self.editor.intent.as_ref().is_some_and(|i| !matches!(i.stage, Stage::Running)) {
            self.editor.intent = None;
        }
    }

    fn send_editor(&mut self, allow_start: bool) {
        let Some(mut intent) = self.editor.intent.clone() else { return };
        let host = self.host(&intent.target.host).filter(|h| {
            !h.is_demo()
                && h.connection.is_connected()
                && h.generation == intent.generation
                && h.project_id.as_deref() == Some(intent.project.as_str())
                && !self.is_pending(&intent.target)
        });
        let current = host.and_then(|h| Some((h, h.find(&intent.target.id)?, h.editor_server.as_ref()?.clone())));
        let Some((h, b, server)) = current.filter(|(_, b, server)| {
            !server.direct_only
                && !b.is_archived()
                && !b.is_transitioning()
                && (b.is_running() || allow_start && can_start_or_open(b))
        }) else {
            self.editor.intent.as_mut().unwrap().stage =
                Stage::Error("The box or its connection changed. Check its current state and try again.".into());
            return;
        };
        let Some(cli) = intent.cli.clone() else { return };
        let client = h.client.clone();
        let candidates = editor::cli_candidates(&self.prefs);
        let start = !b.is_running();
        let args =
            editor::arguments(intent.editor, &intent.launcher, &server.address, &intent.project, &intent.target.id);
        if start {
            self.pending_actions.push((intent.target.clone(), "editor-start".into()));
        }
        intent.stage = Stage::Running;
        self.editor.intent = Some(intent.clone());
        self.jobs.spawn(move || {
            let result = (|| {
                if start {
                    client
                        .perform(
                            &Request::new(Operation::BoxAction)
                                .project(&intent.project)
                                .sandbox(&intent.target.id)
                                .action("start"),
                        )
                        .map_err(|e| Stage::Error(e.message))?;
                    let boxes: SandboxList = client
                        .perform(&Request::new(Operation::Sandboxes).project(&intent.project))
                        .and_then(|body| decode(Operation::Sandboxes, &body))
                        .map_err(|e| Stage::Error(e.message))?;
                    if !boxes.sandboxes.iter().any(|b| b.id == intent.target.id && b.is_running()) {
                        return Err(Stage::Error(
                            "The box is still starting. Open it in the editor once it is running.".into(),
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
    }

    pub fn receive_box_link(&mut self, raw: &str) {
        self.editor.link = None;
        self.editor.link_error = None;
        let Ok(link) = parse_link(raw) else {
            self.editor.link_error = Some("This is not a supported Discobox box link.".into());
            return;
        };
        self.editor.link_ticket += 1;
        self.editor.link = Some(LinkRequest {
            number: self.editor.link_ticket,
            link,
            source: self.selected.clone(),
            reader: self.active_host().map(|h| h.id.clone()),
            reading: false,
        });
        self.tick_box_link();
    }

    pub(super) fn tick_box_link(&mut self) -> bool {
        let Some(pending) = self.editor.link.as_ref().filter(|p| !p.reading) else { return false };
        let connected: Vec<_> = self
            .hosts
            .iter()
            .filter(|h| h.connection.is_connected() && h.loaded)
            .filter_map(|h| {
                Some(Candidate {
                    host: h.id.clone(),
                    address: h.address.clone(),
                    name: h.name.clone(),
                    generation: h.generation,
                    project: h.project_id.clone()?,
                    client: h.client.clone(),
                    ids: h.boxes.iter().filter(|b| b.status() != "Deleted").map(|b| b.id.clone()).collect(),
                })
            })
            .collect();
        let loading = self
            .hosts
            .iter()
            .any(|h| matches!(h.connection, Connection::Connecting) || h.connection.is_connected() && !h.loaded);
        if loading && (connected.is_empty() || pending.link.server.is_some()) {
            return false;
        }
        let reader = pending.reader.as_ref().or_else(|| connected.first().map(|h| &h.host));
        if loading && pending.link.server.is_none() && !connected.iter().any(|h| Some(&h.host) == reader) {
            return false;
        }
        let chosen = reader.cloned();
        let number = pending.number;
        let link = pending.link.clone();
        let source = pending.source.clone();
        self.editor.link.as_mut().unwrap().reading = true;
        self.jobs.spawn(move || {
            let result = resolve_link(&link, chosen.as_deref(), connected);
            Msg::Editor(Box::new(Update::Link { number, source, result }))
        });
        true
    }

    pub(super) fn apply_editor(&mut self, update: Update) {
        match update {
            Update::Discovered { .. } => unreachable!("handled by State::apply"),
            Update::Opened { mut intent, result } => {
                self.pending_actions.retain(|(target, kind)| target != &intent.target || kind != "editor-start");
                if self.host(&intent.target.host).is_none_or(|h| h.generation != intent.generation) {
                    self.editor.intent = None;
                    return;
                }
                self.refresh_host(&intent.target.host);
                match result {
                    Ok(()) => {
                        self.prefs.last_box_editor = Some(intent.editor.id().into());
                        self.prefs_changed();
                        self.editor.intent = None;
                    }
                    Err(stage) => {
                        intent.stage = stage;
                        self.editor.intent = Some(intent);
                    }
                }
            }
            Update::Link { number, source, result } => {
                if self.editor.link.as_ref().is_none_or(|p| p.number != number) {
                    return;
                }
                self.editor.link = None;
                if source.is_some() && source != self.selected {
                    return;
                }
                match result {
                    Err(e) => self.editor.link_error = Some(e),
                    Ok(Destination { host, generation, id, found }) => {
                        let Some(h) = self
                            .edit_host_inventory(&host)
                            .filter(|h| h.generation == generation && h.connection.is_connected())
                        else {
                            return;
                        };
                        if h.find(&id).is_none()
                            && let Some(b) = found
                        {
                            h.boxes.push(*b);
                        }
                        if h.find(&id).is_none() {
                            return;
                        }
                        let target = BoxRef::new(&host, &id);
                        if self.prefs.scope.as_ref().is_some_and(|s| s != &host) {
                            self.set_scope(None);
                        }
                        if self.managers_shell() {
                            if self.details_showing() && !self.prefs.panel_docked {
                                self.shell.panel.open = false;
                            }
                        } else {
                            self.prefs.inspector_open = false;
                            self.prefs_changed();
                        }
                        self.show_lead(target, false);
                        if let Some(handle) = editor::handle() {
                            handle.focus();
                        }
                    }
                }
            }
            Update::Registered(result) => {
                self.notice = Some(match result {
                    Ok(()) => ("Discobox is set to open box links.".into(), false),
                    Err(e) => (format!("Couldn’t register box links: {e}"), true),
                });
            }
        }
    }

    pub fn register_box_links(&mut self) {
        if self.is_demo() {
            self.notice = Some(("Box link registration is available outside Demo.".into(), false));
            return;
        }
        #[cfg(target_os = "linux")]
        self.jobs.spawn(|| Msg::Editor(Box::new(Update::Registered(editor::register_linux()))));
        #[cfg(not(target_os = "linux"))]
        if let Some(handle) = editor::handle() {
            self.jobs.spawn(move || {
                let result = crate::net::transport::runtime().block_on(async {
                    for scheme in editor::SCHEMES {
                        handle.register_url_scheme(scheme).await.map_err(|e| e.to_string())?;
                    }
                    Ok(())
                });
                Msg::Editor(Box::new(Update::Registered(result)))
            });
        }
    }
}

fn can_start_or_open(b: &Sandbox) -> bool {
    b.is_running() || b.runtime.state == "ready" && matches!(b.lifecycle(), Lifecycle::Stopped | Lifecycle::Paused)
}

fn parse_link(raw: &str) -> Result<Link, ()> {
    if raw.len() > 8192 || raw.chars().any(char::is_control) {
        return Err(());
    }
    let mut url = url::Url::parse(raw).map_err(|_| ())?;
    if !editor::SCHEMES.contains(&url.scheme())
        || url.fragment().is_some()
        || url.password().is_some()
        || !url.username().is_empty()
    {
        return Err(());
    }
    let path = url.path().strip_prefix('/').ok_or(())?;
    if path.is_empty() || path.len() > 256 || !path.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
    {
        return Err(());
    }
    let box_id = path.to_string();
    let server = if url.host_str().is_none() {
        if url.scheme() != "discobox" || url.query().is_some() {
            return Err(());
        }
        None
    } else {
        url.set_path("");
        Some(Endpoint::parse(url.as_str()).map_err(|_| ())?)
    };
    Ok(Link { box_id, server })
}

fn address_key(endpoint: Endpoint) -> String {
    match endpoint {
        Endpoint::Named { name, .. } => format!("https://{name}"),
        Endpoint::Http(raw) => url::Url::parse(&raw)
            .ok()
            .filter(|url| {
                url.password().is_none()
                    && url.username().is_empty()
                    && url.query().is_none()
                    && url.fragment().is_none()
            })
            .map_or_else(String::new, |url| url.as_str().trim_end_matches('/').to_string()),
        other => other.key(),
    }
}

fn resolve_link(link: &Link, reader: Option<&str>, candidates: Vec<Candidate>) -> Result<Destination, String> {
    let matches: Vec<_> = if let Some(server) = &link.server {
        let key = address_key(server.clone());
        let mut matches: Vec<_> = candidates
            .iter()
            .filter(|host| {
                !key.is_empty()
                    && Endpoint::parse(&host.address).ok().is_some_and(|candidate| address_key(candidate) == key)
            })
            .collect();
        if matches.is_empty()
            && let Endpoint::Iroh { peer, .. } = server
        {
            matches = std::thread::scope(|scope| {
                let checks: Vec<_> = candidates
                    .iter()
                    .map(|h| {
                        (
                            h,
                            scope.spawn(move || {
                                h.client
                                    .perform(&Request::new(Operation::ServerPeer))
                                    .ok()
                                    .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
                                    .and_then(|value| value["peerId"].as_str().and_then(|id| PeerId::parse(id).ok()))
                                    .is_some_and(|id| id.key() == peer.key())
                            }),
                        )
                    })
                    .collect();
                checks.into_iter().filter_map(|(host, check)| check.join().unwrap_or(false).then_some(host)).collect()
            });
        }
        matches
    } else {
        candidates.iter().filter(|h| Some(h.host.as_str()) == reader).collect()
    };
    let [host] = matches.as_slice() else {
        return Err(if matches.is_empty() {
            "This box link names a computer that is not connected. Add or connect to it in Settings → Connections, then open the link again."
        } else {
            "More than one connected computer matches this link. Disconnect the duplicate connection and try again."
        }.into());
    };
    let destination =
        |id: String, found| Destination { host: host.host.clone(), generation: host.generation, id, found };
    let prefix_error = || "This box ID prefix matches several boxes. Use the complete box link.".to_string();
    if let Some(id) = host.ids.iter().find(|id| *id == &link.box_id) {
        return Ok(destination(id.clone(), None));
    }
    let known: Vec<_> = host.ids.iter().filter(|id| id.starts_with(&link.box_id)).collect();
    match known.as_slice() {
        [id] => return Ok(destination((*id).clone(), None)),
        [] => {}
        _ => return Err(prefix_error()),
    }
    let unavailable = || {
        format!(
            "This box is not available in the current project on {}. It may have been purged, or its list could not be refreshed.",
            host.name
        )
    };
    let boxes: SandboxList = host
        .client
        .perform(&Request::new(Operation::Sandboxes).project(&host.project))
        .and_then(|body| decode(Operation::Sandboxes, &body))
        .map_err(|_| unavailable())?;
    let mut boxes: Vec<_> =
        boxes.sandboxes.into_iter().filter(|b| b.status() != "Deleted" && b.id.starts_with(&link.box_id)).collect();
    if let Some(exact) = boxes.iter().position(|b| b.id == link.box_id) {
        let b = boxes.swap_remove(exact);
        return Ok(destination(b.id.clone(), Some(Box::new(b))));
    }
    if boxes.len() > 1 {
        return Err(prefix_error());
    }
    let b = boxes.pop().ok_or_else(unavailable)?;
    Ok(destination(b.id.clone(), Some(Box::new(b))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_parser_accepts_local_and_remote_and_rejects_credentials_or_nested_paths() {
        assert!(parse_link("discobox:///sbx_local").unwrap().server.is_none());
        let remote = parse_link("discobox+https://example.test:443/sbx_remote").unwrap();
        assert_eq!(address_key(remote.server.unwrap()), "https://example.test");
        for raw in [
            "discobox://user:token@example.test/sbx_x",
            "discobox:///sbx_x/elsewhere",
            "discobox:///%2Fetc",
            "discobox:///sbx_x?addr=127.0.0.1:5",
            "https://example.test/sbx_x",
        ] {
            assert!(parse_link(raw).is_err(), "{raw}");
        }
    }
}

#[cfg(test)]
mod discovery_tests {
    use super::*;

    fn editor_fixture() -> State {
        use crate::app::Host;
        use crate::client::{Client, Result};
        use std::sync::Arc;

        struct Fixture;
        impl Client for Fixture {
            fn perform(&self, _: &Request) -> Result<Vec<u8>> {
                panic!("editor discovery must not contact a server");
            }
        }

        let mut host = Host::new("fixture", "Fixture", "https://fixture.invalid", false, Arc::new(Fixture));
        host.connection = Connection::Connected;
        host.project_id = Some("project".into());
        host.editor_server = Some(editor::Server {
            address: host.address.clone(),
            remote: false,
            relays: String::new(),
            direct_only: false,
        });
        host.boxes.push(
            serde_json::from_value(serde_json::json!({
                "id": "box",
                "displayName": "Fixture box",
                "runtime": {"displayState":"running","state":"ready","runtimeState":"running"},
            }))
            .unwrap(),
        );
        let mut state = State::new(vec![host], Default::default());
        state.jobs.set_inline(true);
        state.selected = Some(BoxRef::new("fixture", "box"));
        state
    }

    #[test]
    fn editor_open_waits_for_the_first_snapshot() {
        use rune::{Env, Runtime};

        let mut rt = Runtime::new(editor_fixture(), crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        assert!(rt.accessibility_json().to_string().contains("Looking for editors…"));

        rt.state.begin_editor(Editor::Zed);
        assert!(rt.state.editor.intent.is_none());
        let id = rt.state.editor.discovery_id;
        let launcher = PathBuf::from("/fixture/zed");
        assert!(!rt.state.apply_editor_discovery(id.wrapping_sub(1), Vec::new(), None));
        assert!(rt.state.apply_editor_discovery(id, vec![(Editor::Zed, launcher.clone())], None));
        let intent = rt.state.editor.intent.as_ref().unwrap();
        assert_eq!(intent.target, BoxRef::new("fixture", "box"));
        assert_eq!(intent.launcher, launcher);
        assert!(matches!(intent.stage, Stage::Locate));
        rt.invalidate();
        rt.frame(0.0);
        assert!(!rt.accessibility_json().to_string().contains("Looking for editors…"));
    }

    #[test]
    fn an_empty_first_snapshot_finishes_loading_and_reports_the_missing_editor() {
        let mut state = editor_fixture();
        state.begin_editor(Editor::Zed);
        let id = state.editor.discovery_id;
        assert!(state.apply_editor_discovery(id, Vec::new(), None));
        assert!(!state.editor.looking_for_editors());
        assert!(state.editor.pending_open.is_none());
        assert!(state.editor.intent.is_none());
        assert!(state.notice.as_ref().is_some_and(|(message, error)| *error && message.contains("Zed was not found")));
    }

    #[test]
    fn queued_open_is_discarded_if_the_selected_box_changes() {
        let mut state = editor_fixture();
        state.begin_editor(Editor::Zed);
        state.selected = None;
        let id = state.editor.discovery_id;
        state.apply_editor_discovery(id, vec![(Editor::Zed, "/fixture/zed".into())], None);
        assert!(state.editor.intent.is_none());
        assert!(state.editor.pending_open.is_none());
    }

    #[test]
    fn editor_discovery_uses_the_latest_worker_snapshot() {
        let mut state = State::new(Vec::new(), Default::default());
        state.jobs.set_inline(true);
        state.discover_editors(true);
        let first = state.editor.discovery_id;
        state.prefs.editor_apps.insert(Editor::Zed.id().into(), "/configured/Zed".into());
        state.prefs_changed();
        let latest = state.editor.discovery_id;
        assert_ne!(first, latest);
        assert!(state.apply_editor_discovery(latest, vec![(Editor::Zed, "/configured/Zed".into())], None));
        let revision = state.editor.revision;
        assert!(!state.apply_editor_discovery(first, Vec::new(), None));
        assert_eq!(state.editor.installed, [Editor::Zed]);
        assert_eq!(state.editor.revision, revision);
        state.prefs_changed();
        assert_eq!(state.editor.discovery_id, latest);
    }
}
