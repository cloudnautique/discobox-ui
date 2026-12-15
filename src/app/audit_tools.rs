//! Workspace audit history and tool sessions. All I/O runs through Jobs.

use super::{BoxRef, Msg, State};
use crate::api::{Api, Recording};
use crate::client::{AuditPage, AuditRecord, ClientError, Result, Tool, ToolList, valid_ref};
use crate::model::{Exec, Screen};
use rune::TextEdit;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

const AUDIT_LIMIT: usize = 32 << 20;
const RECORD_LIMIT: usize = 50_000;
const BODY_PREVIEW: usize = 1 << 20;
const FOLLOW: f64 = 3.0;
const DEBOUNCE: f64 = 0.18;

#[derive(Clone, Copy, PartialEq)]
pub enum Part {
    Request,
    Response,
    Stream,
}

impl Part {
    pub fn id(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Response => "response",
            Self::Stream => "stream",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Request => "Request body",
            Self::Response => "Response body",
            Self::Stream => "Stream",
        }
    }

    pub fn export_title(self) -> &'static str {
        match self {
            Self::Request => "Request body…",
            Self::Response => "Response body…",
            Self::Stream => "Upgraded stream…",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Scope {
    pub box_: BoxRef,
    generation: u64,
    presentation: u64,
}

pub struct Audit {
    scope: Scope,
    pub records: Vec<AuditRecord>,
    pub query: TextEdit,
    pending_query: String,
    search: String,
    search_at: Option<f64>,
    pub source: String,
    pub selected: Option<String>,
    pub follow: bool,
    pub loading: bool,
    pub last_read: Option<std::time::SystemTime>,
    next_poll: f64,
    before: BTreeMap<String, String>,
    since: BTreeMap<String, String>,
    after: BTreeMap<String, String>,
    pub missing: Vec<String>,
    pub limited: Vec<String>,
    pub retention_limited: bool,
    pub error: Option<String>,
    pub body: Option<BodyPreview>,
    pub export_status: Option<String>,
}

pub struct BodyPreview {
    pub id: String,
    pub part: Part,
    pub value: Option<Result<String>>,
}

impl Audit {
    fn matches(&self, record: &AuditRecord) -> bool {
        (self.source == "All" || record.source == self.source)
            && (self.search.is_empty()
                || record.summary.to_lowercase().contains(&self.search)
                || record.detail.to_lowercase().contains(&self.search))
    }

    pub fn filtered(&self) -> impl Iterator<Item = &AuditRecord> {
        self.records.iter().filter(|record| self.matches(record))
    }

    pub fn filtered_indices(&self) -> Vec<usize> {
        self.records.iter().enumerate().filter(|(_, r)| self.matches(r)).map(|(index, _)| index).collect()
    }

    pub fn record(&self) -> Option<&AuditRecord> {
        let selected = self.selected.as_ref()?;
        self.filtered().find(|record| &record.id == selected)
    }

    pub fn can_load_older(&self) -> bool {
        !self.loading && !self.before.is_empty() && !self.retention_limited
    }

    fn merge(&mut self, page: AuditPage) {
        let mut merged: BTreeMap<_, _> = self.records.drain(..).map(|r| (r.id.clone(), r)).collect();
        for record in page.records {
            merged.insert(record.id.clone(), record);
        }
        self.records = merged.into_values().collect();
        self.records.sort_by(|a, b| b.order.total_cmp(&a.order).then(a.id.cmp(&b.id)));
        let mut bytes = 0;
        let retain = self
            .records
            .iter()
            .take(RECORD_LIMIT)
            .take_while(|r| {
                bytes += r.id.len() + r.detail.len() + r.summary.len() + 256;
                bytes <= AUDIT_LIMIT
            })
            .count();
        if retain < self.records.len() {
            self.retention_limited = true;
            self.records.truncate(retain);
        }
        for (source, before) in page.before {
            let entry = self.before.entry(source).or_insert_with(|| before.clone());
            if crate::activity::parse_server_date(&before) < crate::activity::parse_server_date(entry) {
                *entry = before;
            }
        }
        for (source, since) in page.since {
            let entry = self.since.entry(source).or_insert_with(|| since.clone());
            if crate::activity::parse_server_date(&since) > crate::activity::parse_server_date(entry) {
                *entry = since;
            }
        }
        let sequence = |id: &str| id.strip_prefix("http_").and_then(|n| n.parse::<u64>().ok());
        for (pool, after) in page.after {
            let entry = self.after.entry(pool).or_insert_with(|| after.clone());
            if sequence(&after) > sequence(entry) {
                *entry = after;
            }
        }
        self.missing = page.missing;
        self.limited = page.limited;
        self.reconcile_selection();
    }

    pub fn reconcile_selection(&mut self) {
        if self.record().is_none() {
            let first = self.filtered().next().map(|r| r.id.clone());
            self.selected = first;
            self.body = None;
        }
    }
}

pub struct Tools {
    scope: Scope,
    pub tools: Vec<Tool>,
    pub base: TextEdit,
    pub head: TextEdit,
    pub advanced: bool,
    pub loading: bool,
    pub busy: bool,
    pub error: Option<String>,
}

impl Tools {
    pub fn can_review(&self) -> bool {
        !self.busy
            && !self.loading
            && valid_ref(self.base.text.trim())
            && valid_ref(self.head.text.trim())
            && self.tools.iter().any(|t| t.id == "ai.discobox.diff" && t.available())
    }
}

pub struct Session {
    scope: Scope,
    pub exec: Exec,
    pub screen: Option<Screen>,
    pub error: Option<String>,
    loading: bool,
    next: f64,
}

impl Session {
    pub(super) fn new(box_: BoxRef, generation: u64, presentation: u64, exec: Exec, now: f64) -> Self {
        Self {
            scope: Scope { box_, generation, presentation },
            exec,
            screen: None,
            error: None,
            loading: false,
            next: now,
        }
    }

    /// Marks a screen read as started; the box and terminal to read, unless one is in flight.
    pub(super) fn request_screen(&mut self) -> Option<(String, String)> {
        if self.loading {
            return None;
        }
        self.loading = true;
        Some((self.scope.box_.id.clone(), self.exec.id.clone()))
    }

    pub(super) fn apply_screen(&mut self, result: Result<Screen>, now: f64) {
        self.loading = false;
        self.next = now + FOLLOW;
        match result {
            Ok(screen) => {
                self.screen = Some(screen);
                self.error = None;
            }
            Err(e) => self.error = Some(e.message),
        }
    }

    pub(super) fn screen_wake(&self) -> Option<f64> {
        (!self.loading && self.screen.as_ref().is_none_or(|screen| !screen.exited && screen.observed_at.is_none()))
            .then_some(self.next)
    }
}

pub(super) fn checked_session(exec: Result<Exec>) -> Result<Box<Exec>> {
    let exec = exec?;
    if exec.id.is_empty() || exec.id == "primary" || !exec.tty || exec.primary {
        return Err(ClientError::new("The server returned an invalid terminal."));
    }
    Ok(Box::new(exec))
}

pub(super) fn session_screen(api: &Api, box_id: &str, exec: &str) -> Result<Screen> {
    api.screen(box_id, exec).map_err(ClientError::from)
}

#[derive(Default)]
pub struct WorkspaceExtras {
    pub audit: Option<Box<Audit>>,
    pub tools: Option<Box<Tools>>,
    pub session: Option<Session>,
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

impl State {
    fn new_extras_scope(&mut self) -> Option<Scope> {
        let target = self.selection.selected().cloned()?;
        let h = self.host(&target.host).filter(|h| h.connection().is_connected())?;
        let generation = h.generation();
        self.extras.ticket += 1;
        Some(Scope { box_: target, generation, presentation: self.extras.ticket })
    }

    fn extras_api(&self, scope: &Scope) -> Option<Api> {
        if self.selection.selected() != Some(&scope.box_) {
            return None;
        }
        let h = self
            .host(&scope.box_.host)
            .filter(|h| h.connection().is_connected() && h.generation() == scope.generation)?;
        h.api()
    }

    pub fn open_audit(&mut self) {
        let Some(scope) = self.new_extras_scope() else { return };
        self.extras.session = None;
        self.extras.audit = Some(Box::new(Audit {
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
            next_poll: self.now,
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
        self.read_audit(false);
    }

    pub fn read_audit(&mut self, older: bool) {
        let Some(audit) = self.extras.audit.as_ref().filter(|a| !a.loading && (!older || a.can_load_older())) else {
            return;
        };
        let scope = audit.scope.clone();
        let Some(api) = self.extras_api(&scope) else { return };
        let payload =
            if older { json!({"before":audit.before}) } else { json!({"since":audit.since,"after":audit.after}) };
        let audit = self.extras.audit.as_mut().unwrap();
        audit.loading = true;
        audit.error = None;
        self.jobs.spawn(move || {
            let result = api.audit(&scope.box_.id, payload).map_err(ClientError::from);
            Msg::Extra(Update::Audit(scope, result))
        });
    }

    pub fn select_audit_record(&mut self, id: String) {
        if let Some(audit) = &mut self.extras.audit
            && audit.selected.as_ref() != Some(&id)
        {
            audit.selected = Some(id);
            audit.body = None;
            audit.export_status = None;
        }
    }

    fn recording(&self, part: Part) -> Option<(Scope, Api, Recording, String)> {
        let audit = self.extras.audit.as_ref()?;
        let record = audit.record().filter(|r| r.source == "HTTP")?;
        let api = self.extras_api(&audit.scope)?;
        let recording = Recording {
            box_id: audit.scope.box_.id.clone(),
            part: part.id().to_owned(),
            request_id: record.record_id.clone()?,
            pool_id: record.pool_id.clone()?,
        };
        Some((audit.scope.clone(), api, recording, record.id.clone()))
    }

    pub fn read_audit_body(&mut self, part: Part) {
        let Some((scope, api, recording, id)) = self.recording(part) else { return };
        self.extras.audit.as_mut().unwrap().body = Some(BodyPreview { id: id.clone(), part, value: None });
        self.jobs.spawn(move || {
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

    pub fn save_audit_body(&mut self, part: Part, record: &str, path: PathBuf) {
        let Some((scope, api, recording, _)) = self.recording(part).filter(|(_, _, _, id)| id == record) else {
            return;
        };
        self.extras.audit.as_mut().unwrap().export_status = Some("Exporting recording…".into());
        self.jobs.spawn(move || {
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

    pub fn open_tools(&mut self) {
        if self.extras.tools.is_some() {
            return;
        }
        let Some(scope) = self.new_extras_scope() else { return };
        let Some(api) = self.extras_api(&scope) else { return };
        self.extras.tools = Some(Box::new(Tools {
            scope: scope.clone(),
            tools: Vec::new(),
            base: TextEdit::new(""),
            head: TextEdit::new(""),
            advanced: false,
            loading: true,
            busy: false,
            error: None,
        }));
        self.jobs.spawn(move || {
            let result = api.tools(&scope.box_.id).map_err(ClientError::from);
            Msg::Extra(Update::Tools(scope, result))
        });
    }

    pub fn close_tools(&mut self) {
        if self.extras.tools.as_ref().is_some_and(|t| !t.busy) {
            self.extras.tools = None;
        }
    }

    pub fn launch_tool(&mut self, tool: Option<&str>, review: bool) {
        let Some(tools) = self.extras.tools.as_ref().filter(|t| !t.busy && !t.loading) else { return };
        if !self.selected_box().is_some_and(|(_, b)| b.is_running()) {
            self.extras.tools.as_mut().unwrap().error = Some("Select a running box.".into());
            return;
        }
        if review && !tools.can_review() {
            return;
        }
        if tool.is_some_and(|id| !tools.tools.iter().any(|t| t.id == id && t.available())) {
            return;
        }
        let scope = tools.scope.clone();
        let Some(api) = self.extras_api(&scope) else { return };
        let tool = tool.map(str::to_owned);
        let review = review.then(|| (tools.base.text.trim().to_owned(), tools.head.text.trim().to_owned()));
        let tools = self.extras.tools.as_mut().unwrap();
        tools.busy = true;
        tools.error = None;
        self.jobs.spawn(move || {
            let review = review.as_ref().map(|(base, head)| (base.as_str(), head.as_str()));
            let opened = match &tool {
                Some(tool) => api.open_tool(&scope.box_.id, tool, review),
                None => api.new_agent(&scope.box_.id, review),
            };
            let result = checked_session(opened.map_err(ClientError::from));
            Msg::Extra(Update::Session(scope, result))
        });
    }

    pub fn read_session_screen(&mut self) {
        let Some(session) = self.extras.session.as_ref() else { return };
        let scope = session.scope.clone();
        let Some(api) = self.extras_api(&scope) else { return };
        if let Some((box_id, exec)) = self.extras.session.as_mut().unwrap().request_screen() {
            self.jobs.spawn(move || Msg::Extra(Update::SessionScreen(scope, session_screen(&api, &box_id, &exec))));
        }
    }

    pub(super) fn apply_extras(&mut self, update: Update) {
        let scope = match &update {
            Update::Audit(scope, _)
            | Update::Body(scope, ..)
            | Update::Export(scope, _)
            | Update::Tools(scope, _)
            | Update::Session(scope, _)
            | Update::SessionScreen(scope, _) => scope,
        };
        if let Update::Export(scope, result) = update {
            self.notice = Some(match result {
                Ok(message) => (message, false),
                Err(e) => (e.message, true),
            });
            if let Some(audit) = self.extras.audit.as_mut().filter(|audit| audit.scope == scope) {
                audit.export_status = self.notice.as_ref().map(|(message, _)| message.clone());
            }
            return;
        }
        if self.extras_api(scope).is_none() {
            return;
        }
        match update {
            Update::Audit(scope, result) => {
                let Some(audit) = self.extras.audit.as_mut().filter(|a| a.scope == scope) else { return };
                audit.loading = false;
                audit.next_poll = self.now + FOLLOW;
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
                    .extras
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
                let Some(tools) = self.extras.tools.as_mut().filter(|t| t.scope == scope) else { return };
                tools.loading = false;
                match result {
                    Ok(list) if list.observed_at.is_none() => tools.tools = list.tools,
                    Ok(_) => tools.error = Some("Live tool catalog unavailable.".into()),
                    Err(e) => tools.error = Some(e.message),
                }
            }
            Update::Session(scope, result) => {
                let Some(tools) = self.extras.tools.as_mut().filter(|t| t.scope == scope) else { return };
                tools.busy = false;
                match result {
                    Ok(exec) => {
                        self.extras.tools = None;
                        self.extras.audit = None;
                        self.extras.session =
                            Some(Session::new(scope.box_, scope.generation, scope.presentation, *exec, self.now));
                        self.read_session_screen();
                    }
                    Err(e) => tools.error = Some(e.message),
                }
            }
            Update::SessionScreen(scope, result) => {
                let Some(session) = self.extras.session.as_mut().filter(|s| s.scope == scope) else { return };
                session.apply_screen(result, self.now);
            }
            Update::Export(..) => unreachable!(),
        }
    }

    fn extras_current(&self, scope: &Scope) -> bool {
        self.extras_api(scope).is_some()
    }

    pub(super) fn tick_extras(&mut self) -> bool {
        let mut changed = false;
        if self.extras.audit.as_ref().is_some_and(|a| !self.extras_current(&a.scope)) {
            self.extras.audit = None;
            changed = true;
        }
        if self.extras.tools.as_ref().is_some_and(|t| !self.extras_current(&t.scope)) {
            self.extras.tools = None;
            changed = true;
        }
        if self.extras.session.as_ref().is_some_and(|session| !self.extras_current(&session.scope)) {
            self.extras.session = None;
            changed = true;
        }
        let follow_allowed = self.audit_follow_allowed();
        if let Some(a) = &mut self.extras.audit {
            if a.pending_query != a.query.text {
                a.pending_query.clone_from(&a.query.text);
                a.search_at = Some(self.now + DEBOUNCE);
            }
            if a.search_at.is_some_and(|at| at <= self.now) {
                a.search_at = None;
                a.search = a.pending_query.trim().to_lowercase();
                a.reconcile_selection();
                changed = true;
            }
            if a.follow && !a.loading && a.next_poll <= self.now && follow_allowed {
                self.read_audit(false);
                changed = true;
            }
        }
        if self.details_interval(true).is_some()
            && self.extras.session.as_ref().and_then(Session::screen_wake).is_some_and(|at| at <= self.now)
        {
            self.read_session_screen();
        }
        changed
    }

    fn audit_follow_allowed(&self) -> bool {
        !self.prefs.discobox_refresh_policy.manual && self.window.presence() != super::Presence::Hidden
    }

    pub(super) fn extras_wake(&self) -> Option<f64> {
        let mut next = f64::INFINITY;
        if let Some(a) = &self.extras.audit {
            next = next.min(a.search_at.unwrap_or(f64::INFINITY));
            if a.pending_query != a.query.text {
                next = next.min(self.now);
            }
            if a.follow && !a.loading && self.audit_follow_allowed() {
                next = next.min(a.next_poll);
            }
        }
        if self.details_interval(true).is_some()
            && let Some(at) = self.extras.session.as_ref().and_then(Session::screen_wake)
        {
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
