//! The services rail, and *Toggle Inspector* expanding the side panel in its place.

use super::*;
use crate::prefs::InspectorSection;

const WEB: &str = "rail-5173-false~";
const DATABASE: &str = "rail-5432-false~";
const DESKTOP: &str = "rail-6900-false~";
const UDP: &str = "rail-5353-true~";

fn press_port(rt: &mut Runtime<State>, prefix: &str) {
    let key = key_starting(rt, prefix).expect("the port");
    press(rt, &key);
}

fn udp_port() -> serde_json::Value {
    serde_json::json!({"port": 5353, "protocol": "udp"})
}

fn has(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements().iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

#[test]
fn scene_services_rail() {
    let a11y = scene(open_box("demo-ui"));
    says(
        &a11y,
        &["Open inspector", "Open Desktop", "local port 5173, task port 5173", "local port 5432, task port 5432"],
    );
    // A worker's page keeps it too, as it keeps the panel; a manager has the pane instead.
    says(&scene(open_box("demo-worker-triage")), &["Open inspector"]);
    never_says(&scene(open_box("demo-manager")), &["Open inspector"]);
    // Nothing to forward: a stopped box, and Home.
    never_says(&scene(open_box("demo-api")), &["Open inspector"]);
    never_says(&scene(home_ready()), &["Open inspector"]);
}

#[test]
fn the_rail_stands_in_for_a_collapsed_side_panel_only() {
    let mut rt = runtime(open_box("demo-ui"));
    rt.frame(0.1);
    let work = rect_of(&rt, "panel-work")[2];
    assert_eq!(rect_of(&rt, "services-rail")[2], crate::ui::psycho::rail::WIDTH);
    press(&mut rt, "rail-expand");
    assert!(rt.state.prefs.panel_docked);
    assert!(has(&rt, "panel-docked") && !has(&rt, "services-rail"), "the side panel took its place");
    press(&mut rt, "panel-tuck");
    assert!(has(&rt, "services-rail") && !has(&rt, "panel-docked"), "collapsed, the rail is back");
    // Floating, the panel is over the terminal and the rail stays beside it.
    press(&mut rt, "pill-ports");
    assert!(has(&rt, "panel-floating") && has(&rt, "services-rail"));
    rt.state.tuck_panel();
    rt.state.toggle_focus_mode();
    rt.frame(1.0);
    assert!(!has(&rt, "services-rail"), "focus mode leaves the terminal alone");
    rt.state.toggle_focus_mode();
    rt.state.prefs.inspector_compact_rail = false;
    rt.frame(1.1);
    assert!(!has(&rt, "services-rail"), "Hide completely");
    assert!(rect_of(&rt, "panel-work")[2] > work, "and the terminal has its width");
}

/// The terminal isn't resized when the ports arrive: the rail is there from the first frame, and
/// never shows another box's ports, spinner or error.
#[test]
fn the_rail_keeps_its_width_before_the_ports_are_read_and_shows_nothing_of_another_box() {
    let mut s = open_box("demo-ui");
    s.services.workspace_mut().finding_for_test(true);
    s.services.workspace_mut().forward_error_for_test(Some("refused".into()));
    {
        let (h, b) = s.selected_box().unwrap();
        let m = crate::ui::psycho::rail::model(&s, h, b);
        assert!(m.finding && m.error.is_some() && !m.ports.is_empty(), "shown for the task they are of");
    }
    s.select(BoxRef::new("demo", "demo-worker-triage"));
    let (h, b) = s.selected_box().unwrap();
    assert!(!s.services.workspace().is_for(h.id(), &b.id), "its services aren't read yet");
    let m = crate::ui::psycho::rail::model(&s, h, b);
    assert!(m.ports.is_empty() && !m.finding && m.error.is_none(), "nothing of the task left");
    assert!(s.services_rail_showing());
}

#[test]
fn toggle_inspector_expands_at_the_last_section_and_collapses() {
    let mut s = open_box("demo-ui");
    s.toggle_inspector();
    assert!(s.prefs.panel_docked && s.panel_showing());
    assert_eq!(s.shell.panel().tab(), PanelTab::Services, "Services until another was shown");
    s.open_panel(PanelTab::Details);
    assert_eq!(s.prefs.inspector_section, InspectorSection::Box);
    // The Overview is the panel's, not the inspector's: it isn't remembered.
    s.open_panel(PanelTab::Overview);
    s.toggle_inspector();
    assert!(!s.prefs.panel_docked && !s.panel_showing(), "collapsed, not floating");
    s.toggle_inspector();
    assert_eq!(s.shell.panel().tab(), PanelTab::Details);
    // A floating panel becomes the column.
    s.dock_panel(false);
    assert!(s.shell.panel().open());
    s.toggle_inspector();
    assert!(s.prefs.panel_docked && !s.shell.panel().open());
    // With no box open there is nothing to inspect.
    let mut s = home_ready();
    s.toggle_inspector();
    assert!(!s.prefs.panel_docked);
}

#[test]
fn toggle_inspector_does_nothing_on_the_onboarding_agents_step() {
    let mut s = on_step_two();
    assert!(s.selection.selected().is_some());
    s.toggle_inspector();
    assert!(!s.prefs.panel_docked);
    s.prefs.panel_docked = true;
    s.toggle_inspector();
    assert!(s.prefs.panel_docked, "nor undock it");
}

#[test]
fn a_web_port_opens_in_the_browser_and_a_tcp_port_asks_how() {
    let mut rt = runtime(lab("demo-ui"));
    press_port(&mut rt, WEB);
    assert_eq!(rt.take_url_requests(), ["http://127.0.0.1:5173"]);
    press_port(&mut rt, DATABASE);
    let menu = rt.popup_menu().expect("the port menu");
    for id in ["http", "https", "copy"] {
        assert!(menu.find(id).is_some_and(|item| item.is_enabled()), "{id} missing or disabled");
    }
    rt.resolve_popup(Some("https")).unwrap();
    rt.frame(1.0);
    assert_eq!(rt.take_url_requests(), ["https://127.0.0.1:5432"]);
}

#[test]
fn a_secondary_press_on_a_port_opens_its_menu() {
    let mut rt = runtime(lab("demo-ui"));
    rt.frame(0.1);
    let (x, y) = find_port(&rt, WEB, "").expect("the web port");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.2);
    assert!(rt.popup_menu().expect("the port menu").find("copy").is_some());
}

