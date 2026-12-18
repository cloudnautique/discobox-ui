use super::*;
use crate::scenes::fixtures::connect_demo;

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
    // Sections are headings; Home, Needs you and the setup icons are buttons.
    says(&a11y, &["Discobox", "Computers: Demo", "Home", "Needs you", "Managers, 1, expanded", "Tasks", "New manager"]);
    // Needs you is a page with a count, not a list (Act 6 §4).
    says(&a11y, &["Needs you: 5"]);
    never_says(&a11y, &["Approve GitHub access", "Approve GitHub sharing", "Turn on Discobox API", "side-inbox-open"]);
    says(&a11y, &["terraform-manager", "side-box-demo-demo-manager", "nav-tasks"]);
    // Its tasks are on the Tasks page, not here (Act 6).
    never_says(&a11y, &["side-box-demo-demo-worker", "side-box-demo-demo-ui", "side-section-boxes"]);
    // The harness is ready, so the icon carries no badge.
    says(&a11y, &["Harnesses", "Credentials", "Settings"]);
    never_says(&a11y, &["Set up", "Nothing needs you.", "A manager follows a factory repo"]);
}

/// Act 6: the sidebar lists managers only. Their workers, every other task and the archived
/// boxes are on the Tasks page.
#[test]
fn the_sidebar_lists_managers_and_no_tasks() {
    let s = shell();
    let m = crate::ui::psycho::shell::model(&s, false);
    let managers: Vec<_> = m.managers.iter().map(|b| b.item.key.id.as_str()).collect();
    assert_eq!(managers, ["demo-manager"]);
    let a11y = scene(s);
    // Home, beside it, names tasks: look for the sidebar's rows and fields by key.
    never_says(&a11y, &["side-box-demo-demo-worker", "side-box-demo-demo-ui", "side-archived", "side-search"]);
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
    connect_demo(&mut s, 8);
    s.hosts[0]
        .boxes_mut()
        .retain(|b| b.id != "demo-manager" && b.id != "demo-worker-triage" && b.id != "demo-worker-reviews");
    s.set_harness_configs_for_test("demo", Vec::new());
    s.tick(0.5);
    let a11y = scene(s);
    says(&a11y, &["A manager runs on a harness. Set one up first, then ask it for a manager with +."]);
    says(&a11y, &["Harnesses: Set up"]);
    never_says(&a11y, &["NEEDS YOU · "]);
    // With a harness ready the empty text points at "+".
    let mut s = shell();
    s.hosts[0].boxes_mut().retain(|b| !b.id.starts_with("demo-manager") && !b.id.starts_with("demo-worker"));
    says(&scene(s), &["A manager follows a factory repo and runs tasks for it. Ask your harness for one with +."]);
}

#[test]
fn pressing_a_row_opens_it_and_a_request_opens_its_review() {
    let mut rt = runtime(shell());
    press(&mut rt, "side-box-demo-demo-manager");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"), "a manager opens its task");
    review_from_needs_you(&mut rt, "credential-demo-request");
    assert_eq!(rt.state.approvals.review().as_ref().map(|r| r.item().key.id.clone()).as_deref(), Some("demo-request"));
}

/// Needs you, then the request's row: its review, on the right.
fn review_from_needs_you(rt: &mut Runtime<State>, request: &str) {
    press(rt, "nav-needs-you");
    press(rt, &format!("needs-row-demo-{request}"));
}

/// The review names the box the way the sidebar does, not by its id.
#[test]
fn the_review_names_the_box_not_its_id() {
    let mut rt = runtime(shell());
    review_from_needs_you(&mut rt, "credential-demo-request");
    rt.frame(0.5);
    let a11y = rt.a11y_json();
    says(&a11y, &["Native macOS workspace"]);
    // The review's words (the sidebar's keys carry ids, which nobody reads).
    let nodes: serde_json::Value = serde_json::from_str(&a11y).unwrap();
    let review: Vec<&str> = nodes
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| n["p"].as_str().is_some_and(|p| p.contains("needs-review")))
        .filter_map(|n| n["t"].as_str())
        .collect();
    assert!(review.contains(&"Native macOS workspace"), "{review:?}");
    assert!(!review.iter().any(|t| t.contains("demo-ui")), "{review:?}");
    // A request for GitHub links to where GitHub logins are kept.
    says(&a11y, &["GitHub accounts…"]);
    press(&mut rt, "review-github-accounts"); // opens the Settings window, which a test has none of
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
fn home_needs_you_and_plus_do_what_the_sidebar_says() {
    let mut rt = runtime(shell());
    press(&mut rt, "side-manager-add");
    assert!(rt.state.new_box.is_none(), "never a form");
    assert!(matches!(rt.state.shell.page(), crate::features::shell::Page::Onboarding(_)));
    let mut rt = runtime(shell());
    press(&mut rt, "nav-home");
    assert!(rt.state.selection.selected().is_none());
    assert_eq!(rt.state.shell.page(), crate::features::shell::Page::Home);
    let mut rt = runtime(shell());
    press(&mut rt, "nav-needs-you");
    assert_eq!(rt.state.shell.page(), crate::features::shell::Page::NeedsYou);
    assert_eq!(rt.state.needs_you.selected().map(|k| k.id.as_str()), Some("demo-request"), "on its first item");
    assert!(shell::model(&rt.state, false).needs_you && !shell::model(&rt.state, false).home);
}

