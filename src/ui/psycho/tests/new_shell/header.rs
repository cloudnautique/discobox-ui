use super::*;

#[test]
fn scene_header_b() {
    let a11y = scene(open_box("demo-ui"));
    says(&a11y, &["Terminal", "Files", "Desktop", "Details", "Stop", "Native macOS workspace", "4 needs you"]);
    says(&a11y, &["Running · acme/discobox-ui · feature/native-workspace"]);
    never_says(&a11y, &["Close inspector", "Tasks · "]);
    // A stopped box offers Start; a worker speaks of its manager.
    let a11y = scene(open_box("demo-api"));
    says(&a11y, &["Start"]);
    let a11y = scene(open_box("demo-worker-triage"));
    says(&a11y, &["Triage 4 new issues", "a task for terraform-manager"]);
    let a11y = scene(open_box("demo-manager"));
    // A manager: its status line, Chat and Reports, then Terminal and the pane's toggle; the
    // pills and the Overview, Jobs and Scheduled tabs are gone.
    says(&a11y, &["1 task running", "Chat", "Reports", "Terminal", "Hide the pane"]);
    never_says(&a11y, &["Overview", "Jobs", "pill-workers", "pill-usage", "pill-toggle"]);
    // Nothing open: Home.
    let mut s = shell();
    s.open_home();
    says(&scene(s), &["Managers", "Since you were here"]);
}

#[test]
fn details_opens_the_panel_at_its_details_section_and_files_switch_the_pane() {
    let mut rt = runtime(open_box("demo-ui"));
    press(&mut rt, "box-details");
    assert!(rt.state.details_showing() && rt.state.shell.panel().tab() == PanelTab::Details);
    let a11y = rt.a11y_json();
    says(&a11y, &["Details", "Tags", "Tuck the panel"]);
    never_says(&a11y, &["Close inspector", "workspace-inspector"]);
    press(&mut rt, "box-details");
    assert!(!rt.state.details_showing());
    assert!(rt.state.terminal_mut().is_some());
    press(&mut rt, "box-tab-Files");
    assert!(rt.state.files.visible());
    press(&mut rt, "box-tab-Terminal");
    assert!(!rt.state.files.visible());
    assert!(rt.state.terminal_mut().is_some(), "the terminal is kept across Files");
}

#[test]
fn start_shows_its_progress_and_then_stop() {
    let mut rt = runtime(open_box("demo-api"));
    rt.state.jobs.set_inline(true);
    press_primary(&mut rt);
    let a11y = rt.a11y_json();
    says(&a11y, &["Starting task\u{2026}", "Waiting for Discobox to finish preparing this task."]);
    never_says(&a11y, &["Working on it"]);
    for t in 1..8 {
        rt.state.tick(f64::from(t));
    }
    rt.invalidate();
    rt.frame(rt.state.now + 0.3);
    let a11y = rt.a11y_json();
    says(&a11y, &["Stop"]);
    never_says(&a11y, &["Starting task", "Task stopped"]);
}

#[test]
fn a_failed_box_offers_repair_and_the_ports_pill_hides_when_there_are_none() {
    let a11y = scene(open_box("demo-tests"));
    says(&a11y, &["Repair"]);
    never_says(&a11y, &["0 ports", "ports"]);
}

