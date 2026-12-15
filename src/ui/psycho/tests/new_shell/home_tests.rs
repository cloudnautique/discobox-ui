use super::*;

#[test]
fn scene_home_with_a_harness_and_managers() {
    let a11y = scene(home_ready());
    // What needs you: requests with Review, the box in error with Open.
    let waiting = shell().approvals.rows().count();
    assert!(waiting > 0, "the demo has requests");
    says(&a11y, &["Needs you", "Review", "Investigate integration tests has a problem", "Open"]);
    // The manager's card: its next job, its latest report and its workers.
    says(&a11y, &["Managers", "terraform-manager", "Next: tomorrow \u{b7} 09:00 \u{b7} Triage new issues"]);
    says(&a11y, &["Report \u{b7} 1 hr ago", "Triage 4 new issues, working", "Nudge reviews over 7 days, stopped"]);
    says(&a11y, &["12.0 GiB", "New manager"]);
    never_says(&a11y, &["for a manager"]);
    // The feed starts empty; the computer is counted.
    says(&a11y, &["Since you were here", "Nothing since you were here.", "Your computers", "Demo computer"]);
    says(&a11y, &["running \u{b7}", "across 6 boxes", "2 stopped boxes hold 17.0 GiB"]);
    // The harness bar, the greeting and the help sentence are gone.
    never_says(&a11y, &["Welcome back", "Each manager runs in a box of its own", "Watching", "No harness is ready"]);
    never_says(&a11y, &["First, a harness", "Start over", "Nothing needs you."]);
}

/// What a real server lists, as `discobox ls -o json` shows it (names changed): the extra
/// objects a box carries (`pool`, `harnessConfig`, `config.prompt` as a list), boxes with no
/// resources, no activity and no tags, an event-shaped box with `displayState` and no
/// `runtimeState`, an archived box and a box purged mid-archive.
fn real_listing() -> Vec<crate::model::Sandbox> {
    let list = serde_json::json!({"sandboxes": [
        {"id":"sbx_a","displayName":"Getting started","projectId":"p","poolId":"pool_1","platform":"linux/arm64",
         "createdAt":"2026-12-10T11:00:47-07:00","createdByUserId":"user_default",
         "config":{"harnessConfigId":"harness_1","name":"box-1","prompt":["You are helping set up a Discobox manager."],
           "user":{"gid":1000,"homeDirectory":"/home/discobox","name":"discobox","uid":1000}},
         "pool":{"cpuVcpus":0,"id":"pool_1","health":"ready","ready":true,"availableCpuVcpus":32},
         "meta":{"name":"Getting started","tags":{"onboarding":""}},"metaObservedAt":"2026-12-10T18:25:30Z",
         "runtime":{"state":"ready","runtimeState":"running","displayState":"running","lastActiveAt":"2026-12-10T18:00:48Z",
           "stateReportedAt":"2026-12-10T18:25:00Z","agentStatus":{"ports":[{"port":6900,"protocol":"http"}]}}},
        {"id":"sbx_m","displayName":"obot manager","projectId":"p","poolId":"pool_1","discoboxApi":true,
         "config":{"harnessConfigId":"harness_1","name":"box-2"},
         "meta":{"name":"obot manager","tags":{"manager":"","repo":"obot-platform/obot"}},
         "runtime":{"state":"ready","runtimeState":"stopped","displayState":"stopped","lastActiveAt":"2026-12-08T18:03:46Z"}},
        {"id":"sbx_w","displayName":"Worker","projectId":"p","poolId":"pool_1","parentSandboxId":"sbx_m",
         "config":{"harnessConfigId":"harness_1"},"meta":{"tags":{"job":"triage"}},
         "runtime":{"state":"ready","displayState":"running"}},
        {"id":"sbx_bare","projectId":"p","runtime":{"state":"ready"}},
        {"id":"sbx_old","displayName":"Old","projectId":"p","runtime":{"state":"archived","displayState":"archived","stateChangedAt":"2026-12-09T00:00:00Z"}},
        {"id":"sbx_gone","displayName":"Going","projectId":"p","runtime":{"state":"archiving","displayState":"archiving"}}
    ]});
    serde_json::from_value::<crate::model::SandboxList>(list).unwrap().sandboxes
}

