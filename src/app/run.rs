//! The clocks, and landing each answer.

use super::*;

impl State {
    /// Land answers and run the clocks. True when anything a view reads changed.
    /// A notice belongs to the page it appeared on: opening another page or box clears it.
    pub(super) fn expire_notice(&mut self) -> bool {
        let here = (self.shell.page(), self.selection.selected().cloned());
        let Some((text, _)) = &self.notice else {
            self.notice_seen = None;
            return false;
        };
        match &self.notice_seen {
            Some((seen, at)) if seen == text => {
                if *at == here {
                    return false;
                }
                self.notice = None;
                self.notice_seen = None;
                true
            }
            _ => {
                self.notice_seen = Some((text.clone(), here));
                false
            }
        }
    }

    pub fn tick(&mut self, now: f64) -> bool {
        let mut changed = self.action_sheet_wake().is_some_and(|at| now >= at);
        self.now = now;
        if self.report_deadline.get().is_some_and(|(_, at)| at.is_finite() && crate::activity::now() >= at) {
            self.report_deadline.set(None);
            self.activity_revision = self.activity_revision.wrapping_add(1);
            changed = true;
        }
        for msg in self.jobs.drain() {
            changed |= self.apply(msg, now);
        }
        changed |= self.expire_notice();
        changed |= self.hosting(|h, cx| h.tick(cx));
        changed |= self.sync_new_box_host();
        self.poll_notifications(now);
        changed |= self.reconcile_task_rail();
        changed |= self.tick_details(now, true);
        changed |= self.tick_box_link();
        changed |= self.tick_extras();
        self.tick_task_changes();
        changed |= self.tick_approvals(now);
        changed |= self.leave_idle_review();
        changed |= self.keep_github_setup();
        changed |= self.tick_usage(now, false);
        changed |= self.tick_shell(now);
        changed |= self.sync_terminal();
        changed |= self.drain_terminal();
        changed |= self.tick_services(now);
        self.tick_shell_previews();
        changed |= self.sync_files();
        changed |= self.tick_file_drag(now);
        changed |= self.tick_desktop(now);
        if self.leader.expired(now) {
            self.leader.keys = None;
            changed = true;
        }
        if self.save_at.is_some_and(|at| now >= at) {
            changed |= self.flush_prefs();
        }
        // The recovery banner counts down each second: a change only when a shown second moves,
        // or every frame would be redrawn for as long as a computer is reconnecting.
        let moved = self.hosts.countdown_moved(now);
        changed || moved
    }

    /// When the next clock fires, for `wake_at`.
    pub fn next_wake(&self) -> Option<f64> {
        let mut at: Vec<f64> = self.next_notification_wake().into_iter().collect();
        at.extend(self.hosts.next_wake(&self.prefs, self.now));
        if self.leader.active() {
            at.push(self.leader.started + crate::keys::LEADER_TIMEOUT);
        }
        at.extend(self.save_at);
        at.extend(self.terminal_next_wake());
        at.extend(self.services_wake());
        at.extend(self.task_changes_wake());
        at.extend(self.approvals_wake());
        at.extend(self.report_wake());
        at.extend(self.usage_wake());
        at.extend(self.shell_wake());
        at.extend(self.desktops.next_wake(self.now));
        at.extend(self.file_drag_wake());
        at.extend(self.details_wake());
        at.extend(self.action_sheet_wake());
        at.extend(self.extras_wake());
        at.extend(self.shell_preview_wake());
        at.into_iter().reduce(f64::min)
    }

    pub fn apply(&mut self, msg: Msg, now: f64) -> bool {
        // The one place an answer is dropped for a connection that has been replaced.
        if let Some((host, generation)) = msg.asked_of()
            && !self.hosts.is_current(host, generation)
        {
            return false;
        }
        match msg {
            Msg::Services { slot, epoch, update } => self.apply_services(slot, epoch, update, now),
            Msg::Terminals(message) => self.update_terminals(*message),
            Msg::Approvals(message) => self.update_approvals(*message, now),
            Msg::Editor(update) => match *update {
                crate::features::box_editor::Update::Discovered { id, launchers, cli } => {
                    self.apply_editor_discovery(id, launchers, cli)
                }
                update => {
                    self.apply_editor(update);
                    true
                }
            },
            Msg::ReadFinished { host, generation, scheduled, message } => {
                if !self.hosts.read_finished(&host, generation, scheduled) {
                    return false;
                }
                self.apply(*message, now)
            }
            msg => {
                self.apply_other(msg, now);
                true
            }
        }
    }

    pub(super) fn apply_other(&mut self, msg: Msg, now: f64) {
        match msg {
            Msg::Services { .. }
            | Msg::Approvals(_)
            | Msg::ReadFinished { .. }
            | Msg::Editor(_)
            | Msg::Terminals(_) => unreachable!(),
            Msg::NewBox(update) => self.apply_new_box(update),
            Msg::SourceDelivered { target, result, .. } => self.apply_source_delivery(target, result),
            Msg::Notifications(reply) => self.apply_notification(*reply, now),

            Msg::Task(update) => self.apply_task_rail(*update),
            Msg::Extra(update) => self.apply_extras(update),
            Msg::Shell(update) => self.apply_shell(update, now),
            Msg::Files { identity, sequence, update } => self.apply_files(identity, sequence, update),
            Msg::Usage(reply) => self.apply_usage(reply, now),
            Msg::Harness(message) => self.update_harness(*message),
            Msg::Managers(message) => self.update_managers(*message),
            Msg::Chat(message) => self.update_chat(*message),
            Msg::Onboarding(message) => self.update_onboarding(*message),
            Msg::PoolResources(target, reply) => self.apply_pool_reply(target, reply),
            Msg::Github(message) => {
                let mut cx = crate::cx!(self);
                self.github.update(&mut cx, message);
                self.settle();
            }
            Msg::Host(scope, message) => match message {
                HostMsg::HomeSecrets(secrets) => self.apply_home_secrets(&scope.host, secrets),
                message => self.update_host(scope, message, now),
            },
            Msg::GithubSetup(update) => self.apply_github_setup(*update),
            Msg::Details(message) => self.update_details(*message, now),
            Msg::Boxes(message) => self.update_boxes(*message),
        }
    }
}
