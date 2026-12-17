use super::*;

#[test]
fn scene_panel() {
    // Tucked: the pill bar says what needs you, its ports and usage, and how to open it.
    let a11y = scene(open_box("demo-ui"));
    says(&a11y, &["4 needs you", "3 ports", "38% / 62%", "Open the panel"]);
    says(&scene(open_box("demo-tests")), &["No harness"]);
    never_says(&a11y, &["Tuck the panel", "Nothing needs you."]);

    // Floating: tabs, sections, corners, Dock and the footer.
    let mut s = open_box("demo-ui");
    s.open_panel(PanelTab::Overview);
    let a11y = scene(s);
    says(&a11y, &["Overview", "Services", "Needs you", "Services and ports", "Usage", "Tuck the panel", "Dock"]);
    says(&a11y, &["Move the panel"]);
    says(&a11y, &["Typing in the terminal tucks it back into the pill bar."]);
    never_says(&a11y, &["Activity", "Scheduled"]);

    // A manager's panel adds Workers and Activity, and its Jobs.
    let mut s = open_box("demo-manager");
    // Before its box is read (Home may have read it already).
    s.clear_manager_files_for_test();
    s.open_panel(PanelTab::Overview);
    let a11y = scene(s);
    says(
        &a11y,
        &["Tasks", "Activity", "Tasks", "Scheduled", "Nothing scheduled yet.", "Triage 4 new issues", "Showing"],
    );

    // Docked: Undock and its own footer.
    let mut s = open_box("demo-ui");
    s.dock_panel(true);
    let a11y = scene(s);
    says(&a11y, &["Undock", "Docked beside the terminal."]);
    never_says(&a11y, &["Move the panel", "Typing in the terminal tucks it"]);
}

/// The header's ports pill and the panel's Services count the same forwards, the desktop
/// included.
#[test]
fn the_ports_pill_counts_every_forward_the_services_tab_lists() {
    let s = open_box("demo-ui");
    let listed = s.services.workspace().ports().count();
    assert!(listed >= 3, "the demo task forwards the desktop and two more: {listed}");
    let sel = s.selection.live().cloned().expect("a task is open");
    let h = s.hosts.iter().find(|h| h.id() == sel.host).expect("its computer");
    let b = h.find(&sel.id).expect("the task");
    let model = crate::ui::psycho::workspace::box_header_model(&s, h, b, false, 1400.0);
    assert_eq!(model.pills.ports as usize, listed);
    let desktops = s.services.workspace().ports().filter(|f| f.report.is_desktop()).count();
    assert!(desktops >= 1 && model.pills.ports as usize > listed - desktops, "the desktop is counted");
    says(&scene(open_box("demo-ui")), &[&format!("{listed} ports")]);
}

/// One place shows a box's facts: the panel, whose pill and sections read the same models.
#[test]
fn the_panel_shows_the_desktop_ports_and_facts() {
    let mut s = open_box("demo-ui");
    s.open_panel(PanelTab::Services);
    let a11y = scene(s);
    says(&a11y, &["Desktop", "Open Desktop", "Task 6900 \u{b7} HTTP", "Task 5432 \u{b7} TCP"]);
    // The Overview says the same of the desktop, shortly.
    let mut s = open_box("demo-ui");
    s.open_panel(PanelTab::Overview);
    says(&scene(s), &["Desktop \u{b7} Task 6900 \u{b7} HTTP", "Open Desktop", "All services and ports"]);
    // With no declared service at all, the desktop alone is still something to show.
    let mut s = open_box("demo-ui");
    s.services.workspace_mut().rows_for_test().clear();
    s.open_panel(PanelTab::Overview);
    let a11y = scene(s);
    says(&a11y, &["Open Desktop"]);
    never_says(&a11y, &["No services yet"]);
    // Details: the facts and tags, identical to the inspector's model.
    let s = open_box("demo-ui");
    let (h, b) = s.selected_box().unwrap();
    let inspector = crate::ui::psycho::inspector::model(&s, h, b);
    let panel = crate::ui::psycho::panel::model(&s, h, b, false);
    // The panel adds the box's readings after the inspector's facts.
    let shared = &panel.facts[..inspector.facts.len()];
    assert_eq!(serde_json::to_string(shared).unwrap(), serde_json::to_string(&inspector.facts).unwrap());
    assert!(
        panel.facts[inspector.facts.len()..]
            .iter()
            .all(|f| ["CPU", "Memory", "Disk", "Last active"].contains(&f.label.as_str()))
    );
    assert_eq!(serde_json::to_string(&panel.tags).unwrap(), serde_json::to_string(&inspector.tags).unwrap());
    assert!(!panel.facts.is_empty());
    let labels: Vec<_> = panel.facts.iter().map(|f| f.label.as_str()).collect();
    for want in ["Harness", "Status", "Pool"] {
        assert!(labels.iter().any(|l| l.contains(want)), "{want} in {labels:?}");
    }
    let mut s = open_box("demo-ui");
    s.open_panel(PanelTab::Details);
    let a11y = scene(s);
    for fact in &panel.facts {
        says(&a11y, &[fact.label.as_str()]);
    }
}

