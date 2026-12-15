//! The Settings window itself: its state's behaviour, polling and keys.

use super::*;

fn drafts<K: Copy, F: Fn(K) -> String>(keys: &[K], value: F) -> Vec<(K, TextEdit)> {
    keys.iter().map(|k| (*k, TextEdit::new(value(*k)))).collect()
}

impl Settings {
    pub fn new(prefs: Prefs) -> Settings {
        let mut s = Settings {
            tab: Tab::Appearance,
            testing_notifications: false,
            notification_test: None,
            launch_recovery_disabled: prefs.disable_terminal_recovery,
            launch_guest_reads_disabled: prefs.disable_automatic_guest_reads,
            prefs,
            hosts: Vec::new(),
            legacy_identity_used: crate::net::identity::legacy_used(),
            selected: None,
            computer_name: TextEdit::new(""),
            system_computer_name: crate::prefs::system_computer_name(),
            catalog: Panel::default(),
            harness_manager: Default::default(),
            is_harness_window: false,
            fit_pending: true,
            credentials: crate::credentials::Panel::default(),
            github: Default::default(),
            github_app_name: TextEdit::new(crate::features::github::app::suggested_name()),
            github_app_owner: TextEdit::new(""),
            github_app_public: false,
            github_app_admin: false,
            github_token: TextEdit::new(""),
            github_scope: TextEdit::new(""),
            catalog_host: None,
            editor: None,
            next_test_id: 0,
            removing: None,
            shortcut_drafts: Vec::new(),
            command_drafts: Vec::new(),
            leader: 'a',
            jobs: Jobs::new(),
            title: String::new(),
            popup: None,
            psycho: crate::ui::psycho::PsychoUi::start_settings(),
        };
        s.computer_name = TextEdit::new(s.prefs.computer_name.clone().unwrap_or_default());
        s.reset_keybinding_drafts();
        s
    }

    pub fn load(&mut self, snapshot: Snapshot) {
        if !self.computer_name.focused {
            self.computer_name = TextEdit::new(snapshot.prefs.computer_name.clone().unwrap_or_default());
        }
        self.prefs = snapshot.prefs;
        self.hosts = snapshot.hosts;
        self.legacy_identity_used = snapshot.legacy_identity_used;
        if self.selected.as_ref().is_none_or(|id| !self.hosts.iter().any(|h| &h.id == id)) {
            self.selected = self.hosts.first().map(|h| h.id.clone());
        }
        if self.catalog_row().is_none() {
            self.catalog_host = snapshot.active_host;
        }
        self.sync_catalog();
    }

    pub fn set_tab(&mut self, tab: Tab) {
        if self.tab == Tab::Credentials && tab != Tab::Credentials {
            self.clear_github_drafts();
            self.github.close_token_form();
        }
        self.tab = tab;
        self.sync_catalog();
    }

    /// Change a preference here and in the main window, which saves it.
    pub fn patch(&mut self, f: impl Fn(&mut Prefs) + Send + 'static) {
        f(&mut self.prefs);
        to_main(move |s, _| {
            f(&mut s.prefs);
            s.prefs_applied();
        });
    }

