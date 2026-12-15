use super::DetailsMsg;
use crate::app::{BoxRef, Msg};
use crate::model::{Exec, ExecList, Screen};

/// The selected box's terminals and the screen of the one shown. Screens are read with
/// `/screen`, which never attaches, resizes, wakes a box or counts as activity.
/// A terminal that isn't shown, read for its tab's preview.
#[derive(Default)]
pub struct Preview {
    pub(crate) screen: Option<Screen>,
    pub(crate) error: Option<String>,
    pub(super) loading: bool,
    pub(super) next: f64,
}

impl Preview {
    /// When it is next read, if it is waiting for that.
    pub fn due(&self) -> Option<f64> {
        (!self.loading && self.next.is_finite()).then_some(self.next)
    }
}

pub struct Details {
    pub(in crate::features::details) previews: std::collections::HashMap<String, Preview>,
    pub(in crate::features::details) generation: u64,
    pub(in crate::features::details) target: BoxRef,
    pub(in crate::features::details) execs: Vec<Exec>,
    pub(in crate::features::details) loaded: bool,
    pub(in crate::features::details) error: Option<String>,
    /// The server refused the read: who is asking isn't allowed, so asking again won't help.
    pub(crate) error_refused: bool,
    /// The terminal shown (a concrete exec id).
    pub(in crate::features::details) exec: Option<String>,
    pub(crate) screen: Option<Screen>,
    pub(crate) screen_error: Option<String>,
    pub(super) running: bool,
    pub(super) loading_execs: bool,
    /// When the read in flight began.
    pub(super) reading_since: f64,
    pub(super) exec_revision: u64,
    pub(super) loading_screen: bool,
    pub(super) next_execs: f64,
    pub(super) next_screen: f64,
    /// A box just started is still booting until then: its terminal list is read again soon,
    /// not at the idle cadence, until the harness shows as running.
    pub(super) booting_until: f64,
}

impl Details {
    pub fn previews(&self) -> &std::collections::HashMap<String, Preview> {
        &self.previews
    }

    pub fn exec(&self) -> &Option<String> {
        &self.exec
    }

    pub fn execs(&self) -> &Vec<Exec> {
        &self.execs
    }

    pub fn error(&self) -> &Option<String> {
        &self.error
    }

    pub fn loaded(&self) -> bool {
        self.loaded
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn target(&self) -> &BoxRef {
        &self.target
    }

    pub fn demo_exec_snapshot(&self, execs: Vec<Exec>) -> Msg {
        Msg::Details(Box::new(DetailsMsg::Execs {
            target: self.target.clone(),
            generation: self.generation,
            revision: self.exec_revision,
            result: Ok(ExecList { execs, observed_at: None }),
        }))
    }

    pub fn is_saved_screen(screen: &Screen, exec: Option<&Exec>) -> bool {
        screen.exited || screen.observed_at.is_some() || exec.is_some_and(|exec| !exec.is_running())
    }

    pub(super) fn new(target: BoxRef, generation: u64, running: bool) -> Details {
        Details {
            target,
            generation,
            previews: Default::default(),
            execs: Vec::new(),
            loaded: false,
            error: None,
            error_refused: false,
            exec: None,
            screen: None,
            screen_error: None,
            running,
            loading_execs: false,
            reading_since: 0.0,
            exec_revision: 0,
            loading_screen: false,
            next_execs: 0.0,
            booting_until: 0.0,
            next_screen: f64::INFINITY,
        }
    }

    /// The terminal tabs: the agent first, then shells.
    pub(crate) fn exec_revision(&self) -> u64 {
        self.exec_revision
    }

    #[cfg(test)]
    pub(crate) fn loading_execs(&self) -> bool {
        self.loading_execs
    }

    #[cfg(test)]
    pub(crate) fn next_execs(&self) -> f64 {
        self.next_execs
    }

    pub fn terminals(&self) -> Vec<&Exec> {
        let mut v: Vec<&Exec> = self.execs.iter().filter(|e| e.id != "primary" && e.is_harness() && e.tty).collect();
        v.sort_by_key(|e| !e.primary);
        v.extend(self.execs.iter().filter(|e| e.is_shell()));
        v
    }

    pub fn agent(&self) -> Option<&Exec> {
        self.execs.iter().filter(|e| e.id != "primary" && e.is_harness() && e.tty).min_by_key(|e| !e.primary)
    }

    pub fn shown(&self) -> Option<&Exec> {
        let id = self.exec.as_ref()?;
        self.execs.iter().find(|e| &e.id == id)
    }
}