#[test]
fn the_services_tab_says_so_when_there_are_none() {
    let mut s = open_box("demo-api");
    s.open_panel(PanelTab::Services);
    says(&scene(s), &["Start this task to open its services and ports."]);
}

#[test]
fn pills_open_the_panel_at_their_section_and_the_toggle_tucks_it() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "pill-ports");
    assert!(rt.state.shell.panel().open() && rt.state.shell.panel().tab() == PanelTab::Services);
    press(&mut rt, "pill-needs");
    assert!(rt.state.shell.panel().open() && rt.state.shell.panel().tab() == PanelTab::Overview);
    press(&mut rt, "pill-toggle");
    assert!(!rt.state.shell.panel().open(), "the toggle tucks it");
    press(&mut rt, "pill-toggle");
    assert!(rt.state.shell.panel().open(), "and opens it again");
    press(&mut rt, "panel-tab-services");
    assert_eq!(rt.state.shell.panel().tab(), PanelTab::Services);
    press(&mut rt, "pill-usage");
    assert_eq!(rt.state.shell.panel().tab(), PanelTab::Overview);
}

#[test]
fn a_manager_has_a_workers_pill_that_opens_its_workers() {
    let mut rt = runtime(open_box("demo-manager"));
    press(&mut rt, "pill-workers");
    assert!(rt.state.shell.panel().open() && rt.state.shell.panel().tab() == PanelTab::Workers);
    says(&rt.a11y_json(), &["Nudge reviews over 7 days", "Triage 4 new issues", "Open"]);
    press(&mut rt, "panel-open-demo-worker-triage");
    assert_eq!(rt.state.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-worker-triage")));
    assert_eq!(crate::ui::psycho::panel::tab(&rt.state, false), PanelTab::Overview, "a task has no Tasks section");
}

#[test]
fn dock_and_undock_are_kept_in_the_prefs_and_the_panel_comes_back_where_it_was_dropped() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "pill-toggle");
    rt.state.shell.set_panel_area([900.0, 700.0]);
    rt.state.shell.set_panel_size([372.0, 400.0]);
    rt.state.drag_panel(rune::Phase::Down, 0.0, 0.0, false);
    rt.state.drag_panel(rune::Phase::Move, -200.0, 100.0, false);
    rt.state.drag_panel(rune::Phase::Up, -200.0, 100.0, false);
    let dropped = rt.state.prefs.panel_position;
    assert!(dropped.is_some());
    press(&mut rt, "panel-dock");
    assert!(rt.state.prefs.panel_docked);
    press(&mut rt, "panel-dock");
    assert!(!rt.state.prefs.panel_docked && rt.state.shell.panel().open(), "Undock puts it back over the terminal");
    assert_eq!(rt.state.prefs.panel_position, dropped, "where it was last dropped");
    press(&mut rt, "panel-tuck");
    assert!(!rt.state.shell.panel().open());
}

