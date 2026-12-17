use super::*;

/// Running is green in the sidebar, not the ink that stopped rows and
/// text use. (Pixels: the box list is the only thing in the sidebar column that can be green.)
#[test]
fn running_boxes_are_green_in_the_sidebar() {
    let Some(gpu) = parity::gpu() else { return };
    let green = |s: State| {
        let f = parity::render(&gpu, s, (1320, 850), true);
        let mut n = 0;
        for y in 0..f.height {
            for x in 0..250 {
                let i = ((y * f.width + x) * 4) as usize;
                let [r, g, b] = [f.rgba[i] as i32, f.rgba[i + 1] as i32, f.rgba[i + 2] as i32];
                if g > r + 30 && g > b + 30 {
                    n += 1;
                }
            }
        }
        n
    };
    assert!(green(shell()) > 8, "a running task should draw a green dot");
    let mut stopped = shell();
    for b in stopped.hosts[0].boxes_mut() {
        b.runtime.display_state = Some("stopped".into());
        b.runtime.runtime_state = Some("stopped".into());
    }
    assert!(green(stopped) < green(shell()), "stopped tasks draw hollow rings, not green");
}

#[test]
fn scene_shell_sidebar() {
    let a11y = scene(shell());
    // Sections are headings; Home, Review, All and the setup icons are buttons.
    says(
        &a11y,
        &[
            "Discobox",
            "Computers: Demo",
            "Home",
            "Needs you",
            "Managers, 1, expanded",
            "Tasks, 3, expanded",
            "New manager",
            "All",
        ],
    );
    says(&a11y, &["Approve GitHub access", "Approve GitHub sharing", "Turn on Discobox API", "Review"]);
    says(&a11y, &["terraform-manager", "Triage 4 new issues", "Nudge reviews over 7 days"]);
    says(&a11y, &["Native macOS workspace", "Review API pagination", "Investigate integration tests"]);
    // The harness is ready, so the icon carries no badge.
    says(&a11y, &["Harnesses", "Credentials", "Settings"]);
    never_says(&a11y, &["Set up", "Nothing needs you.", "A manager follows a factory repo"]);
}

#[test]
fn the_sidebar_lists_a_manager_with_its_workers_and_not_under_boxes() {
    let s = shell();
    let m = crate::ui::psycho::shell::model(&s, false);
    let manager = m.managers.iter().find(|g| g.item.key.id == "demo-manager").expect("a manager");
    let workers: Vec<_> = manager.workers.iter().map(|w| (w.item.key.id.as_str(), w.depth)).collect();
    assert_eq!(workers, [("demo-worker-reviews", 1), ("demo-worker-triage", 1)]);
    let boxes: Vec<_> = m.boxes.iter().map(|b| b.item.key.id.as_str()).collect();
    assert!(!boxes.contains(&"demo-manager") && !boxes.contains(&"demo-worker-triage"));
    // demo-api is a child of demo-ui: a tree under Boxes.
    let tree: Vec<_> = m.boxes.iter().map(|b| (b.item.key.id.as_str(), b.depth)).collect();
    assert!(tree.windows(2).any(|w| w[0] == ("demo-ui", 0) && w[1] == ("demo-api", 1)), "{tree:?}");
}

