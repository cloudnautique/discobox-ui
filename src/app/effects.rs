//! What a feature asked of its `Cx`: settling its patched preferences and applying its effects.

use super::*;

impl State {
    /// Settles what a feature asked of its `Cx`: saves patched preferences, then applies the
    /// effects it (and any it caused) asked for, oldest first, to a depth of `cx::DEPTH_LIMIT`.
    ///
    /// Not re-entrant: a handler that calls a glue method which settles gets a no-op, and what it
    /// asked for waits in the queue for the drain already running. (A nested drain used to end with
    /// the depth reset to 0, so a cycle that nested first never reached the cut.)
    pub(crate) fn settle(&mut self) {
        if self.settling {
            return;
        }
        self.settling = true;
        loop {
            if std::mem::take(&mut self.prefs_patched) {
                self.prefs_changed();
            }
            let Some((depth, effect)) = self.effects.next() else { break };
            self.effect_depth = depth;
            self.apply_effect(effect);
        }
        self.settling = false;
        self.effect_depth = 0;
        let dropped = self.effects.take_dropped();
        if dropped > 0 {
            crate::diag::log("effects", format!("{dropped} effects dropped past the depth limit"));
        }
    }

    /// Applies one effect as the drain would, for a test that looks at its result alone.
    #[cfg(test)]
    pub(crate) fn apply_one_effect(&mut self, effect: crate::cx::Effect) {
        self.settling = true;
        self.apply_effect(effect);
        self.settling = false;
    }

    pub(super) fn apply_effect(&mut self, effect: crate::cx::Effect) {
        use crate::cx::Effect;
        debug_assert!(self.settling, "effects are applied only by the one drain in settle()");
        match effect {
            Effect::RefreshHost(id) => self.refresh_host(&id),
            Effect::SelectBox(target) => self.select(target),
            Effect::OpenPage(page) => self.shell.set_page(page),
            Effect::NewestReport { target, newest } => {
                let newest = newest.as_ref().map(|(path, title)| (path.as_str(), title.as_str()));
                self.observe_home_report(&target, newest, crate::activity::now());
            }
            Effect::ToggleFiles => self.toggle_files(),
            Effect::FocusAgent => self.request_agent_focus(),
            Effect::ShowTerminals => self.show_terminals(),
            Effect::Deselect => self.selection.deselect(),
            Effect::AttachTerminal(target) => {
                self.selection.go_live(target);
                self.focus.want_terminal();
            }
            // Archive and purge are not asked for this way: they carry a confirmation (`Destroy`).
            Effect::BoxAction(_, action) if matches!(action, "archive" | "purge") => {
                crate::diag::log("destroy", format!("refused an unconfirmed {action} request"));
            }
            Effect::BoxAction(target, action) => self.box_action(&target, action, None),
            Effect::Destroy(destruction) => self.boxing(|b, cx| b.destroy(cx, destruction)),
            Effect::BoxMade { host, generation, sandbox } => self.hosts.box_made(&host, generation, *sandbox),
            Effect::DeliverSource(receipt) => self.deliver_source(receipt),
            Effect::OpenChosen(target) => {
                if self.prefs.scope.as_ref().is_some_and(|s| *s != target.host) {
                    self.set_scope(None);
                }
                self.select(target);
            }
            Effect::EndLiveSelection => self.selection.end_live(),
            Effect::HideFiles => self.files.set_visible(false),
            Effect::BoxSelected { target, interactive, changed, running } => {
                if changed {
                    self.shells.close_dialog();
                    self.shell.forget_tabs();
                    if !interactive {
                        self.files.set_visible(false);
                    }
                }
                // Opening a box with a live terminal, workers and managers alike, lands on that
                // terminal with the keyboard there, ready to type a prompt, docked or not. A box
                // without a live terminal (stopped, sleeping) is only read; nothing is attached to it.
                if interactive && running {
                    self.request_agent_focus();
                }
                let _ = target;
            }
            Effect::ReadStarted(host) => {
                self.hosts.read_started(&host);
            }
            Effect::HostLink { host, disconnected } => self.host_link(&host, disconnected),
            Effect::InventoryRead { host, now } => {
                self.flush_deliveries(&host);
                self.reconcile_inventory_selection(&host);
                self.notify_about_boxes(&host, now);
                self.observe_home_boxes(&host, crate::activity::now());
            }
            Effect::ApprovalsInventory { host, now } => self.approval_inventory_changed(&host, now),
            Effect::HostProject { host, project } => self.notification_project(&host, &project),
            Effect::HostProjectChanged(host) => self.forget_host_selection(&host),
            Effect::ScopeTo(host) => self.set_scope(Some(host)),
            Effect::HostsDropped => self.forget_missing_hosts(),
            Effect::ApprovalNotices { host, now } => self.approval_notices_changed(&host, now),
            Effect::OpenOnboarding(step) => self.open_onboarding(step),
            Effect::LedgerRecord { address, id, purpose } => self.ledger.record(&address, &id, purpose),
            Effect::LedgerForget { address, id } => self.ledger.forget(&address, &id),
            Effect::NameBox { target, name, tags } => self.spawn_meta(&target, &name, tags, None),
            Effect::BoxRemoved { host, id } => self.hosts.box_gone(&host, &id),
            Effect::ClearBoxSelection => self.selection.clear_picks(),
            Effect::RereadHarness { host, harness } => self.reread_harness(&host, &harness),
            Effect::Unpick(target) => self.selection.unpick(&target),
            Effect::GoLiveIfSelected(target) => self.selection.go_live_if_selected(target),
            Effect::Purged(target) => {
                self.hosts.box_gone(&target.host, &target.id);
                self.reconcile_inventory_selection(&target.host);
            }
            Effect::Github(command) => {
                if let Some(note) = self.github.apply(command) {
                    self.notice = Some((join_notices(self.notice.take(), note), true));
                }
            }
            #[cfg(test)]
            Effect::NestedCycle => {
                self.cycles_applied += 1;
                assert!(self.cycles_applied < 100, "the depth cut never came");
                self.settle();
                let mut cx = crate::cx!(self);
                cx.emit(Effect::NestedCycle);
            }
            #[cfg(test)]
            Effect::Cycle => {
                self.cycles_applied += 1;
                let mut cx = crate::cx!(self);
                cx.emit(Effect::Cycle);
            }
        }
    }
}

/// A note about a secret left behind, after whatever the person was already told (where their
/// edited files were saved, say): both stay visible, the earlier first.
fn join_notices(earlier: Option<(String, bool)>, note: String) -> String {
    match earlier {
        Some((text, _)) if !text.is_empty() && text != note => format!("{text} {note}"),
        _ => note,
    }
}

#[cfg(test)]
mod notice_tests {
    use super::join_notices;

    #[test]
    fn a_secret_left_behind_is_said_after_the_saved_files_not_instead() {
        let saved = "They are saved in /x on this computer.".to_string();
        let left = "The GitHub secret a is still in Credentials.".to_string();
        assert_eq!(join_notices(Some((saved.clone(), true)), left.clone()), format!("{saved} {left}"));
        assert_eq!(join_notices(None, left.clone()), left);
        assert_eq!(join_notices(Some((left.clone(), true)), left.clone()), left);
    }
}