    /// Change the saved connections; the main window adds, reconfigures or drops computers.
    fn patch_connections(&mut self, saved: Vec<ConnectionProfile>, show_boxes_for: Option<String>) {
        self.prefs.saved_connections = saved.clone();
        to_main(move |s, _| {
            s.prefs.saved_connections = saved;
            s.prefs_applied();
            crate::hosts::sync(s, show_boxes_for.as_deref());
        });
    }

    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        for msg in self.jobs.drain() {
            self.apply(msg);
            changed = true;
        }
        let legacy_used = crate::net::identity::legacy_used();
        if self.legacy_identity_used != legacy_used {
            self.legacy_identity_used = legacy_used;
            changed = true;
        }
        // The computer's name saves as it's typed; blank is the system's name.
        let typed = self.computer_name.text.trim().to_string();
        let typed = if typed.is_empty() { None } else { Some(typed) };
        if typed != self.prefs.computer_name {
            self.patch(move |p| p.computer_name = typed.clone());
            changed = true;
        }
        if let Some(e) = &mut self.editor {
            changed |= e.observe();
        }
        changed
    }

    pub fn test_notification(&mut self) {
        if cfg!(test) || self.testing_notifications {
            return;
        }
        self.testing_notifications = true;
        self.notification_test = None;
        self.jobs.spawn(|| Msg::NotificationTest(crate::features::notifications::Notice::test().deliver()));
    }

    pub(super) fn apply(&mut self, msg: Msg) {
        if let Msg::NotificationTest(result) = msg {
            self.testing_notifications = false;
            self.notification_test = Some(result);
            return;
        }
        if let Msg::HarnessManagement(reply) = msg {
            self.apply_harness(reply);
            return;
        }
        if let Msg::Catalog(reply) = msg {
            self.catalog.apply(reply);
            return;
        }
        if let Msg::Credential(reply) = msg {
            self.apply_credential(reply);
            return;
        }
        if let Msg::Github(update) = msg {
            self.apply_github(*update);
            return;
        }
        let Some(e) = &mut self.editor else { return };
        match msg {
            Msg::NotificationTest(_)
            | Msg::Catalog(_)
            | Msg::HarnessManagement(_)
            | Msg::Credential(_)
            | Msg::Github(_) => {
                unreachable!()
            }
            Msg::Tested { id, name, result } => {
                e.observe();
                if e.test_id != Some(id) {
                    return;
                }
                e.test_id = None;
                e.tested = None;
                match result {
                    Ok(()) => e.tested = Some(name),
                    Err((message, unauthorized)) => {
                        e.error = Some(message);
                        if unauthorized && e.kind == Kind::Remote {
                            e.enrollment = true;
                            self.load_identity();
                        }
                    }
                }
            }
            Msg::PeerId(result) => {
                e.loading_identity = false;
                match result {
                    Ok(id) => e.peer_id = Some(id),
                    Err(message) => e.error = Some(message),
                }
            }
        }
    }

    // ---- connections ---------------------------------------------------------------------

    pub fn selected_row(&self) -> Option<&HostRow> {
        self.selected.as_ref().and_then(|id| self.hosts.iter().find(|h| &h.id == id))
    }

    pub fn edit(&mut self, saved: Option<usize>) {
        let profile = saved.and_then(|i| self.prefs.saved_connections.get(i));
        self.editor = Some(Editor::new(profile));
    }

    pub fn save_editor(&mut self) {
        let Some(e) = &mut self.editor else { return };
        let profile = match e.profile() {
            Ok(p) => p,
            Err(message) => {
                e.error = Some(message);
                return;
            }
        };
        let original = e.original.clone();
        let mut saved: Vec<ConnectionProfile> = self
            .prefs
            .saved_connections
            .iter()
            .filter(|c| Some(&c.endpoint) != original.as_ref() && c.endpoint != profile.endpoint)
            .cloned()
            .collect();
        if profile.endpoint.trim() != "unix://" {
            saved.push(profile.clone());
        }
        self.selected = Endpoint::parse(&profile.endpoint).ok().map(|e| e.key());
        self.editor = None;
        self.patch_connections(saved, self.selected.clone());
    }

    pub fn confirm_remove(&mut self) {
        let Some(i) = self.removing.take() else { return };
        let mut saved = self.prefs.saved_connections.clone();
        if i < saved.len() {
            saved.remove(i);
        }
        self.selected = self.hosts.first().map(|h| h.id.clone());
        self.patch_connections(saved, None);
    }

    pub fn connect(&mut self, id: &str, action: ComputerAction) {
        let id = id.to_owned();
        to_main(move |s, _| action.apply(s, &id));
    }

    pub fn disconnect(&mut self, id: &str) {
        let id = id.to_string();
        to_main(move |s, _| s.disconnect(&id));
    }

    pub(super) fn begin_connection_test(&mut self) -> Option<(u64, ConnectionProfile)> {
        let e = self.editor.as_mut()?;
        e.observe();
        e.tested = None;
        let profile = match e.profile() {
            Ok(p) => p,
            Err(message) => {
                e.error = Some(message);
                return None;
            }
        };
        self.next_test_id = self.next_test_id.wrapping_add(1);
        let id = self.next_test_id;
        e.error = None;
        e.test_id = Some(id);
        Some((id, profile))
    }

    /// "Test Connection": read the default project over a fresh client. It only reads, and
    /// never touches the main window's connection.
    pub fn test(&mut self) {
        let Some((id, profile)) = self.begin_connection_test() else { return };
        self.jobs.spawn(move || {
            let name = profile.name.clone();
            let address = profile.endpoint.clone();
            let failed =
                move |e: ClientError| (crate::net::diagnosis::report(&address, &e), e.kind == ErrorKind::Unauthorized);
            let result = Endpoint::parse(&profile.endpoint)
                .map_err(|m| ClientError::new(m).kind(ErrorKind::Transport))
                .and_then(|endpoint| {
                    let options =
                        IrohOptions { relays: profile.relays(), direct_only: profile.direct_only, identity: None };
                    crate::api::Server::new(std::sync::Arc::new(ApiClient::new(endpoint, options)))
                        .reachable()
                        .map_err(ClientError::from)
                })
                .map_err(failed);
            Msg::Tested { id, name, result }
        });
    }

    /// "Show My Peer ID": the enrolled key this app uses for remote connections.
    pub fn load_identity(&mut self) {
        let Some(e) = &mut self.editor else { return };
        if e.loading_identity {
            return;
        }
        e.loading_identity = true;
        self.jobs.spawn(|| {
            Msg::PeerId(
                crate::net::identity::load()
                    .map(|key| PeerId(key.verifying_key().to_bytes()).display())
                    .map_err(|f| format!("{}. {}", f.step.title(), f.message)),
            )
        });
    }

    pub fn resolved_name(&self) -> String {
        self.prefs
            .computer_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(self.system_computer_name)
            .to_owned()
    }

    // ---- keybindings ---------------------------------------------------------------------

    pub fn reset_keybinding_drafts(&mut self) {
        let shortcuts = self.prefs.app_shortcuts.clone().unwrap_or_default();
        let bindings = self.prefs.bindings();
        self.set_drafts(&shortcuts, &bindings);
    }

    fn set_drafts(&mut self, shortcuts: &AppShortcuts, bindings: &CommandBindings) {
        self.shortcut_drafts = drafts(&AppAction::ALL, |a| shortcuts.spec(a).to_string());
        self.command_drafts = drafts(&Command::ALL, |c| {
            bindings.bindings.get(&c).cloned().unwrap_or_else(|| c.default_keys().to_string())
        });
        self.leader = bindings.leader;
    }

    pub fn restore_default_keybindings(&mut self) {
        self.set_drafts(&AppShortcuts::default(), &CommandBindings::default());
    }

    pub fn draft_shortcuts(&self) -> AppShortcuts {
        AppShortcuts(self.shortcut_drafts.iter().map(|(a, t)| (*a, t.text.trim().to_string())).collect())
    }

    pub fn draft_bindings(&self) -> CommandBindings {
        CommandBindings {
            leader: self.leader,
            bindings: self.command_drafts.iter().map(|(c, t)| (*c, t.text.trim().to_string())).collect(),
        }
    }

    pub fn shortcut_errors(&self) -> BTreeMap<AppAction, String> {
        self.draft_shortcuts().errors()
    }

    pub fn command_errors(&self) -> BTreeMap<Command, String> {
        self.draft_bindings().errors()
    }

    pub fn keybindings_valid(&self) -> bool {
        self.draft_shortcuts().validate().is_ok() && self.draft_bindings().validate().is_ok()
    }

    pub fn keybindings_changed(&self) -> bool {
        self.shortcut_drafts.iter().any(|(action, draft)| {
            let saved = self.prefs.app_shortcuts.as_ref().map_or_else(|| action.default_chord(), |s| s.spec(*action));
            draft.text.trim() != saved
        }) || self.draft_bindings() != self.prefs.bindings()
    }

    pub fn save_keybindings(&mut self) {
        if !self.keybindings_valid() || !self.keybindings_changed() {
            return;
        }
        let (shortcuts, bindings) = (self.draft_shortcuts(), self.draft_bindings());
        let shortcuts = if shortcuts == AppShortcuts::default() { None } else { Some(shortcuts) };
        let bindings = if bindings == CommandBindings::default() { None } else { Some(bindings) };
        self.patch(move |p| {
            p.app_shortcuts = shortcuts.clone();
            p.command_bindings = bindings.clone();
        });
    }

    // ---- diagnostics ---------------------------------------------------------------------

    pub fn restore_normal_refresh(&mut self) {
        self.patch(|p| {
            p.discobox_refresh_policy = Default::default();
            p.disable_terminal_recovery = false;
            p.disable_automatic_guest_reads = false;
        });
    }
}

