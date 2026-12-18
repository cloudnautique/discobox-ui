use super::*;
use crate::features::shell::{ManagerPaneTab, PaneShows};
use crate::scenes::fixtures::advance;

#[test]
fn scene_manager_tabs() {
    let a11y = scene(open_box("demo-manager"));
    // A manager opens on its chat (Act 6), with two tabs, its status, and Summary beside it.
    says(&a11y, &["Chat", "Reports", "terraform-manager", "Terminal", "Conversation with terraform-manager"]);
    says(&a11y, &["Summary", "Tasks", "Triage 4 new issues", "Repository", "acme/terraform-provider-acme"]);
    // Its terminal, files and schedule are in the pane, not tabs; there is no Overview.
    never_says(&a11y, &["box-tab-Terminal", "box-tab-Files", "box-tab-Overview", "box-tab-Scheduled"]);
    never_says(&a11y, &["Agent terminal", "box-details", "box-desktop", "box-primary", "pill-workers", "pill-usage"]);
    // Before its box has been read, Reports says so rather than that nothing is there.
    let mut s = open_box("demo-manager");
    s.clear_manager_files_for_test();
    s.set_manager_tab(ManagerTab::Reports);
    says(&scene(s), &["Reading its files…"]);
}

/// The leader's `f` shows a manager's files in the pane, and a plain box's beside its terminal.
#[test]
fn the_leader_files_key_shows_the_files_tab() {
    let mut s = manager_on(ManagerTab::Reports);
    s.show_files_tab();
    assert_eq!(s.manager_tab(), ManagerTab::Reports, "the page stays");
    assert_eq!(s.pane_shows(), Some(PaneShows::Manager(ManagerPaneTab::Files)));
    assert!(s.files.visible());
    s.show_files_tab();
    assert!(s.files.visible(), "pressing it again keeps Files showing");
    let mut plain = open_box("demo-ui");
    assert!(!plain.files.visible());
    plain.show_files_tab();
    assert!(plain.files.visible());
}

/// A manager's page with its box read: the demo manager has two reports and two wakes.
fn manager_on(tab: ManagerTab) -> State {
    let mut s = open_box("demo-manager");
    s.set_manager_tab(tab);
    // One tick reads its box, the next takes the answer.
    s.tick(0.0);
    s.tick(0.0);
    s
}

