//! The panel's Services section dispatches to `inspector::apply`. Every arm fails closed: it
//! compares the request with the current state, whatever the script's buttons say.

use super::*;
use crate::ui::psycho::inspector;

/// A running box on a client that says it isn't the demo (so Open is enabled), with the panel at
/// Services.
fn lab_services(id: &str) -> State {
    let mut s = lab(id);
    s.open_panel(PanelTab::Services);
    for _ in 0..2 {
        s.tick(0.0);
    }
    s
}

/// The scheme comes from the forward: an HTTP port opens as `http://`, and a TCP port, the
/// desktop's port and a port the box doesn't report open nothing, whatever the script sends.
#[test]
fn open_port_derives_the_scheme_from_the_forward() {
    let s = lab_services("demo-ui");
    let (h, b) = s.selected_box().unwrap();
    assert!(inspector::model(&s, h, b).services.can_open);
    let opened = press_probe(
        lab_services("demo-ui"),
        r#"{ type: "services", action: { op: "openPort", port: 5173, udp: false } }"#,
    );
    assert_eq!(opened, ["http://127.0.0.1:5173"]);
    for refused in [5432, 6900, 9999] {
        let action = format!("{{ type: \"services\", action: {{ op: \"openPort\", port: {refused}, udp: false }} }}");
        assert_eq!(press_probe(lab_services("demo-ui"), &action), Vec::<String>::new(), "port {refused} opened");
    }
    // The demo never opens a port.
    let mut demo = demo("demo-ui");
    demo.open_panel(PanelTab::Services);
    assert!(
        press_probe(demo, r#"{ type: "services", action: { op: "openPort", port: 5173, udp: false } }"#).is_empty()
    );
}

/// The TCP port's Open menu, pressed in the panel, is the Rust popup, and its HTTPS item opens
/// the forward as `https://`.
#[test]
fn the_tcp_port_menu_opens_the_rust_popup() {
    let mut rt = runtime(lab_services("demo-ui"));
    rt.frame(0.0);
    let (x, y) = find_port(&rt, "port-5432-false~", "/open").expect("the TCP port's Open menu");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    let menu = rt.popup_menu().expect("the port menu opened");
    for id in ["http", "https", "copy"] {
        assert!(menu.find(id).is_some_and(|item| item.is_enabled()), "{id} missing or disabled");
    }
    rt.resolve_popup(Some("https")).unwrap();
    rt.frame(0.02);
    assert_eq!(rt.take_url_requests(), ["https://127.0.0.1:5432"]);
}

/// `portMenu` is refused for anything but a TCP port the box reports, and in the demo.
#[test]
fn port_menu_is_refused_for_other_ports() {
    let menu = r#"{ type: "services", action: { op: "portMenu", port: 5432, udp: false } }"#;
    assert!(press_probe_runtime(lab_services("demo-ui"), menu).popup_menu().is_some(), "the probe can open it");
    for refused in [5173, 6900, 9999] {
        let action = format!("{{ type: \"services\", action: {{ op: \"portMenu\", port: {refused}, udp: false }} }}");
        let rt = press_probe_runtime(lab_services("demo-ui"), &action);
        assert!(rt.popup_menu().is_none(), "port {refused} opened a menu");
    }
    let mut d = demo("demo-ui");
    d.open_panel(PanelTab::Services);
    assert!(press_probe_runtime(d, menu).popup_menu().is_none(), "the demo opened a menu");
}

/// Open Desktop needs a desktop forward on the selected box.
#[test]
fn open_desktop_needs_a_desktop_forward() {
    let mut s = demo("demo-ui");
    s.open_panel(PanelTab::Services);
    s.services.workspace_mut().clear_ports_for_test();
    inspector::apply(&mut s, ServicesAction::OpenDesktop {}, None);
    assert!(!s.desktops.is_opening(), "opened a desktop the task doesn't report");
}

/// `apply` re-checks what the view disables: a script can't reconnect a stopped box's ports or
/// open a port in the demo, whatever its buttons say.
#[test]
fn apply_refuses_what_the_view_disables() {
    let mut s = demo("demo-api");
    s.open_panel(PanelTab::Services);
    let before = s.services.workspace().revision();
    inspector::apply(&mut s, ServicesAction::ReconnectPorts {}, None);
    inspector::apply(&mut s, ServicesAction::Refresh {}, None);
    assert_eq!(s.services.workspace().revision(), before, "a stopped task's services were touched");
    let (h, b) = s.selected_box().unwrap();
    assert!(!inspector::model(&s, h, b).services.can_open);
}

/// P3: a press held on a port while another box opens doesn't act on that box's port of the same
/// number, in the rail or in the Services list. Each box has the one UDP port, and the press is
/// released on the port that shows by then.
#[test]
fn a_held_press_does_not_land_on_another_boxs_port() {
    let only_udp = |s: &mut State| {
        let session = s.services.workspace_mut();
        session.clear_ports_for_test();
        session.rows_for_test().clear();
        session.forward_for_test(serde_json::json!({"port": 5353, "protocol": "udp"}));
    };
    for (docked, prefix, part) in [(false, "rail-5353-true~", ""), (true, "port-5353-true~", "/copy")] {
        for switch in [false, true] {
            let mut s = open_box("demo-ui");
            s.prefs.panel_docked = docked;
            s.shell.set_panel_tab(PanelTab::Services);
            only_udp(&mut s);
            let mut rt = runtime(s);
            let (x, y) = find_port(&rt, prefix, part).expect("the first task's port");
            rt.pointer_down(x, y);
            if switch {
                rt.state.select(BoxRef::new("demo", "demo-worker-triage"));
                for _ in 0..4 {
                    rt.state.tick(0.0);
                }
                only_udp(&mut rt.state);
            }
            rt.frame(0.1);
            let (x, y) = find_port(&rt, prefix, part).expect("a port to release on");
            rt.pointer_move(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.2);
            assert_eq!(rt.take_copy_request().is_some(), !switch, "{prefix}: switched {switch}");
        }
    }
}
