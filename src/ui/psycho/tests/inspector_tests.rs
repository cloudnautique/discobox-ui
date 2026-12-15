use super::*;

#[test]
fn the_scripted_inspector_renders_and_dispatches() {
    let s = demo("demo-ui", "services");
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let log: Vec<_> = rt.state.psycho.script.log().into_iter().map(|l| l.message).collect();
    assert!(
        rt.find("reconnect-ports").is_some(),
        "no Services section; {:?}; log: {log:?}",
        rt.state.psycho.script.error()
    );

    // The kit names segments `segment<i>` under the control, so a role query scoped to it finds one.
    rt.click_by_role_in("inspector-section", "radio", "Box");
    rt.frame(0.01);
    assert_eq!(rt.state.prefs.inspector_section, "box");
    rt.frame(0.02);
    assert!(rt.find("inspector-body").is_some(), "Box facts after the switch");

    let (x, y) = rt.find("close-inspector").unwrap();
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.03);
    assert!(!rt.state.prefs.inspector_open);
}

/// `apply` re-checks what the view disables: a script can't reconnect a stopped box's ports or
/// open a port in the demo, whatever its buttons say.
#[test]
fn apply_refuses_what_the_view_disables() {
    let mut s = demo("demo-api", "services");
    let before = s.services.workspace().revision();
    apply(&mut s, Action::ReconnectPorts {}, None);
    apply(&mut s, Action::RefreshServices {}, None);
    assert_eq!(s.services.workspace().revision(), before, "a stopped box's services were touched");
    assert!(!inspector::model(&s, s.selected_box().unwrap().0, s.selected_box().unwrap().1).services.can_open);
}

