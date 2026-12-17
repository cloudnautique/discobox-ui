use super::*;
use crate::features::harness::HarnessAction;

// ---- signing a harness in -------------------------------------------------------------

const UNSET: (&str, &str) = ("demo", "demo-unconfigured");

fn signin_phase(s: &State) -> Option<crate::features::harness::Phase> {
    s.signin().map(|f| f.phase())
}

/// Ticks through `n` poll intervals.
fn wait(s: &mut State, from: f64, n: u32) -> f64 {
    let mut t = from;
    for _ in 0..n {
        t += 3.5;
        s.tick(t);
    }
    t
}

/// Ticks one poll interval at a time until `done` holds, as `app::tests::tick_until` does: the
/// demo answers on worker threads, so a fixed number of ticks can run out first on a slow machine.
fn wait_until(s: &mut State, from: f64, what: &str, done: impl Fn(&State) -> bool) -> f64 {
    let start = std::time::Instant::now();
    let mut t = from;
    while !done(s) {
        assert!(start.elapsed() < std::time::Duration::from_secs(30), "timed out waiting for {what}");
        t += 3.5;
        s.tick(t);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    t
}

fn ready(s: &State) -> bool {
    signin_phase(s) == Some(crate::features::harness::Phase::Ready)
}

fn ended(s: &State) -> bool {
    s.signin().is_none()
}

/// The flow knows the box it made.
fn has_box(s: &State) -> bool {
    s.signin().is_some_and(|f| f.box_id().is_some())
}

fn failed(s: &State) -> bool {
    s.signin().is_some_and(|f| f.error().is_some())
}

/// A sign-in under way: its box runs and its terminal is live.
fn start_sign_in() -> (State, f64) {
    let mut s = harnesses_page();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    let live = |s: &State| {
        let id = s.signin().and_then(|f| f.box_id().clone());
        id.is_some_and(|id| s.selection.live().cloned() == Some(BoxRef::new(UNSET.0, &id)))
    };
    let t = wait_until(&mut s, 100.0, "the sign-in terminal to go live", live);
    (s, t)
}

#[test]
fn sign_in_makes_a_box_on_the_harness_and_opens_its_terminal_live() {
    let (mut s, _) = start_sign_in();
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Signing));
    let id = s.signin().unwrap().box_id().clone().expect("a task");
    let b = s.host("demo").unwrap().find(&id).expect("in the inventory");
    assert_eq!(b.config.harness_config_id.as_deref(), Some("demo-unconfigured"));
    assert!(b.tag(crate::features::harness::SIGNIN_TAG).is_some() && b.title() == "Sign in to Unavailable agent");
    assert_eq!(s.selection.selected().cloned(), Some(BoxRef::new("demo", &id)));
    assert_eq!(s.selection.live().cloned(), Some(BoxRef::new("demo", &id)), "the terminal is live, not a saved screen");
    assert!(s.take_terminal_focus(), "and it has the keyboard, with no click");
    let a11y = scene(s);
    says(&a11y, &["Sign Unavailable agent in", "Cancel", "Sign Unavailable agent in, in the terminal."]);
    never_says(&a11y, &["Save this sign-in"]);
}

/// The sign-in's box is selected, but its page draws no panel: the chord must not dock one for
/// every box opened later.
#[test]
fn toggle_inspector_does_nothing_while_signing_in() {
    let (mut s, _) = start_sign_in();
    assert!(s.on_signin() && s.selection.selected().is_some());
    s.toggle_inspector();
    assert!(!s.prefs.panel_docked);
    s.prefs.panel_docked = true;
    s.toggle_inspector();
    assert!(s.prefs.panel_docked, "nor undock it");
}

