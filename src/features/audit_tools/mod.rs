//! Workspace audit history and tool sessions. All I/O runs through Jobs.

use crate::api::{Api, Recording};
use crate::app::{BoxRef, Msg, Presence};
use crate::client::{AuditPage, ClientError, Result, ToolList};
use crate::cx::{Cx, Effect, View};
use crate::model::{Exec, Screen};
use crate::prefs::Prefs;
use rune::TextEdit;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

mod audit;
mod tools;

pub use audit::{Audit, BodyPreview, Part};
pub use tools::{Session, Tools};

pub(crate) use tools::{checked_session, session_screen};

const AUDIT_LIMIT: usize = 32 << 20;
const RECORD_LIMIT: usize = 50_000;
const BODY_PREVIEW: usize = 1 << 20;
const FOLLOW: f64 = 3.0;
const DEBOUNCE: f64 = 0.18;

#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    box_: BoxRef,
    generation: u64,
    presentation: u64,
}

#[derive(Default)]
pub struct WorkspaceExtras {
    pub(crate) audit: Option<Box<Audit>>,
    pub(crate) tools: Option<Box<Tools>>,
    pub(crate) session: Option<Session>,
    ticket: u64,
}

impl Update {
    /// The connection a read was asked of. An export saved a file on the server's say-so, and its
    /// outcome is said whichever connection brings it.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        let (Update::Audit(scope, _)
        | Update::Body(scope, ..)
        | Update::Tools(scope, _)
        | Update::Session(scope, _)
        | Update::SessionScreen(scope, _)) = self
        else {
            return None;
        };
        Some((&scope.box_.host, scope.generation))
    }
}

pub enum Update {
    Audit(Scope, Result<AuditPage>),
    Body(Scope, String, Part, Result<String>),
    Export(Scope, Result<String>),
    Tools(Scope, Result<ToolList>),
    Session(Scope, Result<Box<Exec>>),
    SessionScreen(Scope, Result<Screen>),
}

impl WorkspaceExtras {
    fn new_scope(&mut self, cx: &Cx) -> Option<Scope> {
        let target = cx.selected().cloned()?;
        let h = cx.host(&target.host).filter(|h| h.connection().is_connected())?;
        let generation = h.generation();
        self.ticket += 1;
        Some(Scope { box_: target, generation, presentation: self.ticket })
    }

    fn api(&self, cx: &Cx, scope: &Scope) -> Option<Api> {
        if cx.selected() != Some(&scope.box_) {
            return None;
        }
        let h = cx
            .host(&scope.box_.host)
            .filter(|h| h.connection().is_connected() && h.generation() == scope.generation)?;
        h.api()
    }

    pub fn open_audit(&mut self, cx: &mut Cx) {
        let Some(scope) = self.new_scope(cx) else { return };
        self.session = None;
        self.audit = Some(Box::new(Audit {
            scope,
            records: Vec::new(),
            query: TextEdit::new(""),
            pending_query: String::new(),
            search: String::new(),
            search_at: None,
            source: "All".into(),
            selected: None,
            follow: true,
            loading: false,
            last_read: None,
            next_poll: cx.now,
            before: BTreeMap::new(),
            since: BTreeMap::new(),
            after: BTreeMap::new(),
            missing: Vec::new(),
            limited: Vec::new(),
            retention_limited: false,
            error: None,
            body: None,
            export_status: None,
        }));
        cx.emit(Effect::ShowTerminals);
        self.read_audit(cx, false);
    }

    pub fn read_audit(&mut self, cx: &mut Cx, older: bool) {
        let Some(audit) = self.audit.as_ref().filter(|a| !a.loading && (!older || a.can_load_older())) else {
            return;
        };
        let scope = audit.scope.clone();
        let Some(api) = self.api(cx, &scope) else { return };
        let payload =
            if older { json!({"before":audit.before}) } else { json!({"since":audit.since,"after":audit.after}) };
        let audit = self.audit.as_mut().unwrap();
        audit.loading = true;
        audit.error = None;
        cx.spawn(move || {
            let result = api.audit(&scope.box_.id, payload).map_err(ClientError::from);
            Msg::Extra(Update::Audit(scope, result))
        });
    }

