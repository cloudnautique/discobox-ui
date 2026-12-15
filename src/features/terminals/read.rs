use super::{Env, Inputs, Pane, Scope, Slot, Terminals};
use crate::app::Host;
use crate::client::attach::Status;
use crate::terminal::{Size, Terminal};

impl Terminals {
    /// The computer, and the scope a slot's wanted terminal has on it now.
    fn wanted<'a>(&self, env: Env<'a>, i: &Inputs, slot: Slot) -> Option<(&'a Host, Scope)> {
        let want = i.want[slot.index()].as_ref()?;
        let host = env.hosts.iter().find(|h| h.id() == want.target.host)?;
        Some((
            host,
            Scope {
                target: want.target.clone(),
                exec: want.exec.clone(),
                generation: host.generation(),
                project: host.project_id().map(str::to_owned),
            },
        ))
    }

    pub fn scope_in(&self, env: Env, i: &Inputs, slot: Slot) -> Option<Scope> {
        self.wanted(env, i, slot).map(|(_, scope)| scope)
    }

    pub fn has_live(&self, env: Env, i: &Inputs) -> bool {
        self.pane(env, i, Slot::Workspace).is_some_and(|pane| pane.live.is_some())
    }

    /// The pane a slot shows, only while it is still the terminal the slot wants.
    pub(super) fn pane(&self, env: Env, i: &Inputs, slot: Slot) -> Option<&Pane> {
        let pane = self.slot(slot).as_ref()?;
        let Some((host, scope)) = self.wanted(env, i, slot) else {
            crate::diag::log_changed(
                "pane.hidden",
                "attach",
                format!(
                    "{}/{} pane exists but is not shown: no running terminal for the slot (selected={} live_selection={} details_shown={:?})",
                    pane.scope.target.id,
                    pane.scope.exec,
                    i.selected.as_ref() == Some(&pane.scope.target),
                    i.live.as_ref() == Some(&pane.scope.target),
                    i.shown
                ),
            );
            return None;
        };
        let matches = pane.scope.target == scope.target
            && pane.scope.exec == scope.exec
            && pane.scope.generation == host.generation()
            && pane.scope.project.as_deref() == host.project_id();
        if !matches {
            crate::diag::log_changed(
                "pane.hidden",
                "attach",
                format!(
                    "{}/{} pane exists but is not shown: scope differs (target={} exec={} generation={} project={})",
                    pane.scope.target.id,
                    pane.scope.exec,
                    pane.scope.target == scope.target,
                    pane.scope.exec == scope.exec,
                    pane.scope.generation == host.generation(),
                    pane.scope.project.as_deref() == host.project_id()
                ),
            );
        }
        matches.then_some(pane)
    }

    pub fn terminal_in(&self, env: Env, i: &Inputs, slot: Slot) -> Option<&Terminal> {
        self.pane(env, i, slot).map(|pane| &pane.term)
    }

    pub fn terminal_mut_in(&mut self, env: Env, i: &Inputs, slot: Slot) -> Option<&mut Terminal> {
        self.pane(env, i, slot)?;
        self.slot_mut(slot).as_mut().map(|pane| &mut pane.term)
    }

    pub fn resize(&mut self, env: Env, i: &Inputs, slot: Slot, size: Size) {
        if self.pane(env, i, slot).is_some()
            && let Some(pane) = self.slot_mut(slot)
        {
            pane.resize_session(size);
        }
    }

    pub fn status(&self, env: Env, i: &Inputs, slot: Slot) -> Option<&Status> {
        self.pane(env, i, slot)?.live.as_ref().map(|live| &live.status)
    }

    pub fn previous(&self, env: Env, i: &Inputs, slot: Slot) -> Option<&str> {
        self.pane(env, i, slot)?.live.as_ref()?.previous.as_deref()
    }

    pub fn reconnect(&mut self, env: Env, i: &Inputs, slot: Slot) {
        if let Some(session) = self.pane(env, i, slot).and_then(Pane::session) {
            session.reconnect();
        }
    }

    /// When a session has output waiting.
    pub fn next_wake(&self, now: f64) -> Option<f64> {
        self.all_panes()
            .any(|pane| pane.session().is_some_and(|session| !session.events.is_empty()))
            .then_some(now + 0.001)
    }
}