/// The scheme comes from the forward: an HTTP port opens as `http://`, and a TCP port, the
/// desktop's port and a port the box doesn't report open nothing, whatever the script sends.
#[test]
fn open_port_derives_the_scheme_from_the_forward() {
    assert!(
        inspector::model(
            &lab("demo-ui", "services"),
            &lab("demo-ui", "services").hosts[0],
            lab("demo-ui", "services").selected_box().unwrap().1
        )
        .services
        .can_open
    );
    let opened = press_probe(lab("demo-ui", "services"), r#"{ type: "openPort", port: 5173, udp: false }"#);
    assert_eq!(opened, ["http://127.0.0.1:5173"]);
    for refused in [5432, 6900, 9999] {
        let action = format!("{{ type: \"openPort\", port: {refused}, udp: false }}");
        assert_eq!(press_probe(lab("demo-ui", "services"), &action), Vec::<String>::new(), "port {refused} opened");
    }
    // The demo never opens a port.
    assert!(press_probe(demo("demo-ui", "services"), r#"{ type: "openPort", port: 5173, udp: false }"#).is_empty());
}

/// The TCP port's Open menu, pressed in the scripted inspector, is the Rust popup, and its
/// HTTPS item opens the forward as `https://`.
#[test]
fn the_scripted_tcp_port_menu_opens_the_rust_popup() {
    let mut rt = Runtime::new(lab("demo-ui", "services"), crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let (x, y) = rt.find("port-5432-false/open").expect("the TCP port's Open menu");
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
    let menu = r#"{ type: "portMenu", port: 5432, udp: false }"#;
    assert!(press_probe_runtime(lab("demo-ui", "services"), menu).popup_menu().is_some(), "the probe can open it");
    for refused in [5173, 6900, 9999] {
        let action = format!("{{ type: \"portMenu\", port: {refused}, udp: false }}");
        let rt = press_probe_runtime(lab("demo-ui", "services"), &action);
        assert!(rt.popup_menu().is_none(), "port {refused} opened a menu");
    }
    assert!(press_probe_runtime(demo("demo-ui", "services"), menu).popup_menu().is_none(), "the demo opened a menu");
}

/// Open Desktop needs a desktop forward on the selected box.
#[test]
fn open_desktop_needs_a_desktop_forward() {
    let mut s = demo("demo-ui", "services");
    s.services.workspace_mut().clear_ports_for_test();
    apply(&mut s, Action::OpenDesktop {}, None);
    assert!(!s.desktops.is_opening(), "opened a desktop the box doesn't report");
}

#[test]
fn the_model_follows_the_box() {
    let s = demo("demo-ui", "services");
    let (h, b) = s.selected_box().unwrap();
    let m = inspector::model(&s, h, b);
    assert_eq!(m.section, Section::Services);
    assert_eq!(m.facts.len(), crate::ui::workspace::box_fact_list(b).len());
    assert!(m.services.running && m.services.current);
    assert!(!m.services.can_open, "ports never open in the demo");
    let s = demo("demo-api", "tags");
    let (h, b) = s.selected_box().unwrap();
    let m = inspector::model(&s, h, b);
    assert_eq!(m.section, Section::Tags);
    assert!(!m.services.running);
    assert_eq!(m.tags.len(), 4);
}

#[test]
fn scene_inspector_sections() {
    says(&scene(demo("demo-ui", "services")), &["Services", "Box 5173", "Close inspector"]);
    says(&scene(demo("demo-ui", "box")), &["Details"]);
    says(&scene(demo("demo-ui", "tags")), &["Tags"]);
}

#[test]
fn scene_inspector_stopped_and_failed_boxes() {
    says(&scene(demo("demo-api", "services")), &["Services"]);
    says(&scene(demo("demo-api", "box")), &["Details"]);
    says(&scene(demo("demo-tests", "box")), &["Details"]);
}

#[test]
fn scene_inspector_finding_with_errors() {
    let mut s = demo("demo-ui", "services");
    s.services.workspace_mut().finding_for_test(true);
    s.services
        .workspace_mut()
        .read_error_for_test(Some("Couldn’t read services: unix:///run/discobox/agent-socket-0123 refused".into()));
    says(&scene(s), &["Couldn’t read services: unix:///run/discobox/agent-socket-0123 refused"]);
}

#[test]
fn scene_inspector_open_buttons() {
    let demo_a11y = scene(demo("demo-ui", "services"));
    let lab_a11y = scene(lab("demo-ui", "services"));
    says(&lab_a11y, &["Box 5173"]);
    assert_ne!(demo_a11y, lab_a11y, "Open is enabled only outside the demo");
}

#[test]
fn scene_inspector_desktop_opening() {
    let mut s = demo("demo-ui", "services");
    s.desktops.start_opening_for_test(BoxRef::new("demo", "demo-ui"));
    assert_ne!(scene(s), scene(demo("demo-ui", "services")), "opening shows progress");
}

#[test]
fn scene_inspector_without_ports_or_services() {
    let mut s = demo("demo-ui", "services");
    s.services.workspace_mut().clear_ports_for_test();
    let a11y = scene(s);
    says(&a11y, &["not forwarded"]);
    never_says(&a11y, &["Box 5173"]);
    let mut s = demo("demo-ui", "services");
    s.services.workspace_mut().clear_ports_for_test();
    s.services.workspace_mut().rows_for_test().clear();
    never_says(&scene(s), &["not forwarded", "Box 5173"]);
}

#[test]
fn scene_inspector_service_problem() {
    let mut s = demo("demo-ui", "services");
    let row = s.services.workspace_mut().rows_for_test().first_mut().expect("the demo box has services");
    row.problem = Some("The development server exited with status 1 after 3 restarts.".into());
    says(&scene(s), &["The development server exited with status 1 after 3 restarts."]);
}

#[test]
fn scene_usage_shelf() {
    let expanded = scene(demo("demo-ui", "services"));
    let mut s = demo("demo-ui", "services");
    s.prefs.harness_usage_expanded = false;
    let collapsed = scene(s);
    says(&expanded, &["Harness usage"]);
    says(&collapsed, &["Harness usage"]);
    assert!(expanded.len() > collapsed.len(), "collapsing hides the readings");
}

#[test]
fn scene_usage_shelf_states() {
    let mut s = demo("demo-ui", "services");
    for computer in s.usage.computers_mut().values_mut() {
        computer.reading = true;
        computer.error = Some("The usage records couldn’t be read.".into());
    }
    says(&scene(s), &["Refresh delayed"]);
    let mut s = demo("demo-ui", "services");
    for computer in s.usage.computers_mut().values_mut() {
        computer.snapshot.readings.clear();
    }
    scene(s);
    let mut s = demo("demo-ui", "services");
    s.usage.computers_mut().clear();
    scene(s);
}

#[test]
fn the_scripted_usage_shelf_toggles_and_opens_details() {
    let s = demo("demo-ui", "services");
    assert!(s.prefs.harness_usage_expanded, "the demo starts expanded");
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    assert!(rt.find("usage-resize").is_some(), "no resize handle while expanded");
    let (x, y) = rt.find("toggle-harness-usage").expect("shelf heading");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    assert!(!rt.state.prefs.harness_usage_expanded);
    rt.frame(0.02);
    assert!(rt.find("usage-resize").is_none(), "the handle stays while collapsed");
    let (x, y) = rt.find("usage-details").expect("Details…");
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.03);
    assert!(rt.state.usage.show_details());
}

#[test]
fn the_usage_resize_handle_still_drags() {
    let s = demo("demo-ui", "services");
    let start = s.prefs.harness_usage_shelf_height;
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    let (x, y) = rt.find("usage-resize").expect("resize handle");
    rt.pointer_down(x, y);
    rt.pointer_move(x, y - 40.0);
    rt.pointer_up(x, y - 40.0);
    rt.frame(0.01);
    assert_eq!(rt.state.prefs.harness_usage_shelf_height, (start + 40.0).clamp(120.0, 320.0));
}