    pub fn select_audit_record(&mut self, id: String) {
        if let Some(audit) = &mut self.audit
            && audit.selected.as_ref() != Some(&id)
        {
            audit.selected = Some(id);
            audit.body = None;
            audit.export_status = None;
        }
    }

    fn recording(&self, cx: &Cx, part: Part) -> Option<(Scope, Api, Recording, String)> {
        let audit = self.audit.as_ref()?;
        let record = audit.record().filter(|r| r.source == "HTTP")?;
        let api = self.api(cx, &audit.scope)?;
        let recording = Recording {
            box_id: audit.scope.box_.id.clone(),
            part: part.id().to_owned(),
            request_id: record.record_id.clone()?,
            pool_id: record.pool_id.clone()?,
        };
        Some((audit.scope.clone(), api, recording, record.id.clone()))
    }

    pub fn read_audit_body(&mut self, cx: &mut Cx, part: Part) {
        let Some((scope, api, recording, id)) = self.recording(cx, part) else { return };
        self.audit.as_mut().unwrap().body = Some(BodyPreview { id: id.clone(), part, value: None });
        cx.spawn(move || {
            let result = api.audit_recording(&recording, false).map_err(ClientError::from).map(|recording| {
                let data = recording.bytes;
                let mut text = String::from_utf8_lossy(&data[..data.len().min(BODY_PREVIEW)]).into_owned();
                if data.len() > BODY_PREVIEW {
                    text.push_str("\n[Preview limited to 1 MiB]");
                }
                if let Some(size) = recording.truncated_from {
                    text.push_str(&format!("\n[Pool recording was truncated from {size} bytes]"));
                }
                text
            });
            Msg::Extra(Update::Body(scope, id, part, result))
        });
    }

    pub fn save_audit_body(&mut self, cx: &mut Cx, part: Part, record: &str, path: PathBuf) {
        let Some((scope, api, recording, _)) = self.recording(cx, part).filter(|(_, _, _, id)| id == record) else {
            return;
        };
        self.audit.as_mut().unwrap().export_status = Some("Exporting recording…".into());
        cx.spawn(move || {
            let result = api.audit_recording(&recording, true).map_err(ClientError::from).and_then(|recording| {
                write_recording(&path, &recording.bytes)
                    .map_err(|e| ClientError::new(format!("Couldn’t export recording: {e}")))?;
                let mut message = format!("Exported {} bytes.", recording.bytes.len());
                if let Some(size) = recording.truncated_from {
                    message
                        .push_str(&format!(" The pool retained only part of this recording (original: {size} bytes)."));
                }
                Ok(message)
            });
            Msg::Extra(Update::Export(scope, result))
        });
    }

    pub fn open_tools(&mut self, cx: &mut Cx) {
        if self.tools.is_some() {
            return;
        }
        let Some(scope) = self.new_scope(cx) else { return };
        let Some(api) = self.api(cx, &scope) else { return };
        self.tools = Some(Box::new(Tools {
            scope: scope.clone(),
            tools: Vec::new(),
            base: TextEdit::new(""),
            head: TextEdit::new(""),
            advanced: false,
            loading: true,
            busy: false,
            error: None,
            then_open: None,
        }));
        cx.spawn(move || {
            let result = api.tools(&scope.box_.id).map_err(ClientError::from);
            Msg::Extra(Update::Tools(scope, result))
        });
    }

