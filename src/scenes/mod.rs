use crate::app::State;
use crate::*;

/// What the main window's demo would send Settings, for its scenes.
pub(crate) fn demo_snapshot() -> settings::Snapshot {
    let mut s = State::new(vec![hosts::demo()], Prefs::default());
    s.hosts.add(Host::new("lab", "Lab", "discobox://d1-lab", false, Arc::new(DemoClient::new(false))));
    s.prefs.saved_connections = vec![prefs::ConnectionProfile {
        name: "Lab".into(),
        endpoint: "discobox://d1-lab".into(),
        ..Default::default()
    }];
    s.jobs.set_inline(true);
    s.connect_all();
    s.disconnect("lab");
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.tick(4.0);
    s.tick(4.0);
    s.settings_snapshot()
}

pub(crate) fn harness_management_scene(w: &mut settings::Settings, review: bool) {
    settings_catalog_scene(w, settings::Tab::Harnesses);
    w.open_harness("demo-harness".into(), "Demo agent".into(), Some("demo-ui".into()));
    w.tick();
    if review {
        w.review_harness();
        w.tick();
        if let Some(m) = &mut w.harness_manager.current {
            m.expanded = Some("change-0".into());
        }
    }
}

pub(crate) fn settings_catalog_scene(w: &mut settings::Settings, tab: settings::Tab) {
    w.jobs.set_inline(true);
    w.load(demo_snapshot());
    w.set_tab(tab);
    w.tick();
}

pub(crate) enum GithubScene {
    /// The card at step 1, with the Owner field.
    Add,
    /// The card at step 2, with Start over.
    StepTwo,
    /// An App left at step 2, in the list with Continue setup.
    Unfinished,
    /// Two Apps can sign in: Connect asks which.
    Choose,
    /// The list as it opens: a ready App, one GitHub no longer has (three buttons), the logins.
    Rows,
    /// "Use an existing app": the address and client ID filled in.
    Existing,
    /// ... and added: the card goes on to step 3.
    ExistingAdded,
}

/// The GitHub section of Settings ▸ Credentials in the offline demo, which starts with two Apps:
/// yours, ready, and an `acme` org's that GitHub no longer has.
pub(crate) fn github_scene(w: &mut settings::Settings, scene: GithubScene) {
    use crate::features::github::settings::IdentityAction;
    settings_catalog_scene(w, settings::Tab::Credentials);
    w.jobs.set_inline(true);
    match scene {
        GithubScene::Add => w.act_identity(IdentityAction::AddApp {}),
        GithubScene::StepTwo => {
            w.act_identity(IdentityAction::AddApp {});
            w.act_identity(IdentityAction::AppStep {});
        }
        GithubScene::Unfinished => {
            w.act_identity(IdentityAction::AddApp {});
            w.act_identity(IdentityAction::AppStep {});
            w.act_identity(IdentityAction::CloseCard {});
        }
        GithubScene::Existing | GithubScene::ExistingAdded => {
            w.act_identity(IdentityAction::AddApp {});
            w.act_identity(IdentityAction::UseExisting {});
            w.github_existing_url = rune::TextEdit::new("https://github.com/apps/discobox-lab");
            w.github_existing_id = rune::TextEdit::new("Iv23liDemoLab42");
            if matches!(scene, GithubScene::ExistingAdded) {
                w.act_identity(IdentityAction::AddExisting {});
            }
        }
        GithubScene::Rows => {}
        GithubScene::Choose => {
            w.github.add_app(prefs::GithubApp {
                client_id: "Iv23demo-lab".into(),
                slug: "acme-lab".into(),
                name: "acme-lab".into(),
                stage: "ready".into(),
                owner: "acme".into(),
                ..Default::default()
            });
            w.act_identity(IdentityAction::Connect { bot: false });
        }
    }
    w.tick();
    w.jobs.set_inline(false);
}