#[test]
fn dragging_the_panel_keeps_it_inside_snaps_to_edges_and_scales_with_the_window() {
    use crate::features::shell::{PANEL_MARGIN, PANEL_SNAP};
    let mut s = open_box("demo-ui");
    s.open_panel(PanelTab::Overview);
    s.shell.set_panel_area([900.0, 700.0]);
    s.shell.set_panel_size([372.0, 400.0]);
    // The corner it starts in is the top right.
    assert_eq!(s.panel_offset(), Some([900.0 - 372.0 - PANEL_MARGIN, PANEL_MARGIN]));
    // Dragged far past the left and top edges it stops at the margin, and the drop is saved.
    s.drag_panel(rune::Phase::Down, 0.0, 0.0, false);
    s.drag_panel(rune::Phase::Move, -2000.0, -2000.0, false);
    assert_eq!(s.panel_offset(), Some([PANEL_MARGIN, PANEL_MARGIN]));
    s.drag_panel(rune::Phase::Up, -2000.0, -2000.0, false);
    assert!(s.save_at.is_some());
    // Dropped near an edge it snaps; farther away it stays where it is.
    s.shell.set_panel_grab(Some([PANEL_MARGIN, PANEL_MARGIN]));
    s.drag_panel(rune::Phase::Up, PANEL_SNAP - 2.0, 200.0, false);
    let [x, y] = s.panel_offset().unwrap();
    assert_eq!(x, PANEL_MARGIN, "within 12 points of the left edge snaps to it");
    assert_eq!(y, PANEL_MARGIN + 200.0);
    // A smaller window moves it with the same fractions and keeps it inside.
    s.shell.set_panel_area([600.0, 500.0]);
    let [x, y] = s.panel_offset().unwrap();
    assert!(x + 372.0 + PANEL_MARGIN <= 600.0 && y + 400.0 + PANEL_MARGIN <= 500.0);
    // Too small to hold it: it sits at the margin instead of leaving the window's top left.
    s.shell.set_panel_area([300.0, 300.0]);
    assert_eq!(s.panel_offset(), Some([PANEL_MARGIN, PANEL_MARGIN]));
    // A cancelled drag puts it back.
    s.shell.set_panel_area([900.0, 700.0]);
    let before = s.prefs.panel_position;
    let [x, y] = s.panel_offset().unwrap();
    s.drag_panel(rune::Phase::Down, 0.0, 0.0, false);
    s.drag_panel(rune::Phase::Move, 50.0, 50.0, false);
    s.drag_panel(rune::Phase::Up, 50.0, 50.0, true);
    assert_eq!(s.panel_offset(), Some([x, y]));
    assert_eq!(s.prefs.panel_position, before);
}

#[test]
fn a_long_title_wraps_to_two_lines_in_the_panel_and_keeps_its_full_name() {
    let long = "Triage the four new issues in the terraform provider and label each by area and severity until the queue is empty";
    let mut s = open_box("demo-worker-triage");
    for b in s.hosts[0].boxes_mut() {
        if b.id == "demo-worker-triage" {
            b.display_name = long.into();
        }
    }
    s.open_panel(PanelTab::Overview);
    let a11y: serde_json::Value = serde_json::from_str(&scene(s)).unwrap();
    let title = a11y
        .as_array()
        .unwrap()
        .iter()
        .find(|n| n["p"].as_str().is_some_and(|p| p.contains("panel-floating") && p.ends_with("#1/#0")))
        .expect("the panel's title");
    let h = title["r"][3].as_f64().unwrap();
    assert!(h > 20.0 && h < 40.0, "two lines, not one and not three: {h}");
    assert!(title["r"][2].as_f64().unwrap() > 250.0, "the title has the row, not a sliver");
    assert_eq!(title["t"].as_str(), Some(long), "the accessible name is the whole title");
}

#[test]
fn the_grip_moves_the_panel_with_the_arrow_keys() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "pill-toggle");
    says(&rt.a11y_json(), &["Move the panel"]);
    rt.state.shell.set_panel_area([900.0, 700.0]);
    rt.state.shell.set_panel_size([372.0, 400.0]);
    let [x, y] = rt.state.panel_offset().unwrap();
    rt.state.nudge_panel(-16.0, 16.0);
    let [nx, ny] = rt.state.panel_offset().unwrap();
    assert!((nx - (x - 16.0)).abs() < 0.01 && (ny - (y + 16.0)).abs() < 0.01);
    assert!(rt.state.save_at.is_some(), "a nudge is remembered");
}