#[test]
fn an_answered_approval_leaves_the_sidebar_without_a_refresh() {
    use crate::features::approvals::Update;
    let mut s = shell();
    let count = crate::ui::psycho::shell::model(&s, false).needs_count;
    let generation = s.hosts[0].generation();
    let left: Vec<_> = s.approvals.host_items("demo").filter(|i| i.key.id != "demo-request").cloned().collect();
    s.apply(
        crate::features::approvals::ApprovalsMsg { host: "demo".into(), generation, update: Update::Inbox(Ok(left)) }
            .into(),
        1.0,
    );
    assert_eq!(crate::ui::psycho::shell::model(&s, false).needs_count, count - 1);
    says(&scene(s), &[&format!("Needs you: {}", count - 1)]);
}

/// MANAGERS collapses from its header; collapsed, the header keeps its count; it is remembered.
#[test]
fn sidebar_sections_collapse_and_are_remembered() {
    let mut s = shell();
    apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "managers".into() } }, None);
    assert!(s.prefs.sidebar_collapsed.contains(&"managers".to_owned()), "kept in prefs");
    let a11y = scene({
        let mut s = open_box("demo-ui");
        apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "managers".into() } }, None);
        s
    });
    never_says(&a11y, &["side-box-demo-demo-manager"]);
    says(&a11y, &["Managers, 1, collapsed"]);
    // Expanding again forgets it.
    apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "managers".into() } }, None);
    assert!(s.prefs.sidebar_collapsed.is_empty());
    // Archived, on the Tasks page, is remembered too.
    assert!(!s.prefs.shell_archived_open);
    apply(&mut s, Action::Boxes { action: BoxesAction::ToggleArchived {} }, None);
    assert!(s.prefs.shell_archived_open);
}

/// The header is a button the keyboard reaches (focusable, like the Archived toggle).
#[test]
fn sidebar_section_headers_are_buttons() {
    let a11y = scene(shell());
    let label = "Managers, 1, expanded";
    let at = a11y.find(&format!("\"t\":\"{label}\"")).unwrap_or_else(|| panic!("{label} in {a11y}"));
    assert!(a11y[..at].rsplit("{\"k\":").next().unwrap().starts_with("\"button\""), "{label} is a button");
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
    apply(&mut s, Action::Shell { action: ShellAction::FoldSection { key: "managers".into() } }, None);
    let collapsed = key(&s);
    assert_ne!(before, collapsed, "a collapsed section");
    s.open_taskboard();
    assert_ne!(collapsed, key(&s), "the Tasks row, selected");
}

/// A manager named with a right-to-left override (U+202E) can't reverse its row: the sidebar, the
/// header and the chat show it without its bidi controls ("Release reganam of records" before).
#[test]
fn a_name_with_bidi_controls_shows_in_order() {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::managers_scene(&mut s, Some("demo-manager"));
    s.edit_host_inventory("demo")
        .unwrap()
        .boxes_mut()
        .iter_mut()
        .find(|b| b.id == "demo-manager")
        .unwrap()
        .display_name = "Release \u{202E}manager\u{202C} of \u{2066}records\u{2069}".into();
    let a11y = scene(s);
    says(&a11y, &["Release manager of records"]);
    for c in ['\u{202E}', '\u{202C}', '\u{2066}', '\u{2069}'] {
        assert!(!a11y.contains(c), "{c:?} reached the screen");
    }
}