pub(crate) fn credential_scene(w: &mut settings::Settings, mode: credentials::Mode, edit_routes: bool) {
    settings_catalog_scene(w, settings::Tab::Credentials);
    w.jobs.set_inline(true);
    w.open_credential("demo-token".into(), "GitHub token".into(), mode);
    w.tick();
    if edit_routes {
        w.edit_credential_routes();
    }
    w.jobs.set_inline(false);
}

/// Headless scenes run against the demo with jobs inline, so a snapshot shows data.
pub(crate) fn pool_scene(s: &mut State, network: bool, clear: bool) {
    pool_scene_with(s, network, clear, !network && !clear);
}

/// The Pool resources sheet; `start` wakes the stopped demo box first.
pub(crate) fn pool_scene_with(s: &mut State, network: bool, clear: bool, start: bool) {
    demo_scene(s);
    s.jobs.set_inline(true);
    if start {
        s.box_action(&app::BoxRef::new("demo", "demo-api"), "start", None);
        s.tick(0.0);
        s.notice = None;
    }
    s.open_pool_resources("demo");
    s.tick(0.0);
    if network {
        s.read_pool_network();
        s.tick(0.0);
    }
    if clear {
        s.review_pool_action(true);
    }
    s.jobs.set_inline(false);
}

pub(crate) fn demo_scene(s: &mut State) {
    s.hosts.replace(vec![hosts::demo()]);
    s.prefs = Prefs::default();
    // `DISCOBOX_SNAP_APPEARANCE=light|dark` picks the theme of a `--snap` scene.
    if flag("snap").is_some()
        && let Ok(key) = std::env::var("DISCOBOX_SNAP_APPEARANCE")
    {
        s.prefs.app_appearance = theme::Appearance::from_key(&key);
    }
    s.prefs_path = None;
    s.terminals.set_live(false);
    s.selection.deselect();
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

/// The managers shell over a sign-in that leads nothing, as this box's own identity is on a real
/// server: harnesses, requests and files are refused.
pub(crate) fn refused_scene(s: &mut State) {
    s.hosts.replace(vec![hosts::demo_refused()]);
    s.own_box = None;
    s.prefs = Prefs::default();
    s.prefs_path = None;
    s.terminals.set_live(false);
    s.selection.deselect();
    s.jobs.set_inline(true);
    s.connect_all();
    for t in 0..8 {
        s.tick(f64::from(t));
    }
    s.jobs.set_inline(false);
}

pub(crate) fn new_box_scene(s: &mut State) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.open_new_box();
    s.tick(0.0);
    s.jobs.set_inline(false);
}

/// The demo in the managers shell (docs/design/new-shell), with `box_id` open if given.
pub(crate) fn proposal_scene(s: &mut app::State) {
    managers_scene(s, None);
    s.jobs.set_inline(true);
    s.open_onboarding(features::onboarding::Step::Harness);
    s.run_harness_check("demo", "demo-harness");
    for t in 0..30 {
        s.tick(10.0 + f64::from(t));
    }
    s.start_onboarding();
    for t in 0..8 {
        s.tick(60.0 + f64::from(t) * 5.0);
    }
    let key = s.approvals.rows().find(|r| r.key.id == "demo-onboarding-read").map(|r| r.key.clone());
    if let Some(key) = key {
        s.review_approval_row(key);
        for t in 0..6 {
            s.tick(120.0 + f64::from(t) * 5.0);
        }
        s.answer_approval(false);
        s.close_approvals();
    }
    for t in 0..12 {
        s.tick(160.0 + f64::from(t) * 6.0);
    }
    s.jobs.set_inline(false);
}