/// The shell as this box's own identity sees a real server: it leads no box, so harnesses,
/// requests and files are all refused (shapes copied from the real server, ids scrubbed).
fn refused() -> State {
    let mut s = State::new(vec![crate::hosts::demo_refused()], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    advance(&mut s, 0.0, 1.0, 8);
    s
}

#[test]
fn a_box_this_sign_in_does_not_lead_lands_on_a_readable_page() {
    let mut s = refused();
    s.own_box = None;
    s.select(BoxRef::new("demo", "demo-ui"));
    for t in 0..40 {
        s.tick(40.0 + f64::from(t));
    }
    let a11y = scene(s);
    says(
        &a11y,
        &[
            "Can\u{2019}t open this terminal",
            "doesn\u{2019}t lead this task",
            "discobox adopt <task>",
            "Terminal",
            "Files",
        ],
    );
    never_says(&a11y, &["Loading the terminal", "A task can\u{2019}t open itself"]);
}

#[test]
fn the_box_the_app_runs_in_is_labelled_and_says_a_box_cant_open_itself() {
    let mut s = refused();
    s.own_box = Some("demo-ui".into());
    s.select(BoxRef::new("demo", "demo-ui"));
    for t in 0..4 {
        s.tick(40.0 + f64::from(t));
    }
    assert!(s.details.current().is_some_and(|d| d.error_refused && !d.loaded()));
    let a11y = scene(s);
    says(
        &a11y,
        &["This task", "Can\u{2019}t open this terminal", "A task can\u{2019}t open itself through the server."],
    );
    never_says(&a11y, &["doesn\u{2019}t lead this task", "discobox adopt <task>"]);
    let a11y = scene(open_box("demo-ui"));
    never_says(&a11y, &["This task \u{b7}"]);
}

#[test]
fn a_sign_in_that_may_not_read_harnesses_gets_home_and_the_sidebar_that_say_so() {
    let a11y = scene(refused());
    says(&a11y, &["Managers", "terraform-manager", "Harnesses can\u{2019}t be read with this sign-in"]);
    says(&a11y, &["Couldn\u{2019}t read requests."]);
    never_says(&a11y, &["Connecting to Discobox", "Nothing needs you", "No harness is ready", "First, a harness"]);
    // The sentence the server's two refusals become, not the CLI hint they carry.
    let mut s = refused();
    s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    let a11y = scene(s);
    says(&a11y, &["This sign-in isn\u{2019}t allowed to read that here."]);
    never_says(&a11y, &["discobox adopt", "sandbox role permission"]);
}

#[test]
fn a_manager_this_sign_in_does_not_lead_says_so_instead_of_claiming_it_is_empty() {
    let mut s = refused();
    s.select(BoxRef::new("demo", "demo-manager"));
    s.pane_to_summary();
    s.tick(10.0);
    s.tick(10.0);
    // Summary says it can't read the schedule, never that there is none.
    let a11y = scene(s);
    says(&a11y, &["Scheduled", "Can\u{2019}t read its schedule"]);
    never_says(&a11y, &["Latest report", "discobox adopt", "HTTP 403"]);
    // Reports says the same of the reports.
    let mut s = refused();
    s.select(BoxRef::new("demo", "demo-manager"));
    s.set_manager_tab(ManagerTab::Reports);
    s.tick(10.0);
    s.tick(10.0);
    let a11y = scene(s);
    says(
        &a11y,
        &[
            "Can\u{2019}t read its reports and what it has scheduled",
            "This sign-in doesn\u{2019}t lead this task, so Discobox can\u{2019}t open it from here.",
        ],
    );
    never_says(&a11y, &["No reports yet", "Nothing scheduled yet"]);
}

#[test]
fn a_refused_read_of_a_managers_box_is_not_repeated_every_fifteen_seconds() {
    let mut s = refused();
    // Home asked first; this pins the manager page's own read.
    s.clear_manager_files_for_test();
    s.select(BoxRef::new("demo", "demo-manager"));
    s.pane_to_summary();
    s.tick(100.0);
    s.tick(100.0);
    let next = s.manager_files_wake().expect("it asks again, eventually");
    assert!(next >= 100.0 + 100.0, "a refusal waits minutes, not seconds: next at {next}");
}

#[test]
fn the_panel_of_a_box_whose_requests_cant_be_read_does_not_say_nothing_needs_you() {
    let mut s = refused();
    s.select(BoxRef::new("demo", "demo-ui"));
    s.open_panel(PanelTab::Overview);
    let a11y = scene(s);
    says(&a11y, &["Needs you", "Couldn\u{2019}t read requests."]);
    never_says(&a11y, &["Nothing needs you."]);
}

#[test]
fn scene_manager_reports() {
    let a11y = scene(manager_on(ManagerTab::Reports));
    // Newest first, the newest shown and rendered as Markdown, with its path in Files.
    says(&a11y, &["Reports \u{b7} 2", "2026-w50-review-queue.md", "first-assessment.md", "Finished 1 hr ago"]);
    says(&a11y, &["Open in Files", "Review queue, week 50", "#1174 is still red"]);
    never_says(&a11y, &["No reports yet", "Reading its task"]);
    // Choosing the older one shows it instead.
    let mut rt = runtime(manager_on(ManagerTab::Reports));
    press(&mut rt, "report-/home/demo/reports/first-assessment.md");
    rt.state.tick(40.0);
    rt.invalidate();
    rt.frame(0.25);
    let a11y = rt.a11y_json();
    says(
        &a11y,
        &["acme/terraform-provider-acme, at a glance", "Pull requests waiting on someone", "Finished 3 days ago"],
    );
    never_says(&a11y, &["#1174 is still red"]);
}

#[test]
fn scene_manager_summary() {
    let a11y = scene(manager_on(ManagerTab::Chat));
    // Soonest first, by the day; a wake's title is its note's first line; a file in .done/ is not
    // a wake, and the wake's path isn't shown.
    says(&a11y, &["Scheduled", "Triage new issues", "Tomorrow, 09:00", "Nudge reviews that have waited over 7 days"]);
    assert_eq!(a11y.matches(", 09:00").count(), 2, "both wakes at 09:00: {a11y}");
    never_says(&a11y, &["triage-last-week", "/home/demo/.discobox/wake", "Nothing scheduled yet."]);
    says(&a11y, &["Latest report", "Review queue, week 50", "1 hr ago"]);
    never_says(&a11y, &["No reports yet"]);
}

#[test]
fn scheduled_shows_three_then_more_and_an_overdue_wake_first() {
    let now = crate::features::usage::unix_now() as f64;
    assert_eq!(crate::ui::psycho::pane::scheduled_when(now - 7_200.0, now), ("Due 2 hr ago".into(), true));
    let (when, due) = crate::ui::psycho::pane::scheduled_when(now + 60.0, now);
    assert!(!due && (when.starts_with("Today, ") || when.starts_with("Tomorrow, ")), "{when}");
    let mut s = manager_on(ManagerTab::Chat);
    let target = BoxRef::new("demo", "demo-manager");
    s.set_manager_wakes_for_test(
        &target,
        &[
            ("Overdue", now - 7_200.0),
            ("A", now + 3_600.0),
            ("B", now + 7_200.0),
            ("C", now + 9_000.0),
            ("D", now + 10_000.0),
        ],
    );
    let mut rt = runtime(s);
    let a11y = rt.a11y_json();
    says(&a11y, &["Overdue", "Due 2 hr ago", "A", "B", "2 more"]);
    never_says(&a11y, &["\"t\":\"C\""]);
    press(&mut rt, "pane-scheduled-more");
    says(&rt.a11y_json(), &["\"t\":\"C\"", "\"t\":\"D\""]);
}

#[test]
fn a_manager_with_nothing_in_its_folders_says_so_and_a_stopped_one_is_not_read() {
    let empty = |tab| {
        let mut s = open_box("demo-manager");
        s.set_manager_tab(tab);
        s.set_manager_files_empty_for_test(&BoxRef::new("demo", "demo-manager"));
        scene(s)
    };
    says(&empty(ManagerTab::Reports), &["No reports yet", "The first assessment is still running."]);
    // Summary leaves out what isn't there.
    never_says(&empty(ManagerTab::Chat), &["Latest report", "Can\u{2019}t read its schedule", "Tomorrow, 09:00"]);
    // Stopped: nothing is asked of its box, and the page says it is stopped.
    let mut s = open_box("demo-manager");
    // What Home read while the manager ran.
    s.clear_manager_files_for_test();
    for b in s.hosts[0].boxes_mut() {
        if b.id == "demo-manager" {
            b.runtime.runtime_state = Some("stopped".into());
        }
    }
    s.set_manager_tab(ManagerTab::Reports);
    s.tick(0.0);
    let target = BoxRef::new("demo", "demo-manager");
    assert!(s.manager_files(&target).is_none_or(|f| !f.loaded), "a stopped manager isn't read");
    says(&scene(s), &["terraform-manager is stopped. Start it to run what it has scheduled."]);
}

#[test]
fn open_in_files_leaves_the_files_tab_in_the_reports_folder() {
    let mut rt = runtime(manager_on(ManagerTab::Reports));
    press(&mut rt, "report-files");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Manager(ManagerPaneTab::Files)));
    rt.state.tick(1.0);
    assert_eq!(rt.state.files.directory(), "/home/demo/reports", "the folder the report is in");
}

