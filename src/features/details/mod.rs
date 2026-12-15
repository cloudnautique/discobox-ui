//! The selected box's terminals, and the screen of the one shown: what the box pane reads.
//!
//! `Following` owns the reads behind a private field. It follows the selection (it is told the
//! selection through `Cx`), asks the server for the terminal list and the shown screen when they
//! are due, and applies the answers. Everything else reads the result through `current()`, which
//! lends a `Details` that can't be changed from outside.

mod model;
mod tick;

pub use model::{Details, Preview};

use crate::app::Msg;
use crate::app::{BOOT_POLL, BoxRef, REFUSED_SECONDS};
use crate::client::ClientError;
use crate::cx::Cx;
use crate::model::{Exec, ExecList, Screen};
use crate::prefs::Prefs;

/// What the reads need to know that lives outside them.
#[derive(Clone, Copy, Default)]
pub struct Around<'a> {
    /// The box this desktop runs in: it can't open itself through the server.
    pub(crate) own_box: Option<&'a str>,
    /// A terminal is attached: the screen is the live one, so it isn't read.
    pub(crate) live_terminal: bool,
    /// The files view covers the terminal: its screen isn't read either.
    pub(crate) files_cover: bool,
}

/// An answer to a read the details asked for.
pub enum DetailsMsg {
    Execs { target: BoxRef, generation: u64, revision: u64, result: Result<ExecList, ClientError> },
    Screen { target: BoxRef, generation: u64, exec: String, result: Result<Screen, ClientError> },
}

impl DetailsMsg {
    /// The connection a read was asked of.
    pub fn asked_of(&self) -> Option<(&str, u64)> {
        match self {
            DetailsMsg::Execs { target, generation, .. } | DetailsMsg::Screen { target, generation, .. } => {
                Some((&target.host, *generation))
            }
        }
    }
}

#[derive(Default)]
pub struct Following {
    current: Option<Details>,
    /// How many followed boxes there have been: each starts its terminal-list revisions in a range
    /// of its own, so a read of box A can't pass for a read of A the second time round (A, B, A).
    followed: u64,
}

impl Following {
    pub fn current(&self) -> Option<&Details> {
        self.current.as_ref()
    }

    /// Nothing is followed (the selection went).
    pub fn clear(&mut self) {
        self.current = None;
    }

    /// How often the box's terminal list (`screen` false) or the shown screen is re-read.
    /// Details are the active host's: never while hidden, and not under a paused policy.
    pub fn interval(prefs: &Prefs, presence: crate::app::Presence, screen: bool) -> Option<f64> {
        use crate::app::Presence;
        let policy = prefs.discobox_refresh_policy;
        if policy.manual || policy.pause_details {
            return None;
        }
        match (presence, screen) {
            (Presence::Hidden, _) => None,
            (Presence::Focused, true) => Some(3.0),
            (Presence::Visible, true) => Some(15.0),
            (Presence::Focused, false) => Some(30.0),
            (Presence::Visible, false) => Some(60.0),
        }
    }

    /// When the next read is due: the terminal list, and the shown screen unless something else
    /// shows it.
    pub fn wake(&self, prefs: &Prefs, presence: crate::app::Presence, around: Around) -> Vec<f64> {
        let mut at = Vec::new();
        if let Some(d) = &self.current {
            if !d.loading_execs && Self::interval(prefs, presence, false).is_some() {
                at.push(d.next_execs);
            }
            if d.exec.is_some()
                && !d.loading_screen
                && !around.files_cover
                && !around.live_terminal
                && Self::interval(prefs, presence, true).is_some()
                && d.next_screen.is_finite()
            {
                at.push(d.next_screen);
            }
        }
        at
    }

    /// A connection of the followed box's computer was replaced: what was in flight is let go.
    pub fn connection_replaced(&mut self, host: &str) {
        if let Some(d) = self.current.as_mut().filter(|d| d.target.host == host) {
            d.loading_execs = false;
            d.loading_screen = false;
        }
    }

    /// Read the selected box's terminals again after a failed or timed-out read (the pane's Retry).
    pub fn retry(&mut self, cx: &mut Cx, around: Around) {
        let now = cx.now;
        if let Some(d) = self.current.as_mut() {
            d.loading_execs = false;
            d.exec_revision += 1;
            d.error = None;
            d.error_refused = false;
            d.loaded = false;
            d.next_execs = now;
        }
        self.tick(cx, around, now, false);
    }

    /// Show another terminal of the selected box.
    pub fn show_terminal(&mut self, cx: &mut Cx, around: Around, exec: &str) {
        let Some(d) = self.current.as_mut() else { return };
        if d.exec.as_deref() == Some(exec) {
            return;
        }
        d.exec = Some(exec.to_string());
        d.screen = None;
        d.screen_error = None;
        d.loading_screen = false;
        let now = cx.now;
        self.tick(cx, around, now, false);
    }

    /// Re-read the shown terminal now (its refresh button).
    pub fn reload_screen(&mut self, cx: &mut Cx, around: Around) {
        if let Some(d) = self.current.as_mut() {
            d.next_screen = 0.0;
            d.next_execs = 0.0;
            d.screen_error = None;
        }
        let now = cx.now;
        self.tick(cx, around, now, false);
    }

    /// The shell the person made is listed now, before the next read says so.
    pub fn shell_made(&mut self, target: &BoxRef, generation: u64, exec: Exec) {
        if let Some(d) = self.current.as_mut().filter(|d| d.target == *target && d.generation == generation) {
            d.exec_revision += 1;
            d.loading_execs = false;
            d.execs.retain(|e| e.id != exec.id);
            d.execs.push(exec);
        }
    }