// ---- the window ---------------------------------------------------------------------------

pub fn init() -> Settings {
    let mut w = Settings::new(Prefs::load());
    // `DISCOBOX_SNAP_APPEARANCE=light|dark` picks the theme of a `--snap` scene, as in the main window.
    if crate::flag("snap").is_some()
        && let Ok(key) = std::env::var("DISCOBOX_SNAP_APPEARANCE")
    {
        w.prefs.app_appearance = crate::theme::Appearance::from_key(&key);
    }
    w
}

pub fn setup(w: &mut Settings, waker: Waker) {
    w.psycho.set_waker(waker.clone());
    w.jobs.set_waker(waker);
}

pub fn poll(w: &mut Settings, now: f64, tx: &mut Tx) -> bool {
    if std::mem::take(&mut w.fit_pending) {
        crate::window_fit::apply(tx, if w.is_harness_window { (760.0, 700.0) } else { (640.0, 680.0) }, (560.0, 480.0));
    }
    let changed = w.tick() | crate::ui::psycho::PsychoUi::poll_settings(w, now, tx);
    let title = if w.is_harness_window {
        w.harness_manager.current.as_ref().map_or_else(|| "Harness".into(), |m| m.name.clone())
    } else {
        w.tab.title().to_string()
    };
    if title != w.title {
        tx.set_title(title.clone());
        w.title = title;
    }
    changed
}

pub fn on_key(w: &mut Settings, ev: &rune::KeyEvent, tx: &mut Tx) -> bool {
    // ⌘S / Ctrl+S saves keybindings, as discobox-ui's Save Keybindings does.
    if w.tab == Tab::Keybindings && rune::Chord::parse("mod+s").is_ok_and(|c| c.matches(ev)) {
        w.save_keybindings();
        return true;
    }
    // ⌘W closes the window on macOS, Ctrl+W elsewhere.
    if rune::Chord::parse("mod+w").is_ok_and(|c| c.matches(ev)) {
        tx.close_window();
        return true;
    }
    false
}