#[test]
fn the_tabs_switch_pages_terminal_toggles_and_a_manager_reopens_on_its_chat() {
    let mut rt = runtime(open_box("demo-manager"));
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Summary), "the pane opens on Summary");
    press(&mut rt, "box-tab-Reports");
    assert_eq!(rt.state.manager_tab(), ManagerTab::Reports);
    press(&mut rt, "manager-terminal");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Manager(ManagerPaneTab::Terminal)));
    press(&mut rt, "pane-tab-Files");
    assert!(rt.state.files.visible());
    press(&mut rt, "pane-tab-Terminal");
    assert!(!rt.state.files.visible(), "leaving Files closes it");
    // Pressed again, Terminal goes back to Summary; so does ✕.
    press(&mut rt, "manager-terminal");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Summary));
    press(&mut rt, "manager-terminal");
    press(&mut rt, "pane-close");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Summary));
    // The panel icon hides the pane, and shows it again.
    press(&mut rt, "manager-pane-toggle");
    assert_eq!(rt.state.pane_shows(), None);
    press(&mut rt, "manager-pane-toggle");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Summary));
    press(&mut rt, "manager-terminal");
    rt.state.select(BoxRef::new("demo", "demo-ui"));
    rt.state.select(BoxRef::new("demo", "demo-manager"));
    assert_eq!(rt.state.manager_tab(), ManagerTab::Chat, "leaving a manager forgets its page");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Summary), "and its pane");
}

