use super::{Env, HIDDEN_SESSION_LIMIT, Inputs, Live, Pane, Scope, Slot};
use crate::app::{BoxRef, Presence};
use crate::client::attach::{Event, Session, Status, Target};
use crate::cx::Cx;
use crate::terminal::{Size, Terminal};

impl super::Terminals {
    /// Keeps the panes agreeing with what the slots want: retires panes that no longer match
    /// (the live ones into the cache), takes cached ones back, makes new ones. True when a pane
    /// came or went.
    pub fn sync(&mut self, cx: &Cx, i: &Inputs) -> bool {
        let visible = cx.view().presence != Presence::Hidden;
        let env = Env { hosts: cx.hosts(), hidden: !visible };
        self.cache.retain_mut(|pane| pane.rebind(env.hosts));
        let mut changed = false;

        // Retire both old panes before taking anything from the cache. A box can move
        // between the task pane and the workspace while keeping its logical session.
        let measurements = Slot::ALL.map(|slot| {
            let scope = self.scope_in(env, i, slot);
            let mut pane = self.slot_mut(slot).take()?;
            let measured = pane.measured;
            if pane.rebind(env.hosts) {
                if scope.as_ref() == Some(&pane.scope) || pending(i, slot) == Some(&pane.scope.target) {
                    pane.set_visible(visible && scope.is_some());
                    *self.slot_mut(slot) = Some(pane);
                    return measured;
                }
                let ended = i
                    .details
                    .as_ref()
                    .filter(|d| d.target == pane.scope.target && d.loaded)
                    .is_some_and(|d| !d.running.contains(&pane.scope.exec));
                // Task sessions keep workers awake only while their terminal is open.
                // A direct move into the workspace can reuse the same session.
                let moved_to_workspace = slot == Slot::Task
                    && (self.scope_in(env, i, Slot::Workspace).as_ref() == Some(&pane.scope)
                        || pending(i, Slot::Workspace) == Some(&pane.scope.target));
                if pane.live.is_some() && !ended && (slot == Slot::Workspace || moved_to_workspace) {
                    pane.set_visible(false);
                    self.cache.push(pane);
                }
            }
            if self.previous_open == Some(slot) {
                self.previous_open = None;
            }
            changed = true;
            measured
        });

        for (slot, measured) in Slot::ALL.into_iter().zip(measurements) {
            if self.slot(slot).is_some() {
                continue;
            }
            let scope = self.scope_in(env, i, slot);
            // Reserve a cached session for the incoming pane while its exec list loads.
            // A worker only becomes visible after the exec identity is confirmed.
            let pending = pending(i, slot);
            let cached = self
                .cache
                .iter()
                .rposition(|pane| scope.as_ref() == Some(&pane.scope) || pending == Some(&pane.scope.target));
            let pane = if let Some(index) = cached {
                let mut pane = self.cache.remove(index);
                pane.set_visible(visible && scope.is_some());
                if scope.is_some()
                    && let Some(size) = measured
                {
                    pane.resize_session(size);
                }
                Some(pane)
            } else {
                scope.and_then(|scope| self.make(cx, i, slot, scope, measured))
            };
            changed |= pane.is_some();
            *self.slot_mut(slot) = pane;
        }
        let excess = self.cache.len().saturating_sub(HIDDEN_SESSION_LIMIT);
        drop(self.cache.drain(..excess));
        changed
    }

    fn make(&self, cx: &Cx, i: &Inputs, slot: Slot, scope: Scope, measured: Option<Size>) -> Option<Pane> {
        let want = i.want[slot.index()].as_ref()?;
        let (client, demo, connected, hidden) = {
            let host = cx.host(&want.target.host)?;
            (
                host.transport().clone(),
                host.is_demo(),
                host.connection().is_connected(),
                cx.view().presence == Presence::Hidden,
            )
        };
        let size = measured.unwrap_or(Size::DEFAULT);
        if demo {
            return Some(Pane { scope, client, term: Terminal::demo(size, want.harness), measured, live: None });
        }
        if !self.live || hidden || !connected || client.terminal_transport().is_none() {
            crate::diag::log_changed(
                &format!("attach.refused.{}", scope.exec),
                "attach",
                format!(
                    "{}/{} no attach: live_terminals={} hidden={} connected={} transport={}",
                    scope.target.id,
                    scope.exec,
                    self.live,
                    hidden,
                    connected,
                    client.terminal_transport().is_some()
                ),
            );
            return None;
        }
        crate::diag::log(
            "attach",
            format!(
                "{}/{} attach requested on page {:?}, measured {:?}",
                scope.target.id,
                scope.exec,
                i.page,
                measured.map(|m| (m.cols, m.rows))
            ),
        );
        let target = Target::new(scope.project.as_deref()?, &scope.target.id, &scope.exec);
        let (session, task, status) = match target {
            Ok(target) => {
                let geometry = measured.map(|size| (size.cols, size.rows));
                let (session, worker) = Session::new(client.clone(), target, geometry, true, cx.stream_waker());
                let task = cx.spawn_task(worker);
                (Some(session), task, Status::Connecting)
            }
            Err(error) => (None, None, Status::Disconnected(error.message)),
        };
        let term = Terminal::live(size, session.as_ref().map(Session::input));
        Some(Pane { scope, client, term, measured, live: Some(Live { session, _task: task, status, previous: None }) })
    }

    /// Takes what the sessions have said, a bounded amount of it. True when something shown changed.
    pub fn drain(&mut self, env: Env, i: &Inputs) -> bool {
        let mut messages = Vec::new();
        // Bound work on the UI thread when one or more sessions are producing a lot of output.
        for (panes, limit) in
            [(self.workspace.as_mut_slice(), 16), (self.task.as_mut_slice(), 16), (&mut self.cache[..], 4)]
        {
            for pane in panes {
                let Some(session) = pane.live.as_mut().and_then(|live| live.session.as_mut()) else { continue };
                for _ in 0..limit {
                    let Ok(event) = session.events.try_recv() else { break };
                    messages.push((pane.scope.clone(), event));
                }
            }
        }
        let mut changed = false;
        for (scope, event) in messages {
            changed |= self.apply(env, i, &scope, event);
        }
        changed
    }

    pub(super) fn apply(&mut self, env: Env, i: &Inputs, scope: &Scope, event: Event) -> bool {
        if !env
            .hosts
            .iter()
            .find(|h| h.id() == scope.target.host)
            .is_some_and(|host| host.generation() == scope.generation)
        {
            return false;
        }
        let visible = !env.hidden
            && Slot::ALL.into_iter().any(|slot| self.pane(env, i, slot).is_some_and(|pane| pane.scope == *scope));
        let Some(pane) =
            self.workspace.iter_mut().chain(&mut self.task).chain(&mut self.cache).find(|pane| pane.scope == *scope)
        else {
            return false;
        };
        let Some(live) = &mut pane.live else { return false };
        match event {
            Event::Output(bytes) => pane.term.output(&bytes),
            Event::Status(status) => {
                if live.status == Status::Connected && status != Status::Connected {
                    let text = pane.term.all_text();
                    if !text.is_empty() {
                        live.previous = Some(text);
                    }
                }
                pane.term.set_writable(status == Status::Connected);
                live.status = status;
            }
        }
        visible
    }
}

fn pending(i: &Inputs, slot: Slot) -> Option<&BoxRef> {
    i.pending[slot.index()].as_ref()
}
