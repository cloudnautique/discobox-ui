//! Reading what a task pane shows: its terminal, or its Changes session.

use super::{Changes, PaneUpdate, TaskRail, TerminalPreview, Update};
use crate::api::Api;
use crate::app::{BoxRef, Msg};
use crate::client::ClientError;
use crate::cx::Cx;
use crate::features::audit_tools::{checked_session, session_screen};

impl TaskRail {
    /// Reads the task's terminal. `terminals_live`: terminals may attach, so a running agent is
    /// shown live and needs no stored screen.
    pub fn read_terminal(&mut self, cx: &mut Cx, target: BoxRef, running: bool, terminals_live: bool) {
        let Some(h) = cx.host(&target.host) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let generation = h.generation();
        let pane_generation = self.surface.pane().map(|pane| pane.generation);
        let connected = h.connection().is_connected() && pane_generation == Some(generation);
        let live = running && (h.is_demo() || terminals_live && h.transport().terminal_transport().is_some());
        let client = h.transport().clone();
        self.next_ticket += 1;
        let ticket = self.next_ticket;
        let Some(pane) = self.surface.pane_mut() else { return };
        pane.ticket = ticket;
        pane.terminal = None;
        if !connected {
            pane.terminal = Some(Err(ClientError::new("The task’s computer disconnected.")));
            return;
        }
        cx.spawn(move || {
            let api = Api::new(client, project);
            let result = api.execs(&target.id).map_err(ClientError::from).and_then(|list| {
                let exec = list
                    .execs
                    .into_iter()
                    .filter(|e| e.tty && e.id != "primary")
                    .min_by_key(|e| (!e.is_harness(), !e.primary))
                    .ok_or_else(|| ClientError::new("No agent terminal is available for this task."))?;
                let screen = (!(live && exec.is_harness() && exec.is_running()))
                    .then(|| session_screen(&api, &target.id, &exec.id));
                Ok(TerminalPreview { exec: Box::new(exec), screen })
            });
            Msg::Task(Box::new(Update { target, generation, ticket, content: PaneUpdate::Terminal(result) }))
        });
    }

    /// Reads the Changes tab: the diff tool's terminal screen, or the session to show first.
    pub fn read_changes(&mut self, cx: &mut Cx, target: BoxRef) {
        let Some(host) = cx.host(&target.host).filter(|h| h.connection().is_connected()) else { return };
        let Some(api) = host.api() else { return };
        let generation = host.generation();
        let Some(pane) = self.surface.pane_mut() else { return };
        if let Changes::Session(session) = &mut pane.changes {
            if let Some((box_id, exec)) = session.request_screen() {
                let ticket = pane.changes_ticket;
                cx.spawn(move || {
                    Msg::Task(Box::new(Update {
                        target,
                        generation,
                        ticket,
                        content: PaneUpdate::ChangesScreen(session_screen(&api, &box_id, &exec)),
                    }))
                });
            }
            return;
        }
        if matches!(pane.changes, Changes::Loading) {
            return;
        }
        pane.changes = Changes::Loading;
        self.next_ticket += 1;
        let ticket = self.next_ticket;
        pane.changes_ticket = ticket;
        let running = pane.running;
        cx.spawn(move || {
            let result = if running {
                checked_session(api.open_tool(&target.id, "ai.discobox.diff", None).map_err(ClientError::from))
                    .map(Some)
            } else {
                api.execs(&target.id).map_err(ClientError::from).map(|list| {
                    list.execs
                        .into_iter()
                        .rev()
                        .find(|exec| {
                            !exec.id.is_empty()
                                && exec.id != "primary"
                                && exec.tty
                                && !exec.primary
                                && exec.metadata.get("tool").is_some_and(|tool| tool == "ai.discobox.diff")
                                && exec.metadata.get("review").is_none_or(|review| review != "true")
                        })
                        .map(Box::new)
                })
            };
            Msg::Task(Box::new(Update { target, generation, ticket, content: PaneUpdate::Changes(result) }))
        });
    }
}