#[test]
fn a_task_row_in_summary_opens_the_task_beside_the_chat() {
    let mut rt = runtime(open_box("demo-manager"));
    press(&mut rt, "pane-task-demo-demo-worker-triage");
    assert_eq!(rt.state.selection.selected().cloned(), Some(BoxRef::new("demo", "demo-manager")));
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Task));
    assert_eq!(rt.state.active_task().map(|t| t.tab()), Some(crate::features::task_rail::TaskTab::Activity));
    says(&rt.a11y_json(), &["Conversation with terraform-manager", "Triage 4 new issues", "Activity", "Changes"]);
    press(&mut rt, "pane-close");
    assert_eq!(rt.state.pane_shows(), Some(PaneShows::Summary));
}

#[test]
fn a_stopped_manager_offers_start_and_says_so_on_its_pages() {
    let mut s = open_box("demo-manager");
    for h in s.hosts.iter_mut() {
        if let Some(b) = h.boxes_mut().iter_mut().find(|b| b.id == "demo-manager") {
            b.runtime.runtime_state = Some("stopped".into());
        }
    }
    s.pane_to_summary();
    let a11y = scene(s);
    says(&a11y, &["Start", "Stopped", "terraform-manager is stopped", "Start it to send a message", "Summary"]);
}

/// In a narrow window the split stacks (terminal above, files below) rather than squeezing the
/// terminal.
#[test]
fn a_narrow_window_stacks_the_files_split() {
    let mut s = open_box("demo-ui");
    s.toggle_files();
    let find = |width: f32, key: &str| {
        let mut rt = Runtime::new(s_clone(&s), crate::ui::view, (width, 860.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        rt.find(key)
    };
    fn s_clone(_s: &State) -> State {
        let mut s = open_box("demo-ui");
        s.toggle_files();
        s
    }
    assert!(find(1100.0, "files-split-v").is_some(), "stacked at 1100 wide");
    assert!(find(1100.0, "files-split-h").is_none());
    assert!(find(1500.0, "files-split-h").is_some(), "side by side at 1500 wide");
}

#[test]
fn a_manager_has_no_details_button_but_its_pane_has_the_details_tab() {
    never_says(&scene(open_box("demo-manager")), &["box-details"]);
    let mut s = open_box("demo-manager");
    s.show_manager_in_pane(ManagerPaneTab::Details);
    says(&scene(s), &["Details", "Box ID", "demo-manager"]);
}

/// Files splits the workspace: the terminal stays live beside it, with a draggable divider
/// whose ratio is remembered. *Maximize* is the old full view; *Close* returns to the terminal.
#[test]
fn files_split_the_workspace_and_maximize_and_close_go_back() {
    let mut rt = runtime(open_box("demo-ui"));
    for t in 0..4 {
        rt.state.tick(1.0 + f64::from(t));
    }
    if let Some(t) = rt.state.selection.selected().cloned() {
        rt.state.selection.go_live(t);
    }
    for t in 0..4 {
        rt.state.tick(10.0 + f64::from(t));
    }
    assert!(rt.state.terminal_mut().is_some(), "the terminal is live before Files opens");
    press(&mut rt, "box-tab-Files");
    assert!(rt.state.files.visible() && !rt.state.files_cover_terminal(), "a split, not a takeover");
    assert!(rt.state.terminal_mut().is_some(), "the terminal is still live beside the files");
    let a11y = rt.a11y_json();
    says(&a11y, &["Files", "Maximize", "Close", "Agent terminal"]);
    assert!(rt.find("files-split-v").is_some(), "a divider between them (stacked at 1320 wide)");
    // The divider's ratio is remembered in the prefs.
    rt.state.set_pane_fraction("files-split-v", 0.4);
    assert!((rt.state.prefs.pane_fractions["files-split-v"] - 0.4).abs() < 1e-6);
    // Maximize covers the terminal; Restore splits again.
    press(&mut rt, "files-maximize");
    assert!(rt.state.files_cover_terminal() && rt.state.terminal_mut().is_none());
    says(&rt.a11y_json(), &["Restore split"]);
    press(&mut rt, "files-maximize");
    assert!(!rt.state.files_cover_terminal());
    // Close (and Esc, which calls it) returns to the terminal alone, with the keyboard there.
    press(&mut rt, "files-close");
    assert!(!rt.state.files.visible() && !rt.state.shell.files_max());
    assert_eq!(
        rt.state.focus.agent().cloned(),
        rt.state.selection.selected().cloned(),
        "the keyboard goes back to the terminal"
    );
    never_says(&rt.a11y_json(), &["Maximize"]);
    // Opening again starts as a split, not as the last maximized state.
    press(&mut rt, "box-tab-Files");
    press(&mut rt, "files-maximize");
    press(&mut rt, "files-close");
    press(&mut rt, "box-tab-Files");
    assert!(!rt.state.shell.files_max());
}

/// How many trees `f` derives.
fn trees(f: impl FnOnce()) -> usize {
    let derived = || crate::features::managers::DERIVED.get();
    let before = derived();
    f();
    derived() - before
}

/// The tree is sorted by name, so it isn't free: a frame of Home works it out once, not once for
/// each thing it asks, and neither does a view that shows a manager.
#[test]
fn a_home_tick_and_each_view_derive_the_tree_at_most_once() {
    let mut s = shell();
    s.open_home();
    s.tick(1.0);
    assert!(s.home_showing());
    let home = trees(|| {
        s.tick(2.0);
        s.next_wake();
    });
    assert_eq!(home, 1, "one tick of Home, and when it is next due");
    assert_eq!(trees(|| drop(home::model(&s, 1200.0, false))), 1, "Home");

    for id in ["demo-manager", "demo-worker-triage", "demo-ui"] {
        let s = open_box(id);
        let (h, b) = s.selected_box().unwrap();
        assert_eq!(trees(|| drop(workspace::box_header_model(&s, h, b, false, 1200.0))), 1, "{id}: header");
        assert_eq!(trees(|| drop(panel::model(&s, h, b, false))), 1, "{id}: panel");
        assert!(trees(|| drop(managers::page(&s, h, b, false))) <= 1, "{id}: page");
        let summary = crate::features::shell::PaneShows::Summary;
        assert!(trees(|| drop(crate::ui::psycho::pane::model(&s, h, b, summary, false, false))) <= 1, "{id}: pane");
        // A row walks up from its own box.
        assert_eq!(trees(|| drop(boxes::item(&s, h, b))), 0, "{id}: row");
        assert_eq!(trees(|| assert_eq!(s.worker_tab().is_some(), id == "demo-worker-triage")), 0, "{id}: tabs");
    }
}

/// A task whose manager is archived is the person's own on every surface: its avatar, its tabs,
/// its header and the panel agree.
#[test]
fn every_surface_agrees_that_an_archived_manager_owns_nothing() {
    let mut s = open_box("demo-worker-triage");
    let look = |s: &State| {
        let (h, b) = s.selected_box().unwrap();
        (
            boxes::item(s, h, b).avatar.kind,
            s.worker_tab().is_some(),
            workspace::box_header_model(s, h, b, false, 1200.0).sub.contains("a task for"),
            panel::model(s, h, b, false).switch,
            home::recorded_manager(s, h, b).is_some(),
        )
    };
    let recorded = look(&s).4;
    assert_eq!(look(&s), ("worker".into(), true, true, Some("Task".into()), recorded));
    for b in s.edit_host_inventory("demo").unwrap().boxes_mut().iter_mut().filter(|b| b.id == "demo-manager") {
        b.runtime.state = "archived".into();
    }
    assert_eq!(look(&s), ("box".into(), false, false, None, false));
}
