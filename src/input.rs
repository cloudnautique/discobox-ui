use crate::app::State;
use crate::*;

pub(crate) fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
    static FITTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !FITTED.swap(true, std::sync::atomic::Ordering::Relaxed) && flag("snap").is_none() && flag("scene").is_none() {
        window_fit::apply(tx, (1320.0, 850.0), (1000.0, 650.0));
    }
    let hinted = s.reachability.as_ref().is_some_and(|monitor| monitor.take_hint());
    if hinted {
        s.connection_hint();
    }
    let mut changed = s.tick(now) || hinted;
    startup_marks(s);
    changed |= ui::psycho::PsychoUi::<ui::psycho::Action>::poll(s, now, tx);
    if s.take_agent_focus() {
        tx.focus_when_shown(if s.terminal().is_some() { ui::terminal::FOCUS_KEY } else { "pane-agent" }, false);
        changed = true;
    }
    if s.take_terminal_focus() {
        let live = s.terminal().is_some() || s.on_signin() || s.on_onboarding_agent();
        tx.focus_when_shown(if live { ui::terminal::FOCUS_KEY } else { "pane-agent" }, false);
        changed = true;
    }
    if let Some(url) = s.take_open_link() {
        let _ = tx.open_url(url.as_str());
    }
    settings::sync(s);
    if let Some(at) = s.next_wake() {
        tx.wake_at(at);
    }
    let title = ui::window_title(s);
    if title != s.title {
        tx.set_title(title.clone());
        s.title = title;
    }
    changed
}

/// Under `DISCOBOX_CALL_LOG`, says when the window first polled and when every computer had listed
/// its boxes, on the clock `--demo-boxes` calls are logged on.
fn startup_marks(s: &State) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static SAID: AtomicU8 = AtomicU8::new(0);
    if std::env::var_os("DISCOBOX_CALL_LOG").is_none() {
        return;
    }
    if SAID.load(Ordering::Relaxed) == 0 {
        SAID.store(1, Ordering::Relaxed);
        client::timed::mark("first poll");
    }
    if SAID.load(Ordering::Relaxed) == 1 && s.hosts.iter().all(|h| h.loaded()) {
        SAID.store(2, Ordering::Relaxed);
        client::timed::mark("every computer listed");
    }
}

pub(crate) fn route_app_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.new_box.is_some()
        || s.action_sheet().is_some()
        || s.editor_modal()
        || s.extras.tools.is_some()
        || s.shells.dialog().is_some()
    {
        return false;
    }
    let now = s.now;
    // The leader works everywhere but in a text field, where Ctrl-A keeps its own meaning.
    if !tx.text_focused() || s.leader.active() {
        let bindings = s.bindings.clone();
        if tx.key_repeat() && bindings.leader_chord().matches(ev) {
            return true;
        }
        match s.leader.feed(ev, &bindings, now) {
            LeaderOutcome::Pass => {}
            LeaderOutcome::Run(command) => {
                run_command(s, command, tx);
                return true;
            }
            LeaderOutcome::Unknown => {
                s.notice =
                    Some((format!("No command for that key. Press {} ? for the list.", bindings.leader_label()), true));
                return true;
            }
            LeaderOutcome::Literal(byte) => {
                if let Some(slot) = ui::terminal::focused_slot(tx.focused())
                    && let Some(terminal) = s.terminal_mut_in(slot)
                {
                    terminal.send_literal(byte);
                }
                return true;
            }
            LeaderOutcome::Pending | LeaderOutcome::Cancelled | LeaderOutcome::Tab(_) => return true,
        }
    }
    if let Some(action) = s.shortcuts.matching(ev) {
        run_action(s, action, tx);
        return true;
    }
    if keys::fixed_refresh().matches(ev) {
        s.refresh();
        return true;
    }
    if keys::fixed_settings().matches(ev) {
        settings::open(s, None);
        return true;
    }
    if keys::fixed_sidebar().matches(ev) {
        s.toggle_sidebar();
        return true;
    }
    // On a manager the panel's chord hides and shows the pane beside its chat.
    if keys::fixed_panel().matches(ev) && (s.panel_available() || s.selected_manager().is_some()) {
        s.toggle_panel();
        return true;
    }
    if keys::fixed_terminal().matches(ev) && s.selected_manager().is_some() {
        s.toggle_manager_terminal();
        return true;
    }
    false
}

