#[test]
fn enrollment_name_uses_the_cached_system_name_as_its_default() {
    let mut settings = Settings::new(Prefs::default());
    settings.system_computer_name = "Cached workstation";
    assert_eq!(settings.resolved_name(), "Cached workstation");
    settings.prefs.computer_name = Some("Custom computer".into());
    assert_eq!(settings.resolved_name(), "Custom computer");
    settings.prefs.computer_name = Some("   ".into());
    assert_eq!(settings.resolved_name(), "Cached workstation");
}

use super::*;
use crate::settings::editor::validated;

fn settings() -> Settings {
    Settings::new(Prefs::default())
}

#[test]
fn addresses_validate_with_discobox_ui_messages() {
    assert_eq!(validated("", "https://a.example", "", false).unwrap_err(), "Give this connection a name.");
    assert_eq!(
        validated("A", "https://u:p@a.example", "", false).unwrap_err(),
        "Server addresses must not contain credentials or a fragment."
    );
    assert_eq!(
        validated("A", "ftp://a.example", "", false).unwrap_err(),
        "Use a Discobox address, an absolute unix:/// socket address, or an HTTP/S URL."
    );
    assert_eq!(
        validated("A", "https://a.example?x=1", "", false).unwrap_err(),
        "Socket and HTTP/S server addresses must not contain a query."
    );
    assert_eq!(
        validated("A", "discobox://d1-nope?port=1", "", false).unwrap_err(),
        "Use the server’s peer address, with only optional ?addr=IP:port hints."
    );
    let ok = validated(" Studio ", " https://studio.example ", "https://relay.example", true).unwrap();
    assert_eq!(ok.name, "Studio");
    assert_eq!(ok.endpoint, "https://studio.example");
    // Relays and direct-only are for remote computers only.
    assert_eq!(ok.relay_urls, "");
    assert!(!ok.direct_only);
}

#[test]
fn the_editor_follows_the_address_and_drops_stale_results() {
    let mut e = Editor::new(None);
    assert_eq!(e.kind, Kind::Remote);
    e.address = TextEdit::new("https://studio.example");
    e.tested = Some("Studio".into());
    assert!(e.observe());
    assert_eq!(e.kind, Kind::Http);
    assert_eq!(e.tested, None);
    e.address = TextEdit::new("unix:///tmp/s.sock");
    e.observe();
    assert_eq!(e.kind, Kind::Socket);
    assert!(!e.observe());
}

#[test]
fn connection_test_replies_belong_to_the_editor_and_draft_that_started_them() {
    let mut w = settings();
    w.prefs.saved_connections = ["A", "B"]
        .map(|name| ConnectionProfile {
            name: name.into(),
            endpoint: format!("https://{name}.example"),
            ..ConnectionProfile::default()
        })
        .to_vec();
    w.edit(Some(0));
    let (a, _) = w.begin_connection_test().unwrap();
    w.edit(Some(1));
    let (b, _) = w.begin_connection_test().unwrap();
    w.apply(Msg::Tested { id: a, name: "A".into(), result: Ok(()) });
    assert!(w.editor.as_ref().unwrap().testing());
    assert!(w.editor.as_ref().unwrap().tested.is_none());
    w.apply(Msg::Tested { id: b, name: "B".into(), result: Ok(()) });
    assert_eq!(w.editor.as_ref().unwrap().tested.as_deref(), Some("B"));

    let (retry, _) = w.begin_connection_test().unwrap();
    w.apply(Msg::Tested { id: retry, name: "B".into(), result: Err(("Unavailable".into(), false)) });
    assert!(w.editor.as_ref().unwrap().tested.is_none());
    assert_eq!(w.editor.as_ref().unwrap().error.as_deref(), Some("Unavailable"));

    let (edited, _) = w.begin_connection_test().unwrap();
    w.editor.as_mut().unwrap().address.replace_text("https://other.example");
    w.apply(Msg::Tested { id: edited, name: "B".into(), result: Ok(()) });
    assert!(!w.editor.as_ref().unwrap().testing());
    assert!(w.editor.as_ref().unwrap().tested.is_none());
}