/// Home on data shaped like a real server's, in each way it can be thin: it always draws, and
/// a manager with nothing read says so instead of leaving a gap. (The demo's data is always
/// whole, which is how a blank Home on a real server went unseen.)
#[test]
fn home_draws_on_real_shaped_data_however_thin() {
    let draw = |mut s: State| {
        *s.edit_host_inventory("demo").unwrap().boxes_mut() = real_listing();
        s.open_home();
        let a11y = scene(s);
        says(&a11y, &["Managers", "Since you were here", "Your computers"]);
        a11y
    };
    // A manager with no reports or wakes folder read (stopped, so nothing is read), a worker
    // with no stats and no activity, a box with no name or tags, archived boxes not counted.
    let a11y = draw(home_ready());
    says(&a11y, &["obot manager", "No reports yet", "Worker", "4 boxes"]);
    never_says(&a11y, &["Old", "Going"]);
    // A running manager whose folders haven't been read yet says it is reading.
    let mut s = home_ready();
    *s.edit_host_inventory("demo").unwrap().boxes_mut() = real_listing();
    s.edit_host_inventory("demo").unwrap().boxes_mut()[1].runtime.runtime_state = Some("running".into());
    s.edit_host_inventory("demo").unwrap().boxes_mut()[1].runtime.display_state = Some("running".into());
    s.open_home();
    says(&scene(s), &["obot manager", "Reading reports…"]);
    // No harness, no approvals, no computers' stats: still a page.
    let mut s = home_ready();
    s.approvals = Default::default();
    s.set_harness_configs_for_test("demo", Vec::new());
    *s.edit_host_inventory("demo").unwrap().boxes_mut() = real_listing();
    s.open_home();
    says(&scene(s), &["No harness is ready", "obot manager"]);
    // Nothing listed at all, and no computer loaded.
    let mut s = home_ready();
    s.edit_host_inventory("demo").unwrap().boxes_mut().clear();
    s.open_home();
    says(&scene(s), &["First, a harness"]);
}

/// A second computer, one still connecting and one with only archived boxes: Home names each
/// and counts only what is on it.
#[test]
fn home_draws_with_a_second_computer() {
    let mut s = home_ready();
    let client = std::sync::Arc::new(crate::client::DemoClient::new(false).without_managers());
    s.hosts.add(crate::app::Host::new("lab", "Lab", "demo://lab", true, client));
    s.connect_all();
    for t in 0..8 {
        s.tick(f64::from(t));
    }
    *s.edit_host_inventory("lab").unwrap().boxes_mut() =
        real_listing().into_iter().filter(|b| b.is_archived()).collect();
    s.open_home();
    let a11y = scene(s);
    says(&a11y, &["Demo computer", "Lab", "terraform-manager"]);
}

/// A view that throws, draws nothing, or can't be given its data shows a panel that says which
/// view and why, never a blank page.
#[test]
fn a_view_that_cannot_draw_says_so_instead_of_leaving_a_blank_page() {
    let mut s = home_ready();
    s.open_home();
    let source = "export function home() { throw new Error(\"no reports directory\"); }";
    s.psycho.script.reload(crate::ui::psycho::embedded().with("init.tsx", source)).unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    let a11y = rt.a11y_json();
    says(&a11y, &["no reports directory"]);
    // A view that returns nothing is named too.
    let mut s = home_ready();
    s.open_home();
    let source = "export function home() { return null; }";
    s.psycho.script.reload(crate::ui::psycho::embedded().with("init.tsx", source)).unwrap();
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    says(&rt.a11y_json(), &["The home view couldn’t be drawn", "it drew nothing"]);
}

#[test]
fn scene_home_with_nothing_waiting_says_so_in_one_line() {
    let mut s = home_ready();
    s.approvals = Default::default();
    s.edit_host_inventory("demo").unwrap().boxes_mut().retain(|b| !b.needs_attention());
    let a11y = scene(s);
    says(&a11y, &["Nothing needs you.", "Managers", "Since you were here"]);
    never_says(&a11y, &["home-need-go-request", "has a problem"]);
}

#[test]
fn scene_home_feed_marks_what_came_after_the_last_visit() {
    let mut s = home_ready();
    let now = crate::activity::now();
    s.push_home_feed_for_test("demo", "Old box deleted", now - 3_600.0);
    s.push_home_feed_for_test("demo", "Triage 4 new issues went to working", now - 120.0);
    s.home.set_since(Some(now - 600.0));
    let m = super::home::model(&s, 1000.0, false);
    let row = |t: &str| m.feed.iter().find(|r| r.text == t).unwrap().clone();
    assert!(row("Triage 4 new issues went to working").new);
    assert_eq!(row("Triage 4 new issues went to working").when, "2 min");
    assert!(!row("Old box deleted").new);
    let a11y = scene(s);
    says(&a11y, &["Triage 4 new issues went to working", "2 min", "Old box deleted", "1 hr"]);
    never_says(&a11y, &["Nothing since you were here."]);
}