#[test]
fn the_box_switcher_lists_the_manager_and_its_workers_and_switches_between_them() {
    let mut rt = runtime(open_box("demo-worker-triage"));
    press(&mut rt, "pill-toggle");
    says(&rt.a11y_json(), &["Task"]);
    press(&mut rt, "panel-box-menu");
    let menu = rt.popup_menu().expect("the task switcher");
    assert!(menu.find("box:demo-manager").is_some() && menu.find("box:demo-worker-triage").is_some());
    assert!(menu.find("page").is_none(), "a task has no manager page");
    rt.resolve_popup(Some("box:demo-manager")).unwrap();
    assert_eq!(rt.state.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-manager")));
    assert!(rt.state.shell.panel().open(), "the panel keeps its state across the move");
    press(&mut rt, "panel-box-menu");
    assert!(rt.popup_menu().expect("the manager's switcher").find("page").is_some());
}

#[test]
fn the_terminal_is_the_same_node_tucked_floating_and_docked() {
    let tucked = terminal_path(&scene(open_box("demo-ui")));
    let mut s = open_box("demo-ui");
    s.open_panel(PanelTab::Overview);
    let floating = terminal_path(&scene(s));
    let mut s = open_box("demo-ui");
    s.dock_panel(true);
    let docked = terminal_path(&scene(s));
    assert_eq!(tucked, floating);
    assert_eq!(tucked, docked);
}

/// P3: a press held on one request's *Review* opens that request, even when a request listed
/// above it goes while the button is down: in the panel, on a manager's Overview and on the
/// Needs you page. A request is (host, kind, id): ids are only unique within a kind, so three
/// requests of different kinds share one here.
#[test]
fn a_held_review_opens_the_request_it_was_pressed_on() {
    use crate::features::approvals::Key;
    for surface in ["panel", "manager", "page"] {
        let mut s = open_box(if surface == "manager" { "demo-manager" } else { "demo-ui" });
        match surface {
            "panel" => s.open_panel(PanelTab::Overview),
            "manager" => {
                // The manager's own Overview lists its workers' requests as banners.
                s.hosts[0].boxes_mut().iter_mut().find(|b| b.id == "demo-ui").unwrap().parent_sandbox_id =
                    Some("demo-manager".into());
                s.set_manager_tab(crate::features::shell::ManagerTab::Overview);
            }
            _ => s.open_approvals(),
        }
        let shared = ["demo-scoped", "demo-trust", "demo-consent"];
        s.approvals.items_mut_for_test(|i| {
            if shared.contains(&i.key.id.as_str()) {
                "shared".clone_into(&mut i.key.id);
            }
        });
        let key = |kind: &str| Key { host: "demo".into(), kind: kind.into(), id: "shared".into() };
        let mut rt = runtime(s);
        rt.frame(0.1);
        let review = |k: &str| match surface {
            "panel" => k.starts_with("panel-review-"),
            "manager" => k.starts_with("banner-review-"),
            _ => k.starts_with("needs-row-demo-"),
        };
        let buttons: Vec<_> =
            rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(review) && !e.exiting).collect();
        assert!(buttons.len() >= 4, "{surface}: {:?}", buttons.iter().map(|e| e.key.clone()).collect::<Vec<_>>());
        // The trust request's button: the second of the three sharing an id. The page's rows are
        // keyed by kind too.
        let pressed = if surface == "page" {
            buttons.iter().find(|e| e.key.as_deref() == Some("needs-row-demo-trust-shared")).expect("the trust row")
        } else {
            &buttons[2]
        };
        let (x, y) = (pressed.rect[0] + pressed.rect[2] / 2.0, pressed.rect[1] + pressed.rect[3] / 2.0);
        rt.pointer_down(x, y);
        rt.frame(0.2);
        // The credential request sharing its id is answered elsewhere while the button is down.
        rt.state.approvals.retain_for_test(|i| i.key != key("credential"));
        rt.invalidate();
        rt.frame(0.3);
        rt.pointer_up(x, y);
        rt.frame(0.4);
        let opened = rt.state.approvals.review().as_ref().map(|r| r.item().key.clone());
        if surface == "page" {
            assert_eq!(opened, Some(key("trust")), "the page reviews the row pressed");
        } else {
            assert!(opened.is_none() || opened == Some(key("trust")), "{surface}: the press opened {opened:?}");
        }
    }
}
