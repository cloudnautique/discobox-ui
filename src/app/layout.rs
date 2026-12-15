//! Preference changes and the window's layout toggles.

use super::*;

impl State {
    /// Note a preference change; it's written shortly after the last one.
    pub fn prefs_changed(&mut self) {
        self.discover_editors(false);
        self.save_at = Some(self.now + SAVE_DELAY);
    }

    /// Write pending settings immediately. Returns true if a save error changed the notice.
    pub fn flush_prefs(&mut self) -> bool {
        if self.save_at.take().is_some()
            && let Some(path) = &self.prefs_path
            && let Err(e) = self.prefs.save_to(path)
        {
            self.notice = Some((format!("Couldn’t save settings: {e}"), true));
            return true;
        }
        false
    }

    pub fn set_scope(&mut self, scope: Option<String>) {
        if self.prefs.scope == scope {
            return;
        }
        self.prefs.scope = scope;
        self.prefs_changed();
        // A scope chosen shows fresh boxes: re-read inventories older than a few seconds.
        let now = self.now;
        let ids: Vec<String> = self
            .scoped_hosts()
            .filter(|h| h.connection().is_connected() && now - h.last_read() > STALE_SECONDS)
            .map(|h| h.id().to_owned())
            .collect();
        for id in ids {
            self.refresh_host(&id);
        }
        if let Some(host) = self.prefs.scope.clone()
            && self.selection.selected().is_none_or(|sel| sel.host != host)
        {
            self.restore_selection(&host);
        }
    }

    /// Preferences changed elsewhere (the Settings window): save them and re-read what derives
    /// from them.
    pub fn prefs_applied(&mut self) {
        self.shortcuts = self.prefs.shortcuts();
        self.bindings = self.prefs.bindings();
        self.sync_notification_preferences();
        self.prefs_changed();
    }

    /// *Details* is the panel at its Details section; there is no separate inspector.
    pub fn show_inspector(&mut self) {
        self.open_panel(crate::features::shell::PanelTab::Details);
    }

    pub fn toggle_inspector(&mut self) {
        self.toggle_details();
    }

    pub fn toggle_sidebar(&mut self) {
        self.prefs.sidebar_visible = !self.prefs.sidebar_visible;
        self.prefs_changed();
    }
}
