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
    says(&a11y, &["Triage 4 new issues", "a worker of terraform-manager"]);
    let a11y = scene(open_box("demo-manager"));
    says(&a11y, &["Watching"]);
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
fn start_shows_working_on_it_and_then_stop() {
    let mut rt = runtime(open_box("demo-api"));
    rt.state.jobs.set_inline(true);
    press(&mut rt, "box-primary");
    let a11y = rt.a11y_json();
    says(&a11y, &["Working on it\u{2026}"]);
    for t in 1..8 {
        rt.state.tick(f64::from(t));
    }
    rt.invalidate();
    rt.frame(rt.state.now + 0.3);
    let a11y = rt.a11y_json();
    says(&a11y, &["Stop"]);
    never_says(&a11y, &["Working on it"]);
}

#[test]
fn the_new_shell_has_header_b_and_no_classic_chrome() {
    let a11y = scene(open_box("demo-ui"));
    // Header B is the only header row: no toolbar, no shell-tab row, no status bar.
    says(&a11y, &["Terminal", "Files", "Details", "Agent terminal"]);
    never_says(&a11y, &["Toggle sidebar", "Toggle inspector", "Refresh workspace", "New box"]);
    never_says(&a11y, &["Shells", "Maximize agent", "Reload terminals", "Approvals (", "Demo computer"]);
    never_says(&a11y, &["Ctrl+Alt+I", "Toggle details"]);
    let mut agent = open_box("demo-ui");
    agent.shell.force_layout(true, false);
    let a11y = scene(agent);
    says(&a11y, &["Toggle sidebar", "Approvals ("]);
}

#[test]
fn a_paused_read_policy_does_not_bring_the_classic_status_bar_into_the_new_shell() {
    let mut s = open_box("demo-ui");
    s.prefs.discobox_refresh_policy.manual = true;
    never_says(&scene(s), &["Manual refresh", "Approvals ("]);
}

#[test]
fn a_failed_box_offers_repair_and_the_ports_pill_hides_when_there_are_none() {
    let a11y = scene(open_box("demo-tests"));
    says(&a11y, &["Repair"]);
    never_says(&a11y, &["0 ports", "ports"]);
}

/// The classic status bar (Approvals (n), Manual refresh) isn't the new shell's.
#[test]
fn the_new_shell_draws_no_classic_status_bar_for_manual_refresh() {
    let mut s = shell();
    s.prefs.discobox_refresh_policy.manual = true;
    let a11y = scene(s);
    never_says(&a11y, &["Manual refresh", "Approvals (", "approval-inbox"]);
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

/// Right edge of a node in the a11y tree, by the tail of its path.
fn right_edge(a11y: &str, key: &str) -> Option<f64> {
    let nodes: serde_json::Value = serde_json::from_str(a11y).unwrap();
    nodes.as_array().unwrap().iter().find(|n| n["p"].as_str().is_some_and(|p| p.ends_with(key))).map(|n| {
        let r = n["r"].as_array().unwrap();
        r[0].as_f64().unwrap() + r[2].as_f64().unwrap()
    })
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
                right_edge(&a11y, if id == "demo-manager" { "box-tab-Jobs" } else { "box-tab-Files" }).unwrap();
            let bar_left = left("pill-needs")
                .or(left("pill-workers"))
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
        says(&a11y, &["4 needs you", "Open the panel", "Box actions"]);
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