    /// The shell the person closed is gone from the list now.
    pub fn shell_closed(&mut self, target: &BoxRef, generation: u64, id: &str) {
        if let Some(d) = self.current.as_mut().filter(|d| d.target == *target && d.generation == generation) {
            d.exec_revision += 1;
            d.loading_execs = false;
            d.execs.retain(|e| e.id != id);
        }
    }

    /// Previews of terminals that no longer exist are dropped.
    pub fn prune_previews(&mut self) {
        if let Some(d) = &mut self.current {
            d.previews.retain(|id, _| d.execs.iter().any(|e| &e.id == id));
        }
    }

    /// Read the screens of the terminals shown as previews, when they are due.
    pub fn tick_previews(&mut self, cx: &mut Cx, ids: Vec<String>, polling: bool) {
        let Some(d) = &self.current else { return };
        let target = d.target.clone();
        let Some(h) = cx.host(&target.host).filter(|h| h.connection().is_connected()) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let (client, generation) = (h.transport().clone(), h.generation());
        let now = cx.now;
        let Some(d) = &mut self.current else { return };
        for exec in ids {
            let preview = d.previews.entry(exec.clone()).or_default();
            let first = preview.screen.is_none() && preview.error.is_none();
            if preview.loading || !first && (!polling || now < preview.next) {
                continue;
            }
            preview.loading = true;
            let (client, project, target) = (client.clone(), project.clone(), target.clone());
            cx.spawn(move || {
                let result = crate::api::Api::new(client, project)
                    .screen(&target.id, &exec)
                    .map_err(crate::client::ClientError::from);
                Msg::Shell(crate::features::shells::Update::Preview { target, generation, exec, result })
            });
        }
    }

    /// The followed box's saved screen is missing (a scene).
    pub fn without_saved_screen(&mut self, why: &str) {
        if let Some(d) = &mut self.current {
            d.screen = None;
            d.screen_error = Some(why.into());
        }
    }

    /// A passive terminal's screen came back.
    pub fn preview_arrived(&mut self, exec: &str, result: Result<Screen, ClientError>, now: f64, interval: f64) {
        let Some(d) = &mut self.current else { return };
        let running = d.running && d.execs.iter().any(|e| e.id == exec && e.is_running());
        if let Some(p) = d.previews.get_mut(exec) {
            p.loading = false;
            p.next = if running { now + interval } else { f64::INFINITY };
            match result {
                Ok(screen) => {
                    p.screen = Some(screen);
                    p.error = None;
                }
                Err(e) => p.error = Some(e.message),
            }
        }
    }

    /// An answer arrived. Whether it was a terminal list the box wanted: then the shell layouts
    /// are reconciled with it and the reads run again.
    pub fn update(&mut self, msg: DetailsMsg, now: f64, execs_interval: f64, screen_interval: f64) -> bool {
        match msg {
            DetailsMsg::Execs { target, generation, revision, result } => {
                let Some(d) = self
                    .current
                    .as_mut()
                    .filter(|d| d.target == target && d.generation == generation && d.exec_revision == revision)
                else {
                    crate::diag::log("details", format!("{} execs result dropped as stale", target.id));
                    return false;
                };
                d.loading_execs = false;
                d.next_execs = now + execs_interval;
                match result {
                    Ok(list) => {
                        let was_running = d.shown().is_some_and(Exec::is_running);
                        d.execs = list.execs;
                        d.loaded = true;
                        // Just started and the harness isn't up yet: ask again soon, not in 30 s.
                        if d.running && now < d.booting_until && !d.agent().is_some_and(Exec::is_running) {
                            d.next_execs = now + BOOT_POLL;
                        }
                        d.error = None;
                        d.error_refused = false;
                        let keep = d.exec.as_ref().is_some_and(|id| d.execs.iter().any(|e| &e.id == id));
                        if !keep {
                            d.exec = d.agent().or_else(|| d.execs.iter().find(|e| e.is_shell())).map(|e| e.id.clone());
                            d.loading_screen = false;
                        }
                        if !keep || (was_running && d.shown().is_some_and(|exec| !exec.is_running())) {
                            d.screen = None;
                            d.screen_error = None;
                        }
                        if d.screen.is_none() && (d.running || d.screen_error.is_none()) {
                            d.next_screen = now;
                        }
                    }
                    Err(e) => {
                        d.error_refused = e.refused();
                        if d.error_refused {
                            d.next_execs = now + REFUSED_SECONDS;
                        }
                        d.error = Some(e.message);
                    }
                }
                true
            }
            DetailsMsg::Screen { target, generation, exec, result } => {
                let Some(d) = self
                    .current
                    .as_mut()
                    .filter(|d| d.target == target && d.generation == generation && d.exec.as_deref() == Some(&exec))
                else {
                    return false;
                };
                d.loading_screen = false;
                // A terminal that has ended, or a stopped box's saved screen, won't change.
                let settled = !d.running || d.shown().is_none_or(|e| !e.is_running());
                d.next_screen = if settled { f64::INFINITY } else { now + screen_interval };
                match result {
                    Ok(screen) => {
                        d.screen = Some(screen);
                        d.screen_error = None;
                    }
                    Err(e) => d.screen_error = Some(e.message),
                }
                false
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn set_booting_until(&mut self, at: f64) {
        self.current.as_mut().unwrap().booting_until = at;
    }

    /// A read that has been out since `since` and never came back.
    #[cfg(test)]
    pub(crate) fn pretend_stuck(&mut self, since: f64) {
        let d = self.current.as_mut().unwrap();
        d.loaded = false;
        d.error = None;
        d.loading_execs = true;
        d.reading_since = since;
    }

    #[cfg(test)]
    pub(crate) fn set_screen_lines(&mut self, lines: Vec<String>) {
        self.current.as_mut().unwrap().screen.as_mut().unwrap().lines = lines;
    }
}
