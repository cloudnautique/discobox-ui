use super::{Scope, Slot};
use crate::app::Host;
use crate::client::SharedClient;
use crate::client::attach::{Session, Status};
use crate::terminal::{Size, Terminal};
use std::sync::Arc;

pub(crate) struct Pane {
    pub(super) scope: Scope,
    pub(super) client: SharedClient,
    pub(super) term: Terminal,
    pub(super) measured: Option<Size>,
    pub(super) live: Option<Live>,
}

pub(crate) struct Live {
    pub(super) session: Option<Session>,
    pub(super) _task: Option<crate::jobs::Task>,
    pub(super) status: Status,
    pub(super) previous: Option<String>,
}

impl Pane {
    pub(super) fn session(&self) -> Option<&Session> {
        self.live.as_ref()?.session.as_ref()
    }

    pub(super) fn set_visible(&self, visible: bool) {
        if let Some(session) = self.session() {
            session.visible(visible);
        }
    }

    pub(super) fn resize_session(&mut self, size: Size) {
        if self.measured != Some(size) {
            crate::diag::log_changed(
                &format!("attach.size.{}", self.scope.exec),
                "attach",
                format!("{}/{} pane size {}x{}", self.scope.target.id, self.scope.exec, size.cols, size.rows),
            );
        }
        self.term.resize(size);
        self.measured = Some(size);
        if let Some(session) = self.session() {
            session.resize(size.cols, size.rows);
        }
    }

    pub(super) fn rebind(&mut self, hosts: &[Host]) -> bool {
        let Some(host) = hosts.iter().find(|host| host.id() == self.scope.target.host) else { return false };
        if !Arc::ptr_eq(host.transport(), &self.client)
            || self.scope.project.as_deref() != host.project_id()
            || matches!(host.connection(), crate::app::Connection::Disconnected)
            || host.find(&self.scope.target.id).is_none_or(|box_| !box_.has_running_runtime())
        {
            return false;
        }
        // Inventory reconnect bumps its generation. The attach worker's own resume
        // token can survive that as long as the computer and client are unchanged.
        self.scope.generation = host.generation();
        true
    }

    pub(super) fn set_scene(&mut self, status: Status) {
        self.term.set_writable(false);
        self.live = Some(Live { session: None, _task: None, status, previous: Some(self.term.all_text()) });
    }
}

impl super::Terminals {
    pub(super) fn all_panes(&self) -> impl Iterator<Item = &Pane> {
        self.workspace.iter().chain(&self.task).chain(&self.cache)
    }

    pub(super) fn slots() -> [Slot; 2] {
        Slot::ALL
    }
}