    /// Opens `tool` in a session, as picking it in the Tools sheet does: the sheet opens, and the
    /// tool launches once the catalog has it. A tool the catalog doesn't offer leaves the sheet open.
    pub fn open_tool_now(&mut self, cx: &mut Cx, tool: &str) {
        self.open_tools(cx);
        let Some(tools) = self.tools.as_mut() else { return };
        if tools.loading {
            tools.then_open = Some(tool.to_owned());
        } else {
            self.launch_tool(cx, Some(tool), false);
        }
    }

    pub fn close_tools(&mut self) {
        if self.tools.as_ref().is_some_and(|t| !t.busy) {
            self.tools = None;
        }
    }

    pub fn launch_tool(&mut self, cx: &mut Cx, tool: Option<&str>, review: bool) {
        let Some(tools) = self.tools.as_ref().filter(|t| !t.busy && !t.loading) else { return };
        if !cx.view().selected_box().is_some_and(|(_, b)| b.is_running()) {
            self.tools.as_mut().unwrap().error = Some("Select a running task.".into());
            return;
        }
        if review && !tools.can_review() {
            return;
        }
        if tool.is_some_and(|id| !tools.tools.iter().any(|t| t.id == id && t.available())) {
            return;
        }
        let scope = tools.scope.clone();
        let Some(api) = self.api(cx, &scope) else { return };
        let tool = tool.map(str::to_owned);
        let review = review.then(|| (tools.base.text.trim().to_owned(), tools.head.text.trim().to_owned()));
        let tools = self.tools.as_mut().unwrap();
        tools.busy = true;
        tools.error = None;
        cx.spawn(move || {
            let review = review.as_ref().map(|(base, head)| (base.as_str(), head.as_str()));
            let opened = match &tool {
                Some(tool) => api.open_tool(&scope.box_.id, tool, review),
                None => api.new_agent(&scope.box_.id, review),
            };
            let result = checked_session(opened.map_err(ClientError::from));
            Msg::Extra(Update::Session(scope, result))
        });
    }

    pub fn read_session_screen(&mut self, cx: &mut Cx) {
        let Some(session) = self.session.as_ref() else { return };
        let scope = session.scope.clone();
        let Some(api) = self.api(cx, &scope) else { return };
        if let Some((box_id, exec)) = self.session.as_mut().unwrap().request_screen() {
            cx.spawn(move || Msg::Extra(Update::SessionScreen(scope, session_screen(&api, &box_id, &exec))));
        }
    }

    pub fn apply(&mut self, cx: &mut Cx, update: Update) {
        let scope = match &update {
            Update::Audit(scope, _)
            | Update::Body(scope, ..)
            | Update::Export(scope, _)
            | Update::Tools(scope, _)
            | Update::Session(scope, _)
            | Update::SessionScreen(scope, _) => scope,
        };
        if let Update::Export(scope, result) = update {
            let (message, is_error) = match result {
                Ok(message) => (message, false),
                Err(e) => (e.message, true),
            };
            if let Some(audit) = self.audit.as_mut().filter(|audit| audit.scope == scope) {
                audit.export_status = Some(message.clone());
            }
            cx.notice(message, is_error);
            return;
        }
        if self.api(cx, scope).is_none() {
            return;
        }
        match update {
            Update::Audit(scope, result) => {
                let Some(audit) = self.audit.as_mut().filter(|a| a.scope == scope) else { return };
                audit.loading = false;
                audit.next_poll = cx.now + FOLLOW;
                match result {
                    Ok(page) => {
                        audit.last_read = Some(std::time::SystemTime::now());
                        audit.merge(page);
                    }
                    Err(e) => audit.error = Some(e.message),
                }
            }
            Update::Body(scope, id, part, result) => {
                if let Some(body) = self
                    .audit
                    .as_mut()
                    .filter(|a| a.scope == scope)
                    .and_then(|a| a.body.as_mut())
                    .filter(|b| b.id == id && b.part == part)
                {
                    body.value = Some(result);
                }
            }
            Update::Tools(scope, result) => {
                let Some(tools) = self.tools.as_mut().filter(|t| t.scope == scope) else { return };
                tools.loading = false;
                match result {
                    Ok(list) if list.observed_at.is_none() => tools.tools = list.tools,
                    Ok(_) => tools.error = Some("Live tool catalog unavailable.".into()),
                    Err(e) => tools.error = Some(e.message),
                }
                if let Some(tool) = tools.then_open.take().filter(|_| tools.error.is_none()) {
                    self.launch_tool(cx, Some(&tool), false);
                }
            }
            Update::Session(scope, result) => {
                let Some(tools) = self.tools.as_mut().filter(|t| t.scope == scope) else { return };
                tools.busy = false;
                match result {
                    Ok(exec) => {
                        self.tools = None;
                        self.audit = None;
                        self.session =
                            Some(Session::new(scope.box_, scope.generation, scope.presentation, *exec, cx.now));
                        cx.emit(Effect::ShowTerminals);
                        self.read_session_screen(cx);
                    }
                    Err(e) => tools.error = Some(e.message),
                }
            }
            Update::SessionScreen(scope, result) => {
                let Some(session) = self.session.as_mut().filter(|s| s.scope == scope) else { return };
                session.apply_screen(result, cx.now);
            }
            Update::Export(..) => unreachable!(),
        }
    }

