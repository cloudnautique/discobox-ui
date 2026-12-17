//! The tools sheet and the terminal session it opens.

use super::{FOLLOW, Scope};
use crate::api::Api;
use crate::app::BoxRef;
use crate::client::{ClientError, Result, Tool, valid_ref};
use crate::model::{Exec, Screen};
use rune::TextEdit;

pub struct Tools {
    pub(super) scope: Scope,
    pub(crate) tools: Vec<Tool>,
    pub(crate) base: TextEdit,
    pub(crate) head: TextEdit,
    pub(crate) advanced: bool,
    pub(crate) loading: bool,
    pub(crate) busy: bool,
    pub(crate) error: Option<String>,
    /// A tool to open as soon as the catalog arrives (the Changes chord).
    pub(super) then_open: Option<String>,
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
    pub(super) scope: Scope,
    pub(crate) exec: Exec,
    pub(crate) screen: Option<Screen>,
    pub(crate) error: Option<String>,
    pub(super) loading: bool,
    pub(super) next: f64,
}

impl Session {
    pub(crate) fn new(box_: BoxRef, generation: u64, presentation: u64, exec: Exec, now: f64) -> Self {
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
    pub(crate) fn request_screen(&mut self) -> Option<(String, String)> {
        if self.loading {
            return None;
        }
        self.loading = true;
        Some((self.scope.box_.id.clone(), self.exec.id.clone()))
    }

    pub(crate) fn apply_screen(&mut self, result: Result<Screen>, now: f64) {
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

    pub(crate) fn screen_wake(&self) -> Option<f64> {
        (!self.loading && self.screen.as_ref().is_none_or(|screen| !screen.exited && screen.observed_at.is_none()))
            .then_some(self.next)
    }
}

pub(crate) fn checked_session(exec: Result<Exec>) -> Result<Box<Exec>> {
    let exec = exec?;
    if exec.id.is_empty() || exec.id == "primary" || !exec.tty || exec.primary {
        return Err(ClientError::new("The server returned an invalid terminal."));
    }
    Ok(Box::new(exec))
}

pub(crate) fn session_screen(api: &Api, box_id: &str, exec: &str) -> Result<Screen> {
    api.screen(box_id, exec).map_err(ClientError::from)
}
