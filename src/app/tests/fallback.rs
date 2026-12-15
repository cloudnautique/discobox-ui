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