    fn current(&self, cx: &Cx, scope: &Scope) -> bool {
        self.api(cx, scope).is_some()
    }

    /// `drawn`: the audit pane is on screen, so it follows new events. `polling`: so is a session's
    /// screen, and it is read again.
    pub fn tick(&mut self, cx: &mut Cx, drawn: bool, polling: bool) -> bool {
        let mut changed = false;
        if self.audit.as_ref().is_some_and(|a| !self.current(cx, &a.scope)) {
            self.audit = None;
            changed = true;
        }
        if self.tools.as_ref().is_some_and(|t| !self.current(cx, &t.scope)) {
            self.tools = None;
            changed = true;
        }
        if self.session.as_ref().is_some_and(|session| !self.current(cx, &session.scope)) {
            self.session = None;
            changed = true;
        }
        let follow_allowed = Self::follow_allowed(cx.prefs(), cx.presence());
        if let Some(a) = &mut self.audit {
            if a.pending_query != a.query.text {
                a.pending_query.clone_from(&a.query.text);
                a.search_at = Some(cx.now + DEBOUNCE);
            }
            if a.search_at.is_some_and(|at| at <= cx.now) {
                a.search_at = None;
                a.search = a.pending_query.trim().to_lowercase();
                a.reconcile_selection();
                changed = true;
            }
            if drawn && a.follow && !a.loading && a.next_poll <= cx.now && follow_allowed {
                self.read_audit(cx, false);
                changed = true;
            }
        }
        if polling && self.session.as_ref().and_then(Session::screen_wake).is_some_and(|at| at <= cx.now) {
            self.read_session_screen(cx);
        }
        changed
    }

    fn follow_allowed(prefs: &Prefs, presence: Presence) -> bool {
        !prefs.discobox_refresh_policy.manual && presence != Presence::Hidden
    }

    pub fn wake(&self, view: &View, drawn: bool, polling: bool) -> Option<f64> {
        let mut next = f64::INFINITY;
        if let Some(a) = &self.audit {
            next = next.min(a.search_at.unwrap_or(f64::INFINITY));
            if a.pending_query != a.query.text {
                next = next.min(view.now);
            }
            if drawn && a.follow && !a.loading && Self::follow_allowed(view.prefs, view.presence) {
                next = next.min(a.next_poll);
            }
        }
        if polling && let Some(at) = self.session.as_ref().and_then(Session::screen_wake) {
            next = next.min(at);
        }
        next.is_finite().then_some(next)
    }
}

fn write_recording(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = path.parent().filter(|dir| !dir.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(parent)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    Ok(())
}
