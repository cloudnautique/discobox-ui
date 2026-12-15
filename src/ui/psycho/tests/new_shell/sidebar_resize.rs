//! The new shell's sidebar is resized by dragging its right edge.

use super::*;
use crate::features::sidebar::resize::{self as shell_sidebar, MIN, WIDTH};
use rune::{Env, Key, KeyEvent, Mods, Runtime};

fn runtime(s: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(s, crate::ui::view, size, Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

#[test]
fn the_width_is_the_choice_within_what_the_window_allows() {
    assert_eq!(shell_sidebar::width(None, 1320.0), WIDTH);
    assert_eq!(shell_sidebar::width(Some(300.0), 1320.0), 300.0);
    assert_eq!(shell_sidebar::width(Some(50.0), 1320.0), MIN, "never narrower than the rows can read");
    // 45% of 1320 is 594: wider is cut to it.
    assert_eq!(shell_sidebar::width(Some(900.0), 1320.0), 594.0);
    // A window with room keeps the main area at least 480; a tiny one keeps the default sidebar
    // it always had, and no wider.
    assert!(1000.0 - shell_sidebar::max_width(1000.0) - shell_sidebar::HANDLE >= 480.0);
    assert_eq!(shell_sidebar::width(Some(900.0), 300.0), WIDTH);
    assert_eq!(shell_sidebar::width(None, 700.0), WIDTH, "the default is never squeezed");
}

#[test]
fn a_window_made_smaller_squeezes_the_width_and_made_larger_gives_it_back() {
    let chosen = Some(560.0);
    let wide = shell_sidebar::width(chosen, 1400.0);
    let narrow = shell_sidebar::width(chosen, 900.0);
    assert_eq!(wide, 560.0);
    assert_eq!(narrow, 405.0, "45% of 900");
    assert_eq!(shell_sidebar::width(chosen, 1400.0), 560.0, "the choice itself was never lost");
}

#[test]
fn dragging_the_handle_sets_the_width_and_saves_it() {
    let mut s = shell();
    s.prefs_path = None;
    let mut rt = runtime(s, (1320.0, 850.0));
    let (x, y) = rt.find("sidebar-resize").expect("the handle");
    rt.pointer_down(x, y);
    rt.pointer_move(x + 60.0, y);
    rt.pointer_up(x + 60.0, y);
    rt.frame(0.01);
    assert_eq!(rt.state.prefs.shell_sidebar_width, Some(f64::from(WIDTH) + 60.0));
    assert!(rt.state.save_at.is_some(), "the new width is queued for the preferences");
    // The sidebar is drawn that wide, and the handle moved with it.
    let (nx, _) = rt.find("sidebar-resize").unwrap();
    assert!((nx - (x + 60.0)).abs() < 1.5, "{nx} vs {}", x + 60.0);
    // Dragged far past the edge it stops at the bound; far back, at the minimum.
    rt.pointer_down(nx, y);
    rt.pointer_move(nx + 2000.0, y);
    rt.pointer_up(nx + 2000.0, y);
    rt.frame(0.01);
    assert_eq!(rt.state.prefs.shell_sidebar_width, Some(594.0));
    let (wx, _) = rt.find("sidebar-resize").unwrap();
    rt.pointer_down(wx, y);
    rt.pointer_move(wx - 2000.0, y);
    rt.pointer_up(wx - 2000.0, y);
    rt.frame(0.01);
    assert_eq!(rt.state.prefs.shell_sidebar_width, Some(f64::from(MIN)));
}

#[test]
fn arrow_keys_nudge_by_eight_and_double_press_resets() {
    let mut rt = runtime(shell(), (1320.0, 850.0));
    let (x, y) = rt.find("sidebar-resize").expect("the handle");
    // Focus it with the pointer, then press the keys.
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
    rt.frame(0.02);
    rt.key(KeyEvent { key: Key::Right, mods: Mods::default() });
    rt.frame(0.03);
    assert_eq!(rt.state.prefs.shell_sidebar_width, Some(f64::from(WIDTH) + 16.0));
    rt.key(KeyEvent { key: Key::Left, mods: Mods::default() });
    rt.frame(0.04);
    assert_eq!(rt.state.prefs.shell_sidebar_width, Some(f64::from(WIDTH) + 8.0));
    // A double press on the handle.
    let (hx, hy) = rt.find("sidebar-resize").unwrap();
    for _ in 0..2 {
        rt.pointer_down(hx, hy);
        rt.pointer_up(hx, hy);
    }
    rt.frame(0.05);
    assert_eq!(rt.state.prefs.shell_sidebar_width, None, "back to the default");
    assert_eq!(shell_sidebar::width(rt.state.prefs.shell_sidebar_width, 1320.0), WIDTH);
}

#[test]
fn a_collapsed_sidebar_has_no_handle_and_the_width_survives_a_round_trip() {
    let mut s = shell();
    s.prefs.sidebar_visible = false;
    let rt = runtime(s, (1320.0, 850.0));
    assert!(rt.find("sidebar-resize").is_none());
    // The preference is saved under its own key and read back; nonsense is the default.
    let p = crate::prefs::Prefs { shell_sidebar_width: Some(321.0), ..Default::default() };
    let json = serde_json::to_string(&p).unwrap();
    assert!(json.contains("\"shellSidebarWidth\":321.0"), "{json}");
    let back: crate::prefs::Prefs = serde_json::from_str(&json).unwrap();
    assert_eq!(back.shell_sidebar_width, Some(321.0));
    let junk: crate::prefs::Prefs = serde_json::from_str(r#"{"shellSidebarWidth":"wide"}"#).unwrap();
    assert_eq!(junk.shell_sidebar_width, None);
}