#[test]
fn scene_home_with_managers_and_no_harness() {
    let mut s = home_ready();
    s.set_harness_configs_for_test("demo", Vec::new());
    let a11y = scene(s);
    says(&a11y, &["No harness is ready", "Harnesses", "terraform-manager"]);
    says(&a11y, &["Every box runs a harness. Sign one in and run its check before you ask for another manager."]);
    never_says(&a11y, &["Ask "]);
    let mut rt = runtime(home_without_harness());
    press(&mut rt, "home-need-go-harness");
    assert!(matches!(rt.state.shell.page(), crate::features::shell::Page::Harnesses(_)));
}

fn home_without_harness() -> State {
    let mut s = home_ready();
    s.set_harness_configs_for_test("demo", Vec::new());
    s
}

fn without_managers(mut s: State) -> State {
    s.hosts[0].boxes_mut().retain(|b| !crate::features::managers::is_manager(b) && b.parent_sandbox_id.is_none());
    s
}

#[test]
fn scene_home_first_run() {
    // A harness is set up: step 1 is done and step 2 is the way in.
    let a11y = scene(without_managers(home_ready()));
    says(&a11y, &["First, a harness", "Every box runs a harness: the coding agent that works in it, Claude Code"]);
    says(&a11y, &["Demo agent is ready", "Signed in and checked. Signing in set it up for every box that runs it."]);
    says(&a11y, &["Set up your first manager with it", "Start with Demo agent"]);
    never_says(&a11y, &["Welcome back", "Set up a harness"]);
    // No harness at all: the same page, with step 1 to do.
    let mut s = without_managers(home_ready());
    s.set_harness_configs_for_test("demo", Vec::new());
    let a11y = scene(s);
    says(
        &a11y,
        &["First, a harness", "Pick one, sign it in, and let Discobox check that it runs.", "Set up a harness"],
    );
    never_says(&a11y, &["Start with", "is ready"]);
    // With no harness configs read, the sidebar badge says Set up.
    says(&a11y, &["Set up"]);
}

#[test]
fn home_is_what_the_window_opens_on_and_its_buttons_lead_where_the_sidebars_do() {
    let mut rt = runtime(shell());
    assert!(rt.state.selection.selected().is_none(), "no box is picked for the person");
    press(&mut rt, "home-manager-demo-demo-manager");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-manager"));
    // A stopped worker's row opens it and starts nothing.
    let mut rt = runtime(shell());
    press(&mut rt, "home-worker-demo-demo-worker-reviews");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-worker-reviews"));
    assert!(rt.state.boxes.pending().is_empty(), "opening a worker starts nothing");
    let b = rt.state.host("demo").unwrap().find("demo-worker-reviews").unwrap();
    assert!(!b.is_running());
    let mut rt = runtime(shell());
    press(&mut rt, "home-new-manager");
    assert_eq!(
        rt.state.shell.page(),
        crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Harness)
    );
    // A request's Review opens the approval sheet on it.
    let mut rt = runtime(shell());
    let newest = rt.state.approvals.rows().last().unwrap().key.clone();
    let rid = format!("{}-{}-{}", newest.host, newest.kind, newest.id);
    // sec:t5: the card's controls are keyed by the request they were drawn for, so a press can
    // never land on a different request that takes their place.
    assert!(rt.find("home-card-review").is_none(), "no key shared by every request");
    let review = key_starting(&rt, &format!("home-card-review-{rid}~")).expect("the card's Review");
    assert!(rt.find(&format!("home-card-review-{}-other", rid)).is_none());
    press(&mut rt, &review);
    assert!(rt.state.approvals.open());
    assert_eq!(rt.state.approvals.review().as_ref().map(|r| r.item().key.clone()), Some(newest));
    // The box in error opens.
    let mut rt = runtime(shell());
    press(&mut rt, "home-need-go-error-demo-demo-tests");
    assert_eq!(rt.state.selection.selected().map(|b| b.id.as_str()), Some("demo-tests"));
    // Review under a computer selects the stopped boxes holding disk, and starts none.
    let mut rt = runtime(shell());
    press(&mut rt, "home-review-demo");
    let mut picked: Vec<&str> = rt.state.selection.picks().iter().map(|b| b.id.as_str()).collect();
    picked.sort_unstable();
    assert_eq!(picked, ["demo-api", "demo-worker-reviews"]);
    assert!(rt.state.boxes.pending().is_empty());
}