#[test]
fn a_pending_change_offers_save_and_saving_signs_the_harness_in_and_removes_the_box() {
    let (mut s, t) = start_sign_in();
    let t = wait_until(&mut s, t, "the change to save", ready);
    let id = s.signin().unwrap().box_id().clone().unwrap();
    let a11y = look(&mut s);
    says(&a11y, &["Save this sign-in", "This saves", "Demo subscription sign-in", "Cancel"]);
    // Nothing has been saved yet.
    assert!(
        s.harness
            .configs("demo")
            .unwrap()
            .configs()
            .as_ref()
            .unwrap()
            .iter()
            .any(|c| c.id == "demo-unconfigured" && c.configured == Some(false))
    );
    apply(&mut s, Action::Harness { action: HarnessAction::SignInSave {} }, None);
    let configured = |s: &State| {
        s.harness
            .configs("demo")
            .and_then(|c| c.configs().as_ref())
            .is_some_and(|c| c.iter().any(|c| c.id == "demo-unconfigured" && c.configured != Some(false)))
    };
    let saved = |s: &State| s.signin().is_none() && s.host("demo").unwrap().find(&id).is_none() && configured(s);
    wait_until(&mut s, t, "the sign-in to be saved and its task removed", saved);
    assert!(s.signin().is_none(), "the flow is over");
    assert!(s.host("demo").unwrap().find(&id).is_none(), "the sign-in task is removed");
    assert_eq!(s.shell.page(), crate::features::shell::Page::Harnesses(crate::features::shell::HarnessTab::Harnesses));
    let config = s
        .harness
        .configs("demo")
        .unwrap()
        .configs()
        .as_ref()
        .unwrap()
        .iter()
        .find(|c| c.id == "demo-unconfigured")
        .unwrap();
    assert_ne!(config.configured, Some(false), "it is set up now");
    let a11y = scene(s);
    says(&a11y, &["Unavailable agent is signed in."]);
}

/// The demo's Review agent starts with an expired saved login; signing it in again and saving
/// must leave its card reading signed in, not the old expiry.
#[test]
fn signing_an_expired_harness_in_again_refreshes_its_card() {
    let mut s = harnesses_page();
    says(&look(&mut s), &["Saved login \u{b7} expired"]);
    apply(
        &mut s,
        Action::Harness { action: HarnessAction::SignIn { host: "demo".into(), id: "demo-review".into() } },
        None,
    );
    let t = wait_until(&mut s, 100.0, "the change to save", ready);
    apply(&mut s, Action::Harness { action: HarnessAction::SignInSave {} }, None);
    wait_until(&mut s, t, "the sign-in to be saved", ended);
    assert!(s.signin().is_none());
    let a11y = look(&mut s);
    never_says(&a11y, &["Saved login \u{b7} expired"]);
    says(&a11y, &["Review agent is signed in."]);
}

/// Onboarding step 1: an unsigned harness has Sign X in, which starts the sign-in; once it is
/// saved the harness reads signed in and Run the check unlocks.
#[test]
fn onboarding_signs_the_harness_in_and_then_unlocks_the_check() {
    let mut s = harness_step();
    s.choose_onboarding_harness("demo", "demo-unconfigured");
    let a11y = look(&mut s);
    says(&a11y, &["Sign Unavailable agent in", "Run the check"]);
    let before = crate::ui::psycho::onboarding::harness_step(&s, false);
    assert!(!before.signed_in, "not signed in yet");
    apply(
        &mut s,
        Action::Harness { action: HarnessAction::SignIn { host: "demo".into(), id: "demo-unconfigured".into() } },
        None,
    );
    let t = wait_until(&mut s, 100.0, "the change to save", ready);
    apply(&mut s, Action::Harness { action: HarnessAction::SignInSave {} }, None);
    // Saving ends the flow, then the harness is read again.
    let reread = |s: &State| {
        let step = crate::ui::psycho::onboarding::harness_step(s, false);
        ended(s) && step.signed_in && step.sign_in != "Sign-in unknown"
    };
    wait_until(&mut s, t, "the sign-in to be saved and the harness read again", reread);
    assert!(s.signin().is_none());
    assert_eq!(
        s.shell.page(),
        crate::features::shell::Page::Onboarding(crate::features::onboarding::Step::Harness),
        "back on step 1"
    );
    let model = crate::ui::psycho::onboarding::harness_step(&s, false);
    assert!(model.signed_in, "signed in: {}", model.sign_in);
    assert_eq!(model.sign_in, "Signed in (saved login)");
    // The sign-in button is gone and the check is the next thing.
    says(&look(&mut s), &["Signed in (saved login)", "Run the check"]);
}

#[test]
fn the_card_says_sign_in_and_goes_back_to_one_under_way() {
    let mut s = harnesses_page();
    let a11y = look(&mut s);
    // Not set up: its button starts the sign-in.
    says(&a11y, &["Set up"]);
    apply(
        &mut s,
        Action::Harness { action: HarnessAction::SignIn { host: "demo".into(), id: "demo-unconfigured".into() } },
        None,
    );
    let t = wait_until(&mut s, 100.0, "the sign-in task", has_box);
    // Another sign-in doesn't start beside it.
    apply(
        &mut s,
        Action::Harness { action: HarnessAction::SignIn { host: "demo".into(), id: "demo-review".into() } },
        None,
    );
    assert_eq!(s.signin().unwrap().harness(), "demo-unconfigured");
    apply(&mut s, Action::Harness { action: HarnessAction::SignInCancel {} }, None);
    wait_until(&mut s, t, "the sign-in to be cancelled", ended);
    assert!(s.signin().is_none());
}