#[test]
fn the_demo_opens_no_port() {
    let mut rt = runtime(open_box("demo-ui"));
    press_port(&mut rt, WEB);
    assert!(rt.take_url_requests().is_empty());
    press_port(&mut rt, DATABASE);
    let menu = rt.popup_menu().expect("the port menu");
    assert!(!menu.find("http").unwrap().is_enabled() && menu.find("copy").unwrap().is_enabled());
}

/// A port the box no longer reports opens, copies and asks nothing, where the same press on a port
/// it has does (so the probe would show it).
#[test]
fn a_port_that_is_gone_does_nothing() {
    let probe = |port: u16, udp: bool| {
        let mut s = lab("demo-ui");
        s.services.workspace_mut().forward_for_test(udp_port());
        press_probe_view(
            s,
            "servicesRail",
            &format!("{{ type: \"rail\", action: {{ op: \"port\", port: {port}, udp: {udp} }} }}"),
        )
    };
    assert_eq!(probe(5173, false).take_url_requests(), ["http://127.0.0.1:5173"]);
    assert!(probe(5432, false).popup_menu().is_some());
    assert!(probe(5353, true).take_copy_request().is_some());
    for (port, udp) in [(9999, false), (9999, true), (5353, false), (5173, true)] {
        let mut rt = probe(port, udp);
        assert!(rt.take_url_requests().is_empty(), "{port} opened");
        assert!(rt.popup_menu().is_none(), "{port} opened a menu");
        assert!(rt.take_copy_request().is_none(), "{port} was copied");
        assert!(!rt.state.desktops.is_opening(), "{port} opened the desktop");
    }
}

#[test]
fn the_desktop_port_opens_the_desktop() {
    let mut rt = runtime(lab("demo-ui"));
    press_port(&mut rt, DESKTOP);
    assert!(rt.state.desktops.is_opening());
    assert!(rt.take_url_requests().is_empty(), "in the app, not the browser");
}