pub(crate) fn on_key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.files.preview.is_some() {
        return ui::file_preview::key(s, ev, tx);
    }
    if s.new_box.is_some()
        || s.action_sheet().is_some()
        || s.editor_modal()
        || s.extras.tools.is_some()
        || s.shells.dialog().is_some()
    {
        return false;
    }
    if ui::terminal::focused_slot(tx.focused()).is_some_and(|slot| s.terminal_in(slot).is_some()) {
        return false;
    }
    if route_app_key(s, ev, tx) {
        return true;
    }
    if !s.chooser.is_open() && !s.commands_open && ui::psycho::asks_page::key(s, ev, tx.focused(), tx.text_focused()) {
        return true;
    }
    if tx.text_focused() {
        return false;
    }
    match ev.key {
        // The pane beside a manager's chat: Esc, outside its terminal, goes back to Summary.
        rune::Key::Escape
            if !s.chooser.is_open()
                && !s.commands_open
                && s.pane_shows().is_some_and(|p| p != crate::features::shell::PaneShows::Summary) =>
        {
            s.pane_to_summary();
            true
        }
        // Files beside the terminal: Esc, outside the terminal, goes back to the terminal alone.
        rune::Key::Escape if s.files.visible() && !s.chooser.is_open() && !s.commands_open => {
            s.close_files();
            true
        }
        // The task rail likewise: the open task goes back to the list, then the list closes.
        rune::Key::Escape if !s.chooser.is_open() && !s.commands_open && ui::psycho::tasks::escape(s, tx) => true,
        rune::Key::Delete if !s.chooser.is_open() && !s.commands_open => ui::actions::open_purge_for_selection(s),
        rune::Key::Up => {
            s.select_relative(-1);
            true
        }
        rune::Key::Down => {
            s.select_relative(1);
            true
        }
        _ => false,
    }
}

pub(crate) fn run_action(s: &mut State, action: AppAction, tx: &mut Tx) {
    let _ = tx;
    match action {
        AppAction::NewBox => ui::new_box::open(s, tx),
        AppAction::ToggleShells => s.toggle_shells(),
        AppAction::PreviousTab => s.move_shell_tab(-1),
        AppAction::NextTab => s.move_shell_tab(1),
        AppAction::PreviousPane => s.move_shell_pane(-1),
        AppAction::NextPane => s.move_shell_pane(1),
        AppAction::ToggleInspector => s.toggle_inspector(),
        AppAction::SwitchBox => s.open_chooser(),
        AppAction::Help => s.commands_open = true,
    }
}

/// The tool the Changes chord opens (UX-SPEC §3.2).
const CHANGES_TOOL: &str = "ai.discobox.diff";

pub(crate) fn run_command(s: &mut State, command: Command, tx: &mut Tx) {
    let _ = tx;
    match command {
        Command::Audit => ui::audit_tools::open_audit(s, tx),
        Command::Tools => s.open_tools(),
        Command::Changes => s.open_tool_now(CHANGES_TOOL),
        Command::Files => s.show_files_tab(),
        Command::PreviousBox => s.select_relative(-1),
        Command::NextBox => s.select_relative(1),
        Command::Refresh => s.refresh(),
        Command::Approvals => s.open_approvals(),
        Command::BoxChooser => s.open_chooser(),
        Command::Help => s.commands_open = true,
        Command::PreviousTerminal => s.move_shell_pane(-1),
        Command::NextTerminal => s.move_shell_pane(1),
        Command::Agent => s.request_agent_focus(),
        Command::Focus => s.toggle_focus_mode(),
        Command::Services => s.open_services(),
        Command::NewShell => s.new_shell(false),
        Command::Disconnect => {
            if let Some(id) = s.active_host().map(|h| h.id().to_owned()) {
                s.disconnect(&id);
            }
        }
    }
}

pub(crate) fn on_focus(s: &mut State, focused: bool, _: &mut Tx) {
    s.set_window_focus(focused);
    if focused {
        s.discover_editors(true);
    }
}

pub(crate) fn on_visibility(s: &mut State, visible: bool, _: &mut Tx) {
    s.set_window_visible(visible);
}

pub(crate) fn on_power(s: &mut State, event: PowerEvent, _: &mut Tx) {
    if let PowerEvent::DidWake { .. } = event {
        s.connection_hint();
    }
}
