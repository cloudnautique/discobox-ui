//! `State`'s side of the audit history and tool sessions (`features/audit_tools`).

use super::State;
use crate::features::audit_tools::{Part, Update, WorkspaceExtras};
use std::path::PathBuf;

impl State {
    fn extra<R>(&mut self, f: impl FnOnce(&mut WorkspaceExtras, &mut crate::cx::Cx) -> R) -> R {
        let mut cx = crate::cx!(self);
        let r = f(&mut self.extras, &mut cx);
        self.settle();
        r
    }

    /// A session's screen is read again while details are polled and it is drawn.
    fn extras_polling(&self) -> bool {
        self.terminals_showing() && self.details_interval(true).is_some()
    }

    pub fn open_audit(&mut self) {
        self.extra(|e, cx| e.open_audit(cx));
    }

    pub fn read_audit(&mut self, older: bool) {
        self.extra(|e, cx| e.read_audit(cx, older));
    }

    pub fn select_audit_record(&mut self, id: String) {
        self.extras.select_audit_record(id);
    }

    pub fn read_audit_body(&mut self, part: Part) {
        self.extra(|e, cx| e.read_audit_body(cx, part));
    }

    pub fn save_audit_body(&mut self, part: Part, record: &str, path: PathBuf) {
        self.extra(|e, cx| e.save_audit_body(cx, part, record, path));
    }

    pub fn open_tools(&mut self) {
        self.extra(|e, cx| e.open_tools(cx));
    }

    pub fn open_tool_now(&mut self, tool: &str) {
        self.extra(|e, cx| e.open_tool_now(cx, tool));
    }

    pub fn close_tools(&mut self) {
        self.extras.close_tools();
    }

    pub fn launch_tool(&mut self, tool: Option<&str>, review: bool) {
        self.extra(|e, cx| e.launch_tool(cx, tool, review));
    }

    pub fn read_session_screen(&mut self) {
        self.extra(|e, cx| e.read_session_screen(cx));
    }

    pub(super) fn apply_extras(&mut self, update: Update) {
        self.extra(|e, cx| e.apply(cx, update));
    }

    pub(super) fn tick_extras(&mut self) -> bool {
        let (drawn, polling) = (self.terminals_showing(), self.extras_polling());
        self.extra(|e, cx| e.tick(cx, drawn, polling))
    }

    pub(super) fn extras_wake(&self) -> Option<f64> {
        self.extras.wake(&self.view(), self.terminals_showing(), self.extras_polling())
    }
}