/// The header's stats pill and the panel's Details read the same listing the same way: CPU,
/// memory and disk for a running box, disk alone for a stopped one, and when it was last active.
#[test]
fn the_stats_pill_and_the_panel_say_the_same_readings() {
    let mut s = open_box("demo-ui");
    let sel = s.selection.live().cloned().expect("open");
    let at = (chrono::Utc::now() - chrono::Duration::minutes(5)).to_rfc3339();
    for b in s.hosts[0].boxes_mut() {
        if b.id == sel.id {
            b.runtime.last_active_at = Some(at.clone());
        }
    }
    let h = &s.hosts[0];
    let b = h.find(&sel.id).unwrap();
    let stats = crate::resources::box_stats(b);
    let (cpu, memory, disk) =
        (stats.cpu.clone().expect("cpu"), stats.memory.clone().expect("memory"), stats.disk.clone().expect("disk"));
    let header = crate::ui::psycho::workspace::box_header_model(&s, h, b, false, 1600.0);
    assert_eq!(header.pills.stats, format!("{cpu} \u{b7} {memory} \u{b7} {disk} disk"));
    assert!(header.pills.compact == 0 && header.pills.stats_fit);
    let panel = crate::ui::psycho::panel::model(&s, h, b, false);
    let fact = |label: &str| panel.facts.iter().find(|f| f.label == label).map(|f| f.value.clone());
    assert_eq!((fact("CPU"), fact("Memory"), fact("Disk")), (Some(cpu), Some(memory), Some(disk)));
    assert_eq!(fact("Last active").as_deref(), Some("5 min ago"));
    // On screen: the pill in a wide header, the facts under Details.
    let mut rt = Runtime::new(s, crate::ui::view, (1800.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    says(&rt.a11y_json(), &[&header.pills.stats]);
    let mut s = open_box("demo-ui");
    s.open_panel(PanelTab::Details);
    says(&scene(s), &["CPU", "Memory", "Disk"]);
    // A stopped box reports disk only; with no report at all there's no pill.
    let s = open_box("demo-api");
    let h = &s.hosts[0];
    let b = h.find("demo-api").unwrap();
    let stats = crate::resources::box_stats(b);
    assert!(stats.cpu.is_none() && stats.memory.is_none() && stats.disk.is_some());
    let mut quiet = b.clone();
    quiet.runtime.resources = None;
    assert_eq!(crate::resources::box_stats(&quiet).pill(), "");
}

/// A narrow header drops the stats before anything else, and never forces the rest to shrink.
#[test]
fn a_narrower_header_drops_the_stats_pill_first() {
    let s = open_box("demo-ui");
    let h = &s.hosts[0];
    let b = h.find("demo-ui").unwrap();
    let pills = |w: f32| crate::ui::psycho::workspace::box_header_model(&s, h, b, false, w).pills;
    assert!(pills(2400.0).stats_fit);
    let first_loss = (800..2400).step_by(10).rev().map(|w| w as f32).find(|w| !pills(*w).stats_fit).expect("it drops");
    let (kept, lost) = (pills(first_loss + 10.0), pills(first_loss));
    assert_eq!((kept.compact, lost.compact), (0, 0), "the rest is still in full when the stats go");
}

#[test]
fn the_headers_menu_stays_inside_the_window_at_every_width() {
    for (id, long) in [
        ("demo-ui", false),
        ("demo-manager", false),
        ("demo-api", false),
        ("demo-tests", false),
        ("demo-worker-triage", false),
    ]
    .into_iter()
    .chain([("demo-ui", true), ("demo-manager", true)])
    {
        // The window can't be narrower than its minimum, 1000.
        for width in (1000..=1700).step_by(20) {
            let mut s = open_box(id);
            if long {
                // A long harness name makes the widest usage pill.
                for h in s.hosts.iter_mut() {
                    for b in h.boxes_mut().iter_mut() {
                        b.config.model = Some("Claude Code Enterprise Edition".into());
                    }
                }
            }
            let mut rt = Runtime::new(s, crate::ui::view, (width as f32, 850.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.1);
            let a11y = rt.a11y_json();
            let edge = right_edge(&a11y, "box-more").unwrap_or_else(|| panic!("no menu at {width} for {id}"));
            let left = |key: &str| {
                let nodes: serde_json::Value = serde_json::from_str(&a11y).unwrap();
                nodes
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|n| n["p"].as_str().is_some_and(|p| p.ends_with(key)))
                    .map(|n| n["r"][0].as_f64().unwrap())
            };
            let tabs_right =
                right_edge(&a11y, if id == "demo-manager" { "box-tab-Reports" } else { "box-tab-Files" }).unwrap();
            let bar_left = left("manager-terminal")
                .or(left("pill-needs"))
                .or(left("pill-ports"))
                .or(left("pill-usage"))
                .or(left("pill-toggle"))
                .unwrap();
            assert!(bar_left - tabs_right >= 10.0, "{id} at {width}: the pills touch the tabs");
            assert!(edge <= f64::from(width), "{id} at {width}: the menu ends at {edge}");
        }
    }
}

/// Text measures differently on each platform, so no width is named here: the header is swept
/// from wide to narrow and the test asserts the order in which its pieces go.
#[test]
fn a_narrow_header_drops_the_pill_bar_a_piece_at_a_time() {
    // (the full usage label, the bare numbers, the ports pill) at each width, widest first.
    let mut seen: Vec<(i32, bool, bool, bool)> = Vec::new();
    for width in (800..=1600).rev().step_by(20) {
        let mut rt = Runtime::new(open_box("demo-ui"), crate::ui::view, (width as f32, 850.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.1);
        let a11y = rt.a11y_json();
        // Always there, however narrow.
        says(&a11y, &["4 needs you", "Open the panel", "Task actions"]);
        let full = a11y.contains("claude-sonnet 38% \u{b7} 5h / 62% wk");
        let numbers = a11y.contains("38% / 62%") && !a11y.contains("claude-sonnet");
        let ports = a11y.contains("3 ports");
        // Never the usage in two forms at once.
        assert!(!(full && numbers), "{width}: both usage forms");
        seen.push((width, full, numbers, ports));
    }
    let widest = seen[0];
    assert!(widest.1 && widest.3, "the widest header shows the full label and the ports: {widest:?}");
    // Where a piece was last shown, as the width falls; None when it never was.
    let last = |show: fn(&(i32, bool, bool, bool)) -> bool| seen.iter().filter(|row| show(row)).map(|row| row.0).min();
    let (full, numbers, ports) = (last(|r| r.1), last(|r| r.2), last(|r| r.3));
    let (full, numbers) = (full.expect("the label showed"), numbers.expect("the numbers showed"));
    // The full label goes first, then the numbers, then the ports pill.
    assert!(full > numbers, "the numbers outlast the full label: {full} vs {numbers}");
    if let Some(ports) = ports {
        assert!(numbers >= ports, "the ports pill outlasts the numbers: {numbers} vs {ports}");
    }
    // Each piece goes once and stays gone: nothing comes back at a narrower width.
    for (name, show) in
        [("label", (|r: &(i32, bool, bool, bool)| r.1) as fn(&(i32, bool, bool, bool)) -> bool), ("ports", |r| r.3)]
    {
        let first_gone = seen.iter().position(|r| !show(r)).unwrap_or(seen.len());
        assert!(seen[first_gone..].iter().all(|r| !show(r)), "the {name} came back at a narrower width");
    }
}

/// The header sizes its pill bar from estimates of the needs and usage pills, so each estimate
/// must cover the pill as drawn (with the bar's 5 pt gap after it), hot or not, in full or as
/// numbers. At the narrowest window, 1000, the pill bar then ends before the next button and the
/// menu stays in the window.
#[test]
fn the_needs_and_usage_estimates_cover_the_drawn_pills_down_to_the_narrowest_window() {
    use crate::ui::psycho::workspace::{box_header_model, estimated_width, needs_pill_width, usage_pill_width};
    // (box, its usage reading): as the demo has it, close to its limits (hot), or none reported,
    // which makes the label all letters. demo-tests runs no harness.
    let cases = [
        ("demo-ui", "demo"),
        ("demo-ui", "hot"),
        ("demo-ui", "none"),
        ("demo-manager", "demo"),
        ("demo-manager", "hot"),
        ("demo-tests", "demo"),
    ];
    for (id, reading) in cases {
        for width in [1000, 1100, 1200, 1250, 1300, 1350, 1400, 1500, 1700] {
            let mut s = open_box(id);
            let harness = s.hosts[0].find(id).unwrap().config.harness_config_id.clone();
            if let Some(harness) = harness.filter(|_| reading != "demo") {
                let five = crate::features::usage::card::FIVE_HOUR;
                let windows: &[(&str, f64, i64)] =
                    if reading == "hot" { &[(five, 88.0, 3600), ("Weekly", 96.0, 86_400)] } else { &[] };
                s.usage.set_reading_for_test("demo", &harness, windows);
            }
            let mut rt = Runtime::new(s, crate::ui::view, (width as f32, 850.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.1);
            let elements = rt.elements();
            let drawn =
                |key: &str| elements.iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map(|e| e.rect);
            let at = format!("{id} at {width}, usage {reading}");
            // The header as the app sized it: from the sidebar's edge to the menu and its padding.
            let sidebar = drawn("js:ui:shellSidebar").expect("the sidebar");
            let menu = drawn("box-more").expect("the menu");
            let room = menu[0] + menu[2] + 14.0 - (sidebar[0] + sidebar[2]);
            let header = {
                let h = &rt.state.hosts[0];
                box_header_model(&rt.state, h, h.find(id).unwrap(), false, room)
            };
            // What it draws: everything but the spacer, the room between the last tab or rail
            // button and the pill bar, less the gap either side of it.
            let left = elements
                .iter()
                .filter(|e| {
                    e.rect[1] < 52.0
                        && e.key
                            .as_deref()
                            .is_some_and(|k| k.starts_with("box-tab-") || k == "box-tasks" || k == "box-restore-layout")
                })
                .map(|e| e.rect[0] + e.rect[2])
                .fold(0.0, f32::max);
            // A manager has its own bar (Needs you, Terminal and the pane's toggle) for the pills.
            let bar = drawn("pill-bar").or_else(|| drawn("manager-bar")).expect("the pill bar");
            let drawn_width = room - (bar[0] - left - 20.0);
            let estimate = estimated_width(&header);
            assert!(estimate >= drawn_width, "{at}: sized as {estimate}, drawn {drawn_width}");
            if let Some(r) = drawn("pill-needs") {
                assert!(needs_pill_width(header.pills.needs) >= r[2] + 5.0, "{at}: needs pill is {}", r[2]);
            }
            if let Some(r) = drawn("pill-usage") {
                let estimate = usage_pill_width(&header.pills.usage, header.pills.compact == 0);
                assert!(estimate >= r[2] + 5.0, "{at}: usage pill is {}, estimated {estimate}", r[2]);
            }
            if width == 1000 {
                let bar = drawn("pill-bar").or_else(|| drawn("manager-bar")).expect("the pill bar");
                let next = drawn("box-editor").or_else(|| drawn("box-more")).expect("a button after the pills");
                assert!(bar[0] + bar[2] <= next[0], "{at}: the pill bar runs into the next button");
                let menu = drawn("box-more").expect("the menu");
                assert!(menu[0] + menu[2] <= width as f32, "{at}: the menu ends at {}", menu[0] + menu[2]);
            }
        }
    }
}