/// Draws the state and hands it back, so a flow can go on after looking.
fn look(s: &mut State) -> String {
    let taken = std::mem::replace(s, State::new(Vec::new(), Prefs::default()));
    let mut rt = Runtime::new(taken, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    if let Some(error) = rt.state.psycho.script.error() {
        panic!("script error: {error}");
    }
    let a11y = rt.a11y_json();
    *s = rt.state;
    a11y
}

#[test]
fn cancel_discards_and_removes_the_box_and_saves_nothing() {
    let (mut s, t) = start_sign_in();
    let id = s.signin().unwrap().box_id().clone().unwrap();
    apply(&mut s, Action::Harness { action: HarnessAction::SignInCancel {} }, None);
    wait_until(&mut s, t, "the sign-in to be cancelled", ended);
    assert!(s.signin().is_none());
    assert!(s.host("demo").unwrap().find(&id).is_none(), "the task is gone");
    assert!(
        s.harness
            .configs("demo")
            .unwrap()
            .configs()
            .as_ref()
            .unwrap()
            .iter()
            .any(|c| c.id == "demo-unconfigured" && c.configured == Some(false)),
        "still not set up"
    );
    says(&scene(s), &["Sign-in to Unavailable agent cancelled. Nothing was saved."]);
}

#[test]
fn a_failed_start_says_why_and_try_again_makes_the_box() {
    let mut s = harnesses_page();
    let server = std::sync::Arc::new(Server {
        extra: Vec::new(),
        demo: crate::client::DemoClient::new(true),
        asked: Default::default(),
        fail_meta: false.into(),
        demo_ui_is: None,
        fail_once: std::sync::Mutex::new(vec![crate::client::Operation::CreateBox]),
    });
    *s.hosts[0].client_mut() = server.clone();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    let t = wait_until(&mut s, 100.0, "the start to fail", failed);
    let a11y = look(&mut s);
    says(&a11y, &["Couldn’t start the sign-in. HTTP 500: the pool is busy.", "Try again", "Cancel"]);
    apply(&mut s, Action::Harness { action: HarnessAction::SignInRetry {} }, None);
    wait_until(&mut s, t, "the sign-in task", has_box);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Signing));
    let creates =
        server.asked.lock().unwrap().iter().filter(|r| r.operation == crate::client::Operation::CreateBox).count();
    assert_eq!(creates, 2);
}

#[test]
fn a_failed_save_keeps_the_sign_in_and_try_again_saves_it() {
    let mut s = harnesses_page();
    let server = std::sync::Arc::new(Server {
        extra: Vec::new(),
        demo: crate::client::DemoClient::new(true),
        asked: Default::default(),
        fail_meta: false.into(),
        demo_ui_is: None,
        fail_once: std::sync::Mutex::new(vec![crate::client::Operation::SaveHarnessChanges]),
    });
    *s.hosts[0].client_mut() = server.clone();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    let mut t = wait_until(&mut s, 100.0, "the change to save", ready);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Ready));
    apply(&mut s, Action::Harness { action: HarnessAction::SignInSave {} }, None);
    t = wait_until(&mut s, t, "the save to fail", failed);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Ready), "still there to save");
    let a11y = look(&mut s);
    says(&a11y, &["Couldn’t save the sign-in. HTTP 500: the pool is busy.", "Try again"]);
    apply(&mut s, Action::Harness { action: HarnessAction::SignInRetry {} }, None);
    wait_until(&mut s, t, "the sign-in to be saved", ended);
    assert!(s.signin().is_none(), "saved and removed");
    let saves = server
        .asked
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r.operation == crate::client::Operation::SaveHarnessChanges)
        .count();
    assert_eq!(saves, 2);
}