pub(crate) fn managers_scene(s: &mut State, box_id: Option<&str>) {
    demo_scene(s);
    s.jobs.set_inline(true);
    if let Some(id) = box_id {
        s.select(app::BoxRef::new("demo", id));
    }
    for _ in 0..8 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

/// Signing a harness in, `reads` poll intervals after it started.
pub(crate) fn signin_scene(s: &mut State, reads: u32) {
    managers_scene(s, None);
    s.jobs.set_inline(true);
    s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.start_sign_in("demo", "demo-unconfigured");
    for i in 1..=reads {
        s.tick(100.0 + 3.5 * f64::from(i));
    }
    s.jobs.set_inline(false);
}

/// Home, ready and full: requests and a box in error, the manager's report, wakes and workers,
/// what changed while the app ran, and two computers.
/// Home with a repository-scoped GitHub request as the newest, so its card has Allow once and
/// Deny; the other requests still wait behind it.
pub(crate) fn home_card_scene(s: &mut State) {
    home_scene(s);
    s.jobs.set_inline(true);
    let others: Vec<_> = s
        .approvals
        .rows()
        .filter(|r| matches!(r.key.kind.as_str(), "trust" | "apiAccess"))
        .map(|r| r.key.clone())
        .collect();
    for key in others {
        s.review_approval(key);
        s.answer_approval(true);
        for _ in 0..4 {
            s.tick(1.0);
        }
        s.approvals.leave_review();
    }
    s.jobs.set_inline(false);
}

pub(crate) fn home_scene(s: &mut State) {
    managers_scene(s, None);
    s.hosts.add(Host::new("lab", "Lab", "discobox://lab", false, Arc::new(DemoClient::new(false))));
    s.jobs.set_inline(true);
    s.connect("lab");
    s.tick(0.0);
    s.tick(0.0);
    // The lab runs plain boxes only, so Home has one manager card.
    if let Some(mut lab) = s.edit_host_inventory("lab") {
        lab.boxes_mut().retain(|b| !features::managers::is_manager(b) && b.parent_sandbox_id.is_none());
    }
    let now = activity::now();
    s.prefs.home_last_viewed_at = Some(now - 20.0 * 60.0);
    s.open_home();
    s.tick(1.0);
    s.tick(1.0);
    // What the app saw change while it ran, oldest first.
    for (ago, text) in [
        (55.0, "Fix flaky retry test deleted"),
        (40.0, "Review API pagination went to stopped"),
        (30.0, "Nudge reviews over 7 days went to done"),
        (12.0, "Report: Weekly triage"),
        (6.0, "Bump provider SDK created"),
        (2.0, "Triage 4 new issues went to working"),
    ] {
        let id = if text.starts_with("Triage") {
            "demo-worker-triage"
        } else if text.starts_with("Nudge") {
            "demo-worker-reviews"
        } else if text.starts_with("Report: ") {
            "demo-manager"
        } else {
            ""
        };
        if id.is_empty() {
            s.push_home_feed_for_test("demo", text, now - ago * 60.0);
        } else {
            s.push_home_feed_box_for_test("demo", id, text, now - ago * 60.0);
        }
    }
    // Earlier in the day, so the manager's bars have a shape.
    for (hours, id, text) in [
        (3.2, "demo-worker-triage", "Triage 4 new issues went to done"),
        (3.5, "demo-manager", "Report: Review queue"),
        (5.1, "demo-worker-triage", "Triage 4 new issues went to working"),
        (5.4, "demo-worker-reviews", "Nudge reviews over 7 days went to working"),
        (5.8, "demo-worker-reviews", "Nudge reviews over 7 days created"),
        (9.0, "demo-worker-triage", "Triage 4 new issues created"),
        (14.0, "demo-manager", "Report: Weekly triage"),
        (20.5, "demo-worker-reviews", "Nudge reviews over 7 days went to done"),
    ] {
        s.push_home_feed_box_for_test("demo", id, text, now - hours * 3_600.0);
    }
    s.jobs.set_inline(false);
}

/// The manager's box read once: its reports and wakes.
pub(crate) fn read_manager_files(s: &mut State) {
    s.jobs.set_inline(true);
    s.tick(1.0);
    s.tick(1.0);
    s.jobs.set_inline(false);
}

pub(crate) fn manager_page_scene(s: &mut State, tab: crate::features::shell::ManagerTab) {
    managers_scene(s, Some("demo-manager"));
    s.set_manager_tab(tab);
    read_manager_files(s);
}

pub(crate) fn demo_box_scene(s: &mut State, box_id: &str) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.select(app::BoxRef::new("demo", box_id));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

/// `demo-api` with another runtime, as the server would report it.
pub(crate) fn box_state_scene(s: &mut State, runtime: &str) {
    demo_box_scene(s, "demo-api");
    s.prefs.discobox_refresh_policy.manual = true;
    let mut host = s.edit_host_inventory("demo").expect("the demo");
    let b = host.boxes_mut().iter_mut().find(|b| b.id == "demo-api").expect("demo-api");
    b.runtime = serde_json::from_str(runtime).expect("a runtime");
}

/// A box on a computer whose boxes open in an editor, with these editors installed.
pub(crate) fn editor_scene(s: &mut State, box_id: &str, installed: &[editor::Editor]) {
    demo_box_scene(s, box_id);
    for mut h in s.hosts.each_edit() {
        *h.client_mut() = Arc::new(DemoClient::new(true).posing_as_computer());
        let host = std::mem::replace(&mut *h, hosts::demo());
        let address = host.address().to_owned();
        let server = editor::Server { address, remote: false, relays: String::new(), direct_only: false };
        *h = host.configured(String::new(), server);
    }
    s.editor.demo_installed(installed);
}

pub(crate) fn extras_scene(s: &mut State) {
    demo_box_scene(s, "demo-ui");
    s.jobs.set_inline(true);
}

pub(crate) fn approval_scene(s: &mut State, id: Option<&str>) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.open_approvals();
    s.tick(0.0);
    let key = s.approvals.rows().find(|item| Some(item.key.id.as_str()) == id).map(|item| item.key.clone());
    if let Some(key) = key {
        s.review_approval(key);
        s.tick(0.0);
    }
    s.jobs.set_inline(false);
}