#[test]
fn nothing_needing_you_no_manager_and_no_harness_say_so() {
    let host = crate::app::Host::new(
        "demo",
        "Demo computer",
        "demo://",
        true,
        std::sync::Arc::new(crate::client::DemoClient::new(false)),
    );
    let mut s = State::new(vec![host], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..8 {
        s.tick(0.0);
    }
    s.hosts[0]
        .boxes_mut()
        .retain(|b| b.id != "demo-manager" && b.id != "demo-worker-triage" && b.id != "demo-worker-reviews");
    s.set_harness_configs_for_test("demo", Vec::new());
    s.tick(0.5);
    let a11y = scene(s);
    says(
        &a11y,
        &["Nothing needs you.", "A manager runs on a harness. Set one up first, then ask it for a manager with +."],
    );
    says(&a11y, &["Harnesses: Set up"]);
    never_says(&a11y, &["NEEDS YOU · "]);
    // With a harness ready the empty text points at "+".
    let mut s = shell();
    s.hosts[0].boxes_mut().retain(|b| !b.id.starts_with("demo-manager") && !b.id.starts_with("demo-worker"));
    says(&scene(s), &["A manager follows a factory repo and runs tasks for it. Ask your harness for one with +."]);
}

#[test]
fn pressing_a_row_opens_it_and_review_opens_the_sheet() {
    let mut rt = runtime(shell());
    press(&mut rt, "side-box-demo-demo-worker-triage");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-worker-triage"));
    press(&mut rt, "side-box-demo-demo-manager");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"), "a manager opens its task");
    press(&mut rt, "side-needs-demo-credential-demo-request");
    assert!(rt.state.approvals.open());
    assert_eq!(rt.state.approvals.review().as_ref().map(|r| r.item().key.id.clone()).as_deref(), Some("demo-request"));
}

/// The approval sheet names the box the way the sidebar does, not by its id.
#[test]
fn the_approval_sheet_names_the_box_not_its_id() {
    let mut rt = runtime(shell());
    press(&mut rt, "side-needs-demo-credential-demo-request");
    rt.frame(0.5);
    let a11y = rt.a11y_json();
    says(&a11y, &["Native macOS workspace"]);
    never_says(&a11y, &["demo-ui"]);
    // A request for GitHub links to where GitHub logins are kept.
    says(&a11y, &["GitHub accounts…"]);
    press(&mut rt, "approval-github-accounts"); // opens the Settings window, which a test has none of
}

/// A notice belongs to the page it appeared on.
#[test]
fn a_notice_goes_when_you_open_another_page_or_box() {
    let mut s = shell();
    s.open_home();
    s.notice = Some(("Sign-in to X cancelled. Nothing was saved.".into(), false));
    s.tick(1.0);
    s.tick(2.0);
    assert!(s.notice.is_some(), "it stays while you stay");
    s.open_onboarding(crate::features::onboarding::Step::Harness);
    s.tick(3.0);
    assert!(s.notice.is_none(), "another page lets it go");
    // One set while it navigates (the result of an action) is seen on the page it lands on.
    s.notice = Some(("Archived X.".into(), false));
    s.open_home();
    s.tick(4.0);
    assert!(s.notice.is_some());
    let first = s.hosts[0].boxes()[0].id.clone();
    s.select(BoxRef::new("demo", &first));
    s.tick(5.0);
    assert!(s.notice.is_none(), "another task too");
}

#[test]
fn home_all_and_plus_do_what_the_sidebar_says() {
    let mut rt = runtime(shell());
    press(&mut rt, "side-manager-add");
    assert!(rt.state.new_box.is_none(), "never a form");
    assert!(matches!(rt.state.shell.page(), crate::features::shell::Page::Onboarding(_)));
    let mut rt = runtime(shell());
    press(&mut rt, "nav-home");
    assert!(rt.state.selection.selected().is_none());
    assert_eq!(rt.state.shell.page(), crate::features::shell::Page::Home);
    let mut rt = runtime(shell());
    press(&mut rt, "side-inbox-open");
    assert!(rt.state.approvals.open() && rt.state.approvals.review().is_none(), "All opens the inbox");
}

#[test]
fn an_answered_approval_leaves_the_sidebar_without_a_refresh() {
    use crate::features::approvals::Update;
    let mut s = shell();
    assert_eq!(crate::ui::psycho::shell::model(&s, false).needs.len(), 4);
    let generation = s.hosts[0].generation();
    let left: Vec<_> = s.approvals.host_items("demo").filter(|i| i.key.id != "demo-request").cloned().collect();
    s.apply(
        crate::features::approvals::ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(Ok(left)) }
            .into(),
        1.0,
    );
    assert_eq!(crate::ui::psycho::shell::model(&s, false).needs.len(), 3);
    says(&scene(s), &["Needs you"]);
}