/// Saving a sign-in begins only once the computer can be asked: with it gone the flow stays
/// where it can be retried or cancelled, instead of waiting in Saving for good.
#[test]
fn a_save_with_the_computer_gone_does_not_stick_in_saving() {
    let (mut s, t) = start_sign_in();
    wait_until(&mut s, t, "the change to save", ready);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Ready));
    *s.hosts[0].project_id_mut() = None;
    apply(&mut s, Action::Harness { action: HarnessAction::SignInSave {} }, None);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Ready), "not Saving");
    assert!(s.signin().unwrap().error().as_ref().is_some_and(|(_, m)| m.contains("isn’t connected")));
    apply(&mut s, Action::Harness { action: HarnessAction::SignInCancel {} }, None);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Removing), "Cancel is still accepted");
}

/// A read that was in flight when *Save this sign-in* was pressed, answered late (from this
/// connection or the one before a reconnect), must not reopen the save that is under way.
#[test]
fn a_late_read_never_reopens_a_save_under_way() {
    let (mut s, mut t) = start_sign_in();
    t = wait_until(&mut s, t, "the change to save", ready);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Ready));
    let (host, run) = (s.hosts[0].id().to_owned(), s.signin().unwrap().run());
    let (generation, old_op) = (s.hosts[0].generation(), s.signin().unwrap().op());
    let pending = s.signin().unwrap().preview().clone().unwrap();
    apply(&mut s, Action::Harness { action: HarnessAction::SignInSave {} }, None);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Saving));
    for gen_ in [generation, generation.wrapping_sub(1)] {
        s.apply(
            crate::app::Msg::from(crate::features::harness::HarnessMsg::SignIn(Box::new(
                crate::features::harness::SignInUpdate::Changes {
                    host: host.clone(),
                    generation: gen_,
                    run,
                    op: old_op,
                    result: Ok(pending.clone()),
                },
            ))),
            t,
        );
        assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Saving), "the save is still under way");
    }
}

/// The page lists every file path and each credential's hosts and type before anything is saved;
/// what the box wrote is cleaned and cut short.
#[test]
fn the_sign_in_lists_every_file_and_each_credentials_hosts_and_type() {
    let (mut s, mut t) = start_sign_in();
    t = wait_until(&mut s, t, "the change to save", ready);
    assert_eq!(signin_phase(&s), Some(crate::features::harness::Phase::Ready));
    let _ = t;
    let files: Vec<_> = (0..25).map(|i| serde_json::json!({"path": format!("~/.config/agent/f{i}.json")})).collect();
    let preview = serde_json::json!({"state":"pending","candidateId":"c","files":files,
        "credentials":[{"account":format!("\u{202E}Evil\u{7}{}", "x".repeat(200)),"type":"oauth",
            "hosts":["api.agent.example","other.example"]},
            {"envName":"TOKEN","type":"token","routes":[{"hosts":["svc.example"]}]},
            {"envName":"BARE","type":"token"}]});
    s.harness.signin_mut().unwrap().set_preview(Some(("fp".into(), preview)));
    let lines = s.signin().unwrap().summary();
    assert_eq!(lines.len(), 3 + 25, "{lines:?}");
    assert!(
        lines[0].contains("type oauth") && lines[0].contains("for api.agent.example, other.example"),
        "{}",
        lines[0]
    );
    assert!(
        lines[0].chars().count() < 160 && !lines[0].chars().any(|c| c.is_control() || c == '\u{202E}'),
        "{}",
        lines[0]
    );
    assert!(lines[1].contains("type token") && lines[1].contains("for svc.example"), "{}", lines[1]);
    assert!(lines[2].contains("hosts not stated"), "{}", lines[2]);
    assert!(
        lines[3].contains("File ~/.config/agent/f0.json") && lines[27].contains("f24.json"),
        "every path is listed"
    );
}

/// An answer lost to a reconnect keeps the sign-in box it was about: no second box is made.
#[test]
fn a_reconnect_keeps_the_sign_in_box_and_try_again_does_not_make_a_second() {
    let (mut s, t) = start_sign_in();
    let id = s.signin().unwrap().box_id().clone().unwrap();
    let (host, run) = (s.hosts[0].id().to_owned(), s.signin().unwrap().run());
    let old = s.hosts[0].generation();
    *s.hosts[0].generation_mut() += 1;
    s.apply(
        crate::app::Msg::from(crate::features::harness::HarnessMsg::SignIn(Box::new(
            crate::features::harness::SignInUpdate::Changes {
                host: host.clone(),
                generation: old,
                run,
                op: s.signin().unwrap().op(),
                result: Err(crate::client::ClientError::new("gone")),
            },
        ))),
        t,
    );
    assert_eq!(s.signin().unwrap().box_id().as_deref(), Some(id.as_str()), "the task is still ours");
    // The answer to making a box was lost: try again finds it rather than making another.
    s.harness.signin_mut().unwrap().lose_the_box();
    let before = s.host("demo").unwrap().boxes().len();
    apply(&mut s, Action::Harness { action: HarnessAction::SignInRetry {} }, None);
    wait_until(&mut s, t, "the sign-in task", has_box);
    assert_eq!(s.signin().unwrap().box_id().as_deref(), Some(id.as_str()), "the same task is used");
    assert_eq!(s.host("demo").unwrap().boxes().len(), before, "and none was made");
}