pub(crate) fn shell_scene(s: &mut State, side_by_side: bool) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.select(app::BoxRef::new("demo", "demo-ui"));
    for _ in 0..3 {
        s.tick(0.0);
    }
    s.open_shell_tab("shell-1");
    s.new_shell(true);
    s.shell_orientation(side_by_side);
    for _ in 0..4 {
        s.tick(1.0);
    }
    s.jobs.set_inline(false);
}

pub(crate) fn files_scene(s: &mut State) {
    demo_scene(s);
    s.jobs.set_inline(true);
    s.select(app::BoxRef::new("demo", "demo-ui"));
    for _ in 0..4 {
        s.tick(0.0);
    }
    s.toggle_files();
    s.tick(0.0);
    s.jobs.set_inline(false);
}

pub(crate) fn file_preview_scene(s: &mut State, name: &str) {
    files_scene(s);
    s.jobs.set_inline(true);
    s.show_file_preview(&format!("/workspace/discobox/{name}"));
    s.tick(0.0);
    s.jobs.set_inline(false);
}

/// A window's headless scenes: a name and what sets the state up.
pub(crate) type Scene<S> = (&'static str, fn(&mut S));
pub(crate) type Scenes<S> = &'static [Scene<S>];

mod home;
mod main_1;
mod main_2;
mod main_3;
mod settings_table;
mod usage;
mod work;

/// Every scene of the main window, in the order `--snap` knows them.
pub(crate) fn main() -> Scenes<State> {
    static ALL: std::sync::OnceLock<&'static [Scene<State>]> = std::sync::OnceLock::new();
    ALL.get_or_init(|| Vec::leak([main_1::SCENES, main_2::SCENES, main_3::SCENES, work::SCENES].concat()))
}

pub(crate) fn settings() -> Scenes<crate::settings::Settings> {
    settings_table::SETTINGS
}

pub(crate) fn harness() -> Scenes<crate::settings::Settings> {
    settings_table::HARNESS
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `.github/scripts/rune_snapshots.py` refuses a window whose scene list names one twice.
    fn unique<S>(window: &str, scenes: Scenes<S>) {
        let mut seen = std::collections::BTreeSet::new();
        for (name, _) in scenes {
            assert!(seen.insert(*name), "{window}: scene {name:?} is registered twice");
        }
    }

    #[test]
    fn no_window_registers_a_scene_twice() {
        unique("main", main());
        unique("settings", settings());
        unique("harness", harness());
    }
}