/// MANAGERS and BOXES collapse from their headers; a collapsed header keeps its count and a dot
/// when something in it needs you; each manager's workers collapse too; all of it is remembered.
#[test]
fn sidebar_sections_collapse_and_are_remembered() {
    let mut s = shell();
    let a11y = scene(open_box("demo-ui"));
    says(&a11y, &["Review API pagination", "Triage 4 new issues"]);
    apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "boxes".into() } }, None);
    assert!(s.prefs.sidebar_collapsed.contains(&"boxes".to_owned()), "kept in prefs");
    let a11y = scene({
        let mut s = open_box("demo-ui");
        apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "boxes".into() } }, None);
        s
    });
    never_says(&a11y, &["Review API pagination"]);
    // The header says it is collapsed, keeps the count, and flags a box that needs you.
    says(&a11y, &["Tasks, 3, collapsed, needs you"]);
    says(&a11y, &["Triage 4 new issues"]);
    // Managers collapse on their own, and the workers of one manager apart from the rest.
    let a11y = scene({
        let mut s = open_box("demo-ui");
        apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "managers".into() } }, None);
        s
    });
    never_says(&a11y, &["terraform-manager", "Triage 4 new issues"]);
    says(&a11y, &["Managers, 1, collapsed", "Review API pagination"]);
    let a11y = scene({
        let mut s = open_box("demo-ui");
        apply(
            &mut s,
            Action::Shell { action: ShellAction::FoldSection { key: "workers:demo/demo-manager".into() } },
            None,
        );
        s
    });
    says(&a11y, &["terraform-manager", "Review API pagination", "2 tasks, collapsed"]);
    never_says(&a11y, &["Triage 4 new issues"]);
    // Expanding again forgets it.
    apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "boxes".into() } }, None);
    assert!(s.prefs.sidebar_collapsed.is_empty());
    // Archived is remembered too.
    assert!(!s.prefs.shell_archived_open);
    apply(&mut s, Action::Boxes { action: BoxesAction::ToggleArchived {} }, None);
    assert!(s.prefs.shell_archived_open);
}

/// The headers are buttons the keyboard reaches (focusable, like the Archived toggle).
#[test]
fn sidebar_section_headers_are_buttons() {
    let a11y = scene(shell());
    for label in ["Tasks, 3, expanded", "Managers, 1, expanded"] {
        let at = a11y.find(&format!("\"t\":\"{label}\"")).unwrap_or_else(|| panic!("{label} in {a11y}"));
        assert!(a11y[..at].rsplit("{\"k\":").next().unwrap().starts_with("\"button\""), "{label} is a button");
    }
}

/// Pool resources is reachable from the new shell: each computer's row on Home, the
/// brand row's computer menu, and View.
#[test]
fn pool_resources_has_entry_points_in_the_new_shell() {
    let mut s = home_ready();
    let a11y = scene(home_ready());
    says(&a11y, &["Your computers", "Demo computer"]);
    // The computer's row opens the sheet for that computer.
    let mut rt = runtime(home_ready());
    press(&mut rt, "home-pool-demo");
    assert!(rt.state.pool_resources.is_some(), "the sheet opened");
    apply(&mut s, Action::Pool { action: PoolAction::Open { host: "demo".into() } }, None);
    assert!(s.pool_resources.is_some(), "the sheet opened");
    // One computer: the brand row offers it directly; the menu lists it; so does View.
    let s = shell();
    assert!(crate::ui::psycho::shell::model(&s, false).pool);
    let entries = crate::ui::sidebar::pool_entries(&s);
    assert_eq!(entries, vec![("pool:demo".to_owned(), "Pool resources\u{2026}".to_owned())]);
    assert_eq!(crate::ui::sidebar::pool_target(&s).as_deref(), Some("demo"));
}

/// cx:t38: the sidebar's memo is keyed by its model, so each input that changes a row changes it.
#[test]
fn what_the_sidebar_shows_is_what_its_memo_is_keyed_by() {
    use std::hash::{Hash, Hasher};
    let key = |s: &State| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        shell::model(s, false).hash(&mut h);
        h.finish()
    };
    let mut s = shell();
    let before = key(&s);
    assert_eq!(before, key(&s), "unchanged inputs, unchanged key");
    apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "boxes".into() } }, None);
    let collapsed = key(&s);
    assert_ne!(before, collapsed, "a collapsed section");
    apply(&mut s, Action::Boxes { action: BoxesAction::ToggleArchived {} }, None);
    assert_ne!(collapsed, key(&s), "the archived disclosure");
}