/// A sign-in box another desktop made (live, tagged `signin`, same name) is never adopted by a
/// retry, and Cancel or Save never archives or purges a box this desktop didn't record making.
#[test]
fn another_desktops_sign_in_box_is_neither_adopted_nor_removed() {
    let (mut s, t) = start_sign_in();
    let id = s.signin().unwrap().box_id().clone().unwrap();
    let address = s.host("demo").unwrap().server_key();
    // To this desktop, the box is now someone else's.
    s.ledger.forget(&address, &id);
    s.harness.signin_mut().unwrap().lose_the_box();
    apply(&mut s, Action::Harness { action: HarnessAction::SignInRetry {} }, None);
    let t = wait_until(&mut s, t, "the sign-in task", has_box);
    let mine = s.signin().unwrap().box_id().clone().expect("it made its own");
    assert_ne!(mine, id, "the other desktop's task was not adopted");
    assert!(s.ledger.has(&address, &mine, crate::ledger::Purpose::Signin));
    // Pointed at a box that isn't recorded, Cancel leaves it alone.
    s.ledger.forget(&address, &mine);
    apply(&mut s, Action::Harness { action: HarnessAction::SignInCancel {} }, None);
    // Cancel ends the flow at once; the computer's list is read again after.
    let listed = |s: &State| ended(s) && [&id, &mine].iter().all(|b| s.host("demo").unwrap().find(b).is_some());
    wait_until(&mut s, t, "the sign-in to be cancelled and both tasks listed", listed);
    assert!(s.signin().is_none());
    for b in [&id, &mine] {
        let found = s.host("demo").unwrap().find(b);
        assert!(found.is_some_and(|b| !b.is_archived() && !b.is_deleted()), "{b} is untouched");
    }
    let note = s.notice.as_ref().map(|n| n.0.clone()).unwrap_or_default();
    assert!(note.contains("left alone"), "{note}");
}

/// Rule 1: a box the server made for a sign-in is recorded even when the answer comes back over a
/// connection that has since been replaced, so the flow keeps it and Try again makes no second one.
#[test]
fn a_sign_in_box_made_across_a_reconnect_is_recorded_and_kept() {
    let mut s = harnesses_page();
    let before = s.host("demo").unwrap().boxes().len();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    // The answer is still on its way when the computer reconnects.
    *s.hosts[0].generation_mut() += 1;
    let t = wait_until(&mut s, 100.0, "the sign-in task", has_box);
    let id = s.signin().unwrap().box_id().clone().expect("the task it made is the flow's");
    let address = s.host("demo").unwrap().server_key();
    assert!(s.ledger.has(&address, &id, crate::ledger::Purpose::Signin), "recorded as this desktop's");
    assert_eq!(s.host("demo").unwrap().boxes().len(), before + 1, "and listed");
    let _ = t;
}

/// The person left before the box came back, over a new connection: it is removed, and once it
/// is gone it leaves the ledger too.
#[test]
fn an_orphaned_sign_in_box_is_removed_and_leaves_the_ledger() {
    let mut s = harnesses_page();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    apply(&mut s, Action::Harness { action: HarnessAction::SignInCancel {} }, None);
    *s.hosts[0].generation_mut() += 1;
    wait(&mut s, 100.0, 6);
    let address = s.host("demo").unwrap().server_key();
    // Ask the server itself: the listing the app holds never saw a box whose answer was late.
    let (client, project) = {
        let h = s.host("demo").unwrap();
        (h.transport().clone(), h.project_id().map(str::to_owned).unwrap())
    };
    let body =
        client.perform(&crate::client::Request::new(crate::client::Operation::Sandboxes).project(&project)).unwrap();
    let all: crate::model::SandboxList = crate::client::decode(crate::client::Operation::Sandboxes, &body).unwrap();
    let left: Vec<_> = all
        .sandboxes
        .iter()
        .filter(|b| b.tag(crate::features::harness::SIGNIN_TAG).is_some() && !b.is_archived() && !b.is_deleted())
        .map(|b| b.id.clone())
        .collect();
    assert!(left.is_empty(), "the orphan was removed, not leaked: {left:?}");
    let held = s.ledger.ids(&address, crate::ledger::Purpose::Signin);
    assert!(held.is_empty(), "and nothing of it is left in the ledger: {held:?}");
}