/// Home's manager cards fill the column; the feed and the computers sit side by side in a wide
/// window and stack in a narrow one.
#[test]
fn home_puts_the_managers_beside_the_feed_and_computers_when_wide() {
    let at = |width: f32| -> ((f32, f32), (f32, f32)) {
        let mut rt = Runtime::new(home_ready(), crate::ui::view, (width, 900.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        (rt.find("home-managers").unwrap(), rt.find("home-feed").unwrap())
    };
    let (managers, feed) = at(1100.0);
    assert!(feed.0 > managers.0 + 300.0, "side by side: {managers:?} {feed:?}");
    let (managers, feed) = at(1000.0);
    assert!((feed.0 - managers.0).abs() < 20.0 && feed.1 > managers.1 + 40.0, "stacked: {managers:?} {feed:?}");
}

/// In a wide window the two columns end on the same line, whatever the number of managers and
/// computers: the last card of each grows to fill. Stacked, nothing stretches.
#[test]
fn home_columns_end_on_the_same_line() {
    let bottom = |rt: &Runtime<State>, key: &str| {
        let r = rect_of(rt, key);
        r[1] + r[3]
    };
    for (managers, labs) in [(1, 0), (3, 0), (1, 1), (3, 1)] {
        for width in [1100.0_f32, 1500.0] {
            let mut s = home_ready();
            if let Some(mut h) = s.edit_host_inventory("demo") {
                let template = h.boxes().iter().find(|b| crate::features::managers::is_manager(b)).cloned().unwrap();
                for i in 1..managers {
                    let mut m = template.clone();
                    m.id = format!("extra-manager-{i}");
                    m.display_name = format!("extra-manager-{i}");
                    h.boxes_mut().push(m);
                }
            }
            s.jobs.set_inline(true);
            for lab in 0..labs {
                let id = format!("lab{lab}");
                s.hosts.add(crate::Host::new(
                    &id,
                    "Lab",
                    "discobox://lab",
                    false,
                    crate::Arc::new(crate::DemoClient::new(false)),
                ));
                s.connect(&id);
                s.tick(0.0);
                s.tick(0.0);
            }
            let mut rt = Runtime::new(s, crate::ui::view, (width, 1100.0), Env::new(true, 1.0));
            rt.frame(0.0);
            rt.frame(0.25);
            let cards: Vec<String> = rt
                .elements()
                .into_iter()
                .filter_map(|e| e.key)
                .filter(|k| k.starts_with("home-manager-") || k.starts_with("home-computer-"))
                .collect();
            let last_manager = cards.iter().rfind(|k| k.starts_with("home-manager-")).expect("a manager card");
            let last_computer = cards.iter().rfind(|k| k.starts_with("home-computer-")).expect("a computer card");
            let (a, b) = (bottom(&rt, last_manager), bottom(&rt, last_computer));
            assert!((a - b).abs() < 1.0, "{managers} managers, {} computers, {width} wide: {a} vs {b}", 1 + labs);
        }
    }
}

/// Side by side, "Your managers" (its New manager button makes the row taller) and "Since you
/// were here" sit on one line.
#[test]
fn home_column_headings_share_a_line() {
    {
        let s = home_ready();
        let mut rt = Runtime::new(s, crate::ui::view, (1400.0, 900.0), Env::new(true, 1.0));
        rt.frame(0.0);
        rt.frame(0.25);
        let y = |text: &str| {
            rt.elements()
                .into_iter()
                .find(|e| e.text.as_deref() == Some(text))
                .unwrap_or_else(|| panic!("no {text}"))
                .rect[1]
        };
        assert!(
            (y("Your managers") - y("Since you were here")).abs() < 1.0,
            "{} vs {}",
            y("Your managers"),
            y("Since you were here")
        );
    }
}

/// The briefing is one paragraph that wraps inside 640 points, its facts in semibold, and says
/// its whole sentence to assistive technology.
#[test]
fn the_briefing_is_one_wrapping_paragraph() {
    let mut rt = Runtime::new(home_ready(), crate::ui::view, (1400.0, 900.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    let r = rect_of(&rt, "home-briefing");
    assert!(r[2] <= 640.5 && r[3] > 10.0, "{r:?}");
    says(&rt.a11y_json(), &["things are waiting on you."]);
    let mut narrow = Runtime::new(home_ready(), crate::ui::view, (700.0, 900.0), Env::new(true, 1.0));
    narrow.frame(0.0);
    narrow.frame(0.25);
    assert!(rect_of(&narrow, "home-briefing")[3] > r[3] + 10.0, "it wraps to more lines in a narrow window");
}
