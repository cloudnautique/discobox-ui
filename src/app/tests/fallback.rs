//! The first-run fallback demo (cc2:H1): a computer added in it is kept, and its own selection
//! and layout are not.

use super::*;
use crate::prefs::ConnectionProfile;

fn fallback(path: &std::path::Path) -> State {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.fallback_prefs = Some(path.to_path_buf());
    s
}

fn profile() -> ConnectionProfile {
    ConnectionProfile { name: "Lab".into(), endpoint: "http://127.0.0.1:1".into(), ..Default::default() }
}

#[test]
fn a_computer_added_in_the_fallback_demo_is_on_disk_and_ends_the_demo() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    crate::hosts::inject_no_servers_for_test();
    let mut s = fallback(&path);
    s.prefs.scope = Some("demo".into());
    s.prefs.inspector_open = !Prefs::default().inspector_open;

    s.prefs.saved_connections.push(profile());
    crate::hosts::sync(&mut s, None);

    let saved = Prefs::load_from(&path).unwrap();
    assert_eq!(saved.saved_connections, vec![profile()]);
    assert_eq!(saved.scope, None, "the demo's scope is not saved");
    assert_eq!(saved.inspector_open, Prefs::default().inspector_open, "nor its layout");
    assert!(!s.is_demo(), "the demo computer goes once a real one is added");
    assert!(s.hosts.iter().any(|h| h.name() == "Lab"));
    assert_eq!(s.prefs_path.as_deref(), Some(path.as_path()));
    assert!(s.fallback_prefs.is_none());
    assert_eq!(s.prefs.scope, None);
}

/// sec3:t6, cc3 L-a. Classic View chosen in the fallback demo is still chosen after a computer is
/// added, and saved with it.
#[test]
fn classic_view_picked_in_the_fallback_demo_survives_adding_a_computer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    crate::hosts::inject_no_servers_for_test();
    let mut s = fallback(&path);
    s.set_shell_layout(crate::prefs::ShellLayout::Classic);
    assert!(s.prefs.shell_layout_chosen);
    s.prefs.saved_connections.push(profile());
    crate::hosts::sync(&mut s, None);
    assert!(!s.is_demo());
    assert_eq!(s.prefs.shell_layout, crate::prefs::ShellLayout::Classic);
    let saved = Prefs::load_from(&path).unwrap();
    assert_eq!(saved.shell_layout, crate::prefs::ShellLayout::Classic, "and on disk");
    assert!(saved.shell_layout_chosen);
}

#[test]
fn an_unreadable_real_prefs_file_is_never_overwritten_by_the_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("desktop.json");
    std::fs::write(&path, b"{").unwrap();
    let mut s = fallback(&path);
    s.prefs.saved_connections.push(profile());
    crate::hosts::sync(&mut s, None);
    assert_eq!(std::fs::read(&path).unwrap(), b"{");
    assert!(s.is_demo());
    assert!(s.notice.is_some());
}

#[test]
fn demo_proper_has_nowhere_to_save_connections() {
    let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
    s.prefs.saved_connections.push(profile());
    crate::hosts::sync(&mut s, None);
    assert!(s.is_demo());
    assert!(s.prefs_path.is_none() && s.fallback_prefs.is_none());
}

/// sec3:t5. A test can't reach the real server: not through `$DISCOBOX_SERVER` (set in every
/// box), not through `servers.json`, not through the person's ledger or preferences. Each is an
/// assertion under test, and `hosts::configured` takes only what a test injects.
mod no_real_server {
    use super::*;

    #[test]
    #[should_panic(expected = "inject")]
    fn configured_without_an_injection_refuses_to_read_the_real_configuration() {
        let _ = crate::hosts::configured(&Prefs::default());
    }

    #[test]
    #[should_panic(expected = "real server choice")]
    fn the_server_choice_is_never_made_from_the_environment_under_test() {
        let _ = crate::net::config::choose_server(None);
    }

    #[test]
    #[should_panic(expected = "real servers.json")]
    fn servers_json_is_never_read_under_test() {
        let _ = crate::net::config::Servers::load();
    }

    #[test]
    #[should_panic(expected = "real preferences")]
    fn the_real_preferences_are_never_read_under_test() {
        let _ = Prefs::load();
    }

    /// sec4:N5. Under test the preferences path is never answered, from the environment or
    /// otherwise: a variable that happened to be set could name the person's own file.
    #[test]
    #[should_panic(expected = "real preferences path")]
    fn the_preferences_path_is_never_answered_under_test() {
        let _ = crate::prefs::path();
    }

    #[test]
    fn the_real_ledger_is_never_opened_under_test() {
        let mut ledger = crate::ledger::Ledger::open();
        ledger.record("server", "box", crate::ledger::Purpose::Manager);
        assert!(!ledger.persists(), "a test's ledger is in memory");
    }

    #[test]
    fn an_injected_configuration_is_all_configured_sees() {
        crate::hosts::inject_no_servers_for_test();
        let (hosts, problems) = crate::hosts::configured(&Prefs::default());
        assert!(hosts.is_empty());
        assert!(problems.iter().any(|p| p.contains("no server in tests")), "{problems:?}");
    }
}