/// Try again after a lost answer never adopts the unfinished sign-in box an earlier flow left on
/// this computer (live, tagged, recorded, same name), so Cancel never purges it (cx:t5).
#[test]
fn an_earlier_unfinished_sign_in_box_is_neither_adopted_by_try_again_nor_purged_by_cancel() {
    let (mut s, t) = start_sign_in();
    let left = s.signin().unwrap().box_id().clone().unwrap();
    let address = s.host("demo").unwrap().server_key();
    // That flow ended without removing its box (the app quit); a new one begins.
    s.harness.abandon_signin();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    let t = wait_until(&mut s, t, "the new sign-in task", has_box);
    let mine = s.signin().unwrap().box_id().clone().expect("it made its own");
    assert_ne!(mine, left);
    // Its own answer is lost; Try again must not take the earlier flow's box instead.
    s.harness.signin_mut().unwrap().lose_the_box();
    s.ledger.forget(&address, &mine);
    apply(&mut s, Action::Harness { action: HarnessAction::SignInRetry {} }, None);
    let t = wait_until(&mut s, t, "the sign-in task", has_box);
    let now = s.signin().unwrap().box_id().clone().expect("a task");
    assert_ne!(now, left, "the earlier flow's task was not adopted");
    apply(&mut s, Action::Harness { action: HarnessAction::SignInCancel {} }, None);
    wait_until(&mut s, t, "the sign-in to be cancelled", ended);
    assert!(s.host("demo").unwrap().find(&left).is_some_and(|b| !b.is_archived()), "and Cancel left it alone");
}

/// cx2:t89: the sign-in page is drawn again when its terminal loads or connects, whatever the
/// phase: the model carries what the Rust-drawn slot would show, as the onboarding step's does.
#[test]
fn the_sign_in_page_is_drawn_again_when_its_terminal_arrives() {
    use crate::ui::psycho::signin;
    let mut s = harnesses_page();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    let mut t = 100.0;
    let mut seen = Vec::new();
    for _ in 0..4 {
        t = wait(&mut s, t, 1);
        if signin_phase(&s) == Some(crate::features::harness::Phase::Signing) {
            let m = signin::model(&s, false);
            seen.push((m.phase.clone(), m.terminal));
        }
    }
    let keys: std::collections::BTreeSet<_> = seen.iter().map(|(_, k)| *k).collect();
    assert!(seen.len() >= 2, "{seen:?}");
    assert!(keys.len() >= 2, "the phase stayed Signing while the terminal arrived: {seen:?}");
}

/// cx3:t15. One warm Runtime, drawn again as the terminal arrives: a slot that stayed on the
/// first frame's "Loading the terminal…" would pass the model test above and fail here.
#[test]
fn the_sign_in_terminal_replaces_its_loading_text_in_the_same_runtime() {
    let mut s = harnesses_page();
    apply(&mut s, Action::Harness { action: HarnessAction::SignIn { host: UNSET.0.into(), id: UNSET.1.into() } }, None);
    let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
    let mut frames = Vec::new();
    let mut t = 100.0;
    for i in 0..6 {
        t += 3.5;
        rt.state.tick(t);
        rt.invalidate();
        rt.frame(f64::from(i) * 0.3);
        rt.frame(f64::from(i) * 0.3 + 0.25);
        if let Some(error) = rt.state.psycho.script.error() {
            panic!("script error: {error}");
        }
        let phase = signin_phase(&rt.state);
        let a11y = rt.a11y_json();
        frames.push((phase, a11y.contains("Loading the terminal"), a11y.contains('❯')));
    }
    let signing: Vec<(bool, bool)> = frames
        .iter()
        .filter(|(p, ..)| *p == Some(crate::features::harness::Phase::Signing))
        .map(|(_, loading, prompt)| (*loading, *prompt))
        .collect();
    assert!(signing.len() >= 2, "{frames:?}");
    assert!(signing[0].0 && !signing[0].1, "the first frame has nothing to show yet: {frames:?}");
    let last = signing.last().unwrap();
    assert!(!last.0 && last.1, "the login prompt itself replaced the loading text: {frames:?}");
}
