//! `State`'s side of opening a box in an editor (`features/box_editor`).

use super::State;
use crate::editor::Editor;
use crate::features::box_editor::{Destination, EditorState, Stage, Update, register_links};
use std::path::PathBuf;

impl State {
    fn editing<R>(&mut self, f: impl FnOnce(&mut EditorState, &mut crate::cx::Cx, &[super::BoxRef]) -> R) -> R {
        let pending = self.pending_boxes();
        let mut cx = crate::cx!(self);
        let r = f(&mut self.editor, &mut cx, &pending);
        self.settle();
        r
    }

    fn pending_boxes(&self) -> Vec<super::BoxRef> {
        self.boxes.pending().iter().map(|(b, _)| b.clone()).collect()
    }

    pub(crate) fn discover_editors(&mut self, force: bool) {
        self.editing(|e, cx, _| e.discover(cx, force));
    }

    pub(super) fn apply_editor_discovery(
        &mut self,
        id: u64,
        launchers: Vec<(Editor, PathBuf)>,
        cli: Option<PathBuf>,
    ) -> bool {
        let found = {
            let pending = self.pending_boxes();
            let cx = crate::cx!(self);
            self.editor.discovered(&cx, &pending, id, launchers, cli)
        };
        if let Some((target, chosen)) = found.begin {
            self.begin_editor(target, chosen);
            return true;
        }
        found.changed
    }

    pub(crate) fn demo_editor_confirmation(&mut self, stage: Stage) {
        let view = crate::view!(self);
        self.editor.demo_confirmation(&view, stage);
    }

    pub fn editor_modal(&self) -> bool {
        self.editor.modal()
    }

    /// *Open in editor* applies to this box now.
    pub fn can_open_editor(&self, target: &super::BoxRef) -> bool {
        self.editor.can_open(&self.view(), &self.pending_boxes(), target)
    }

    pub fn begin_editor(&mut self, target: super::BoxRef, chosen: Editor) {
        self.editing(|e, cx, pending| e.begin(cx, pending, target, chosen));
    }

    pub fn editor_located_cli(&mut self, path: PathBuf) {
        self.editing(|e, cx, pending| e.located_cli(cx, pending, path));
    }

    pub fn editor_ssh_ready(&mut self, bind: &str) {
        self.editing(|e, cx, pending| e.ssh_ready(cx, pending, bind));
    }

    pub fn editor_start_and_open(&mut self, bind: &str) {
        if let Some(target) = self.editing(|e, cx, pending| e.start_and_open(cx, pending, bind)) {
            self.boxes.hold(&target, "editor-start");
        }
    }

    pub fn dismiss_editor(&mut self) {
        self.editor.dismiss();
    }

    pub fn receive_box_link(&mut self, raw: &str) {
        self.editing(|e, cx, _| e.receive_link(cx, raw));
    }

    pub(super) fn tick_box_link(&mut self) -> bool {
        self.editing(|e, cx, _| e.tick_link(cx))
    }

    pub fn register_box_links(&mut self) {
        let mut cx = crate::cx!(self);
        register_links(&mut cx);
        self.settle();
    }

    pub(super) fn apply_editor(&mut self, update: Update) {
        match update {
            Update::Discovered { .. } => unreachable!("handled by State::apply"),
            Update::Opened { intent, result } => {
                let opened = self.editing(|e, cx, _| e.opened(cx, intent, result));
                self.boxes.release(&opened.release, "editor-start");
                if let Some(host) = opened.refresh {
                    self.refresh_host(&host);
                }
            }
            Update::Link { number, source, result } => {
                let resolved = {
                    let cx = crate::cx!(self);
                    self.editor.resolved(&cx, number, source, result)
                };
                if let Some(destination) = resolved {
                    self.show_linked_box(destination);
                }
            }
            Update::Registered(result) => {
                self.notice = Some(match result {
                    Ok(()) => ("Discobox is set to open task links.".into(), false),
                    Err(e) => (format!("Couldn’t register task links: {e}"), true),
                });
            }
        }
    }

    fn show_linked_box(&mut self, destination: Destination) {
        let (host, generation, id) =
            (destination.host().to_owned(), destination.generation(), destination.id().to_owned());
        let Some(h) = self.host(&host).filter(|h| h.generation() == generation && h.connection().is_connected()) else {
            return;
        };
        if h.find(&id).is_none()
            && let Some(b) = destination.found()
        {
            self.hosts.box_created(&host, *b);
        }
        if self.host(&host).is_none_or(|h| h.find(&id).is_none()) {
            return;
        }
        let target = super::BoxRef::new(&host, &id);
        if self.prefs.scope.as_ref().is_some_and(|s| s != &host) {
            self.set_scope(None);
        }
        if self.details_showing() && !self.prefs.panel_docked {
            self.shell.tuck();
        }
        self.show_lead(target, false);
        if let Some(handle) = crate::editor::handle() {
            handle.focus();
        }
    }
}