/// The app's viewer takes a desktop over HTTP only; one over HTTPS opens in the browser, from the
/// rail and from the Services list.
#[test]
fn an_https_desktop_port_opens_in_the_browser() {
    for (docked, prefix, part) in [(false, DESKTOP, ""), (true, "port-6900-false~", "/open")] {
        let mut s = lab("demo-ui");
        s.services.workspace_mut().forward_for_test(serde_json::json!({
            "port": 6900, "protocol": "https", "serviceId": "ai.discobox.desktop",
        }));
        s.prefs.panel_docked = docked;
        s.shell.set_panel_tab(PanelTab::Services);
        let mut rt = runtime(s);
        let (x, y) = find_port(&rt, prefix, part).expect("the desktop port");
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0);
        assert_eq!(rt.take_url_requests(), ["https://127.0.0.1:6900"], "{prefix}");
        assert!(!rt.state.desktops.is_opening());
    }
}

#[test]
fn a_udp_port_copies_its_address_and_its_menu_only_copies() {
    let mut s = lab("demo-ui");
    s.services.workspace_mut().forward_for_test(udp_port());
    let mut rt = runtime(s);
    press_port(&mut rt, UDP);
    assert_eq!(rt.take_copy_request().as_deref(), Some("127.0.0.1:5353"));
    assert!(rt.take_url_requests().is_empty() && rt.popup_menu().is_none());
    let (x, y) = find_port(&rt, UDP, "").expect("the UDP port");
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(1.0);
    let menu = rt.popup_menu().expect("the port menu");
    assert!(menu.find("http").is_none() && menu.find("https").is_none(), "UDP has no scheme to open");
    assert!(menu.find("copy").is_some_and(|item| item.is_enabled()));
    rt.resolve_popup(Some("copy")).unwrap();
    rt.frame(1.1);
    assert_eq!(rt.take_copy_request().as_deref(), Some("127.0.0.1:5353"));
}

#[test]
fn desktop_comes_first_and_the_rail_says_what_failed() {
    let s = open_box("demo-ui");
    let (h, b) = s.selected_box().unwrap();
    let m = crate::ui::psycho::rail::model(&s, h, b);
    assert!(m.ports[0].desktop && m.ports[1..].iter().all(|p| !p.desktop));
    assert_eq!(m.ports[0].port, 6900);
    let web: Vec<_> = m.ports[1..].iter().map(|p| (p.port, p.web)).collect();
    assert_eq!(web, [(5173, true), (5432, false)], "a plain TCP port isn't a web port");
    let mut s = open_box("demo-ui");
    s.services.workspace_mut().finding_for_test(true);
    s.services.workspace_mut().forward_error_for_test(Some("Couldn’t forward ports: refused".into()));
    let mut rt = runtime(s);
    rt.frame(0.1);
    says(&rt.a11y_json(), &["Finding ports…", "Couldn’t forward ports: refused"]);
    press(&mut rt, "rail-error");
    assert_eq!(rt.state.shell.panel().tab(), PanelTab::Services);
}

/// Files go side by side from 1100 points of content, which the rail takes its width from.
#[test]
fn the_files_split_counts_the_rails_width() {
    let side_by_side = |rail: bool, content: f32| {
        let mut s = open_box("demo-ui");
        s.prefs.sidebar_visible = false;
        s.prefs.inspector_compact_rail = rail;
        s.toggle_files();
        let mut rt = Runtime::new(s, crate::ui::view, (content, 860.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        rt.find("files-split-h").is_some()
    };
    assert!(side_by_side(false, 1100.0));
    assert!(!side_by_side(true, 1100.0) && !side_by_side(true, 1152.0), "the rail leaves less than 1100");
    assert!(side_by_side(true, 1153.0));
}

#[test]
fn the_terminal_is_the_same_node_with_and_without_the_rail() {
    let with = terminal_path(&scene(open_box("demo-ui")));
    let mut s = open_box("demo-ui");
    s.prefs.inspector_compact_rail = false;
    assert_eq!(with, terminal_path(&scene(s)));
}