#[test]
fn saving_a_connection_replaces_its_old_address() {
    let mut w = settings();
    w.prefs.saved_connections =
        vec![ConnectionProfile { name: "Lab".into(), endpoint: "https://lab.example".into(), ..Default::default() }];
    w.edit(Some(0));
    let e = w.editor.as_mut().unwrap();
    e.address = TextEdit::new("https://lab2.example");
    w.save_editor();
    assert!(w.editor.is_none());
    assert_eq!(w.prefs.saved_connections.len(), 1);
    assert_eq!(w.prefs.saved_connections[0].endpoint, "https://lab2.example");
    assert_eq!(w.selected, Endpoint::parse("https://lab2.example").ok().map(|endpoint| endpoint.key()));

    // An invalid draft stays open with its error.
    w.edit(None);
    w.editor.as_mut().unwrap().name = TextEdit::new("X");
    w.editor.as_mut().unwrap().address = TextEdit::new("ftp://x");
    w.save_editor();
    assert!(w.editor.as_ref().unwrap().error.is_some());
    assert_eq!(w.prefs.saved_connections.len(), 1);

    w.editor = None;
    w.removing = Some(0);
    w.confirm_remove();
    assert!(w.prefs.saved_connections.is_empty());
}

#[test]
fn the_settings_computer_action_follows_the_row_status() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.jobs.set_inline(true);
    let action = |s: &State| s.settings_snapshot().hosts[0].connection_action();

    s.disconnect("demo");
    assert_eq!(action(&s), (ComputerAction::Connect, true));
    action(&s).0.apply(&mut s, "demo");
    assert_eq!(action(&s), (ComputerAction::Connect, false));
    s.tick(0.0);
    s.tick(0.0);
    assert_eq!(s.prefs.scope.as_deref(), Some("demo"));
    assert!(s.take_settings_boxes_ready());

    assert_eq!(action(&s), (ComputerAction::ShowBoxes, true));
    action(&s).0.apply(&mut s, "demo");
    assert!(s.take_settings_boxes_ready());

    s.set_scope(None);
    *s.hosts[0].connection_mut() = Connection::NeedsAction("Offline".into());
    assert_eq!(action(&s), (ComputerAction::Retry, true));
    action(&s).0.apply(&mut s, "demo");
    s.tick(0.0);
    s.tick(0.0);
    assert!(s.host("demo").unwrap().connection().is_connected());
    assert!(s.prefs.scope.is_none());
    assert!(!s.take_settings_boxes_ready());

    // A Retry picked from a stale menu still cannot become Show Boxes.
    ComputerAction::Retry.apply(&mut s, "demo");
    assert!(s.prefs.scope.is_none());
    assert!(!s.take_settings_boxes_ready());
}

#[test]
fn keybinding_drafts_validate_and_save_only_changes() {
    let mut w = settings();
    assert!(w.keybindings_valid());
    assert!(!w.keybindings_changed());
    w.shortcut_drafts[0].1 = TextEdit::new("shift+q");
    assert!(w.shortcut_errors().contains_key(&AppAction::NewBox));
    assert!(!w.keybindings_valid());
    w.save_keybindings();
    assert_eq!(w.prefs.app_shortcuts, None);

    w.shortcut_drafts[0].1 = TextEdit::new("mod+shift+y");
    assert!(w.keybindings_valid() && w.keybindings_changed());
    w.save_keybindings();
    assert_eq!(w.prefs.shortcuts().0[&AppAction::NewBox], "mod+shift+y");

    w.restore_default_keybindings();
    w.save_keybindings();
    assert_eq!(w.prefs.app_shortcuts, None);
}

#[test]
#[cfg(not(target_os = "macos"))]
fn unsafe_saved_shortcuts_remain_editable_without_disabling_other_customizations() {
    let mut shortcuts = AppShortcuts::default();
    shortcuts.0.insert(AppAction::NewBox, "mod+g".into());
    shortcuts.0.insert(AppAction::Help, "f2".into());
    let mut w = Settings::new(Prefs { app_shortcuts: Some(shortcuts), ..Prefs::default() });
    assert!(w.prefs.shortcuts().chord(AppAction::NewBox).is_none());
    assert_eq!(w.prefs.shortcuts().spec(AppAction::Help), "f2");
    assert!(w.shortcut_errors().contains_key(&AppAction::NewBox));
    assert!(!w.keybindings_changed());

    w.shortcut_drafts[0].1.replace_text("");
    w.save_keybindings();
    assert!(w.keybindings_valid());
    assert!(!w.keybindings_changed());
}

#[test]
fn the_computer_name_saves_as_typed() {
    let mut w = settings();
    w.computer_name = TextEdit::new("  Studio ");
    w.tick();
    assert_eq!(w.prefs.computer_name.as_deref(), Some("Studio"));
    w.computer_name = TextEdit::new("");
    w.tick();
    assert_eq!(w.prefs.computer_name, None);
}

#[test]
fn enrollment_quotes_for_the_shell() {
    assert_eq!(
        enrollment_command("d1-abc", "Bill’s 'Mac'"),
        "discobox admin peer add 'd1-abc' --name 'Bill’s '\\''Mac'\\'''"
    );
}
