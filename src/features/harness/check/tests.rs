use super::*;
use crate::app::Host;
use crate::app::State;
use crate::client::{Client, ClientError, DemoClient, Operation, Request, decode};
use crate::model::Sandbox;
use crate::prefs::Prefs;
use crate::scenes::fixtures::advance;
use std::sync::{Arc, Mutex};

/// The demo, with one operation made to go wrong and a record of what was asked.
struct Wrapped {
    inner: DemoClient,
    break_it: Mutex<Option<Operation>>,
    quiet: Mutex<Option<&'static str>>,
    asked: Mutex<Vec<(Operation, Option<String>)>>,
}

impl Client for Wrapped {
    fn perform(&self, request: &Request) -> Result<Vec<u8>> {
        self.asked.lock().unwrap().push((request.operation, request.action.clone()));
        if *self.break_it.lock().unwrap() == Some(request.operation) {
            return Err(ClientError::new("Nothing answered."));
        }
        let body = self.inner.perform(request)?;
        let quiet = *self.quiet.lock().unwrap();
        match (request.operation, quiet) {
            // The screen echoes something that is no credential to the redactor's eyes.
            (Operation::Screen, Some("echo")) => {
                let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                screen["lines"] =
                    serde_json::json!([format!("❯ {HELLO}"), "● hunter2-correct-horse is the password".to_owned()]);
                Ok(serde_json::to_vec(&screen).unwrap())
            }
            // The harness shows the prompt and never answers.
            (Operation::Screen, Some("silent")) => {
                let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                screen["lines"] = serde_json::json!([format!("❯ {HELLO}")]);
                Ok(serde_json::to_vec(&screen).unwrap())
            }
            // The harness shows the prompt and only its own chrome after it.
            (Operation::Screen, Some("chrome")) => {
                let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                screen["lines"] = serde_json::json!([
                    format!("❯ {HELLO}"),
                    "╭────────────────╮",
                    "│ >              │",
                    "╰────────────────╯",
                    "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt"
                ]);
                Ok(serde_json::to_vec(&screen).unwrap())
            }
            // The harness never shows it.
            (Operation::Screen, Some("blank")) => {
                let mut screen: serde_json::Value = serde_json::from_slice(&body).unwrap();
                screen["lines"] = serde_json::json!(["Loading…"]);
                Ok(serde_json::to_vec(&screen).unwrap())
            }
            // The box fails to start.
            (Operation::Sandbox, Some("failed"))
                if !self.asked.lock().unwrap().iter().any(|(_, a)| a.as_deref() == Some("archive")) =>
            {
                let mut b: serde_json::Value = serde_json::from_slice(&body).unwrap();
                b["runtime"] = serde_json::json!({"state":"failed"});
                Ok(serde_json::to_vec(&b).unwrap())
            }
            _ => Ok(body),
        }
    }
}

fn state() -> (State, Arc<Wrapped>) {
    let client = Arc::new(Wrapped {
        inner: DemoClient::new(true),
        break_it: Mutex::new(None),
        quiet: Mutex::new(None),
        asked: Mutex::default(),
    });
    let host = Host::new("demo", "Demo computer", "demo://", true, client.clone());
    let mut s = State::new(vec![host], Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    advance(&mut s, 0.0, 1.0, 4);
    (s, client)
}

fn run(s: &mut State) {
    s.run_harness_check("demo", "demo-harness");
    for t in 0..20 {
        s.tick(10.0 + f64::from(t));
    }
}

fn leftovers(s: &State) -> usize {
    let body = s.hosts[0].transport().perform(&Request::new(Operation::Sandboxes).project("demo")).unwrap();
    decode::<crate::model::SandboxList>(Operation::Sandboxes, &body)
        .unwrap()
        .sandboxes
        .iter()
        .filter(|b| b.id.starts_with("demo-new-"))
        .count()
}

#[test]
fn the_check_walks_its_four_steps_and_leaves_no_box() {
    let (mut s, _) = state();
    s.run_harness_check("demo", "demo-harness");
    assert_eq!(s.harness_check("demo", "demo-harness").unwrap().now(), Some(0), "it starts at the first step");
    run(&mut s);
    let check = s.harness_check("demo", "demo-harness").unwrap();
    assert_eq!(check.outcome, Outcome::Passed);
    assert_eq!(check.seen.len(), 4);
    assert_eq!(
        check.seen[3], "Hello! Ready for your next message.",
        "the answer is the agent’s own line, not its status line"
    );
    assert!(check.cleanup.is_none());
    assert_eq!(leftovers(&s), 0, "the check task is archived and purged");
}

#[test]
fn each_step_can_fail_and_the_box_is_still_removed() {
    // A harness that never shows the hello or never answers fails when its step runs out.
    let _short = super::steps::short_wait();
    for (step, break_it, quiet) in [
        (0, Some(Operation::CreateBox), None),
        (1, None, Some("failed")),
        (2, None, Some("blank")),
        (3, None, Some("silent")),
    ] {
        let (mut s, client) = state();
        *client.break_it.lock().unwrap() = break_it;
        *client.quiet.lock().unwrap() = quiet;
        run(&mut s);
        let check = s.harness_check("demo", "demo-harness").unwrap();
        assert_eq!(check.outcome, Outcome::Failed, "step {step}");
        assert_eq!(check.failure.as_ref().map(|f| f.0), Some(step), "it stops at step {step}");
        assert_eq!(check.seen.len(), step, "the steps before it passed");
        assert_eq!(leftovers(&s), 0, "step {step} leaves no task");
    }
}

#[test]
fn one_check_runs_per_harness_at_a_time() {
    let (mut s, client) = state();
    s.run_harness_check("demo", "demo-harness");
    s.run_harness_check("demo", "demo-harness");
    let boxes =
        |client: &Wrapped| client.asked.lock().unwrap().iter().filter(|(op, _)| *op == Operation::CreateBox).count();
    assert_eq!(boxes(&client), 1);
    run(&mut s);
    s.run_harness_check("demo", "demo-harness");
    assert_eq!(boxes(&client), 2, "once it has finished it can run again");
    // Not set up: no box.
    s.run_harness_check("demo", "demo-unconfigured");
    assert_eq!(boxes(&client), 2);
}

#[test]
fn a_stale_step_is_dropped_but_its_box_is_still_removed() {
    let (mut s, client) = state();
    s.run_harness_check("demo", "demo-harness");
    let generation = s.hosts[0].generation();
    // The connection moved on before the first step answered.
    s.harness.checks = Checks::default();
    *s.hosts[0].generation_mut() = generation + 1;
    for t in 0..20 {
        s.tick(10.0 + f64::from(t));
    }
    assert!(s.harness_check("demo", "demo-harness").is_none());
    let asked = client.asked.lock().unwrap();
    assert!(asked.iter().any(|(op, action)| *op == Operation::BoxAction && action.as_deref() == Some("purge")));
}

/// The production path: the computer disconnects (its generation moves, its project stays)
/// while a step is in flight. The old answer starts nothing new, its box still goes, and the
/// harness isn't left on Running: after a reconnect it can be checked again.
#[test]
fn a_check_does_not_carry_on_after_its_computer_disconnects() {
    let (mut s, client) = state();
    s.run_harness_check("demo", "demo-harness");
    let asked = |client: &Wrapped| client.asked.lock().unwrap().len();
    let before = asked(&client);
    s.disconnect("demo");
    for t in 0..20 {
        s.tick(10.0 + f64::from(t));
    }
    let after: Vec<_> = client.asked.lock().unwrap()[before..].iter().map(|(op, a)| (*op, a.clone())).collect();
    assert!(
        after.iter().all(|(op, _)| matches!(op, Operation::Sandbox | Operation::BoxAction)),
        "nothing but the task's removal is asked once disconnected: {after:?}"
    );
    assert!(after.iter().any(|(_, a)| a.as_deref() == Some("purge")), "the task it made still goes: {after:?}");
    assert!(s.harness_check("demo", "demo-harness").is_none(), "not left on Running");

    // Reconnected, it runs again.
    s.connect("demo");
    for t in 0..8 {
        s.tick(40.0 + f64::from(t));
    }
    let creates =
        |client: &Wrapped| client.asked.lock().unwrap().iter().filter(|(op, _)| *op == Operation::CreateBox).count();
    let made = creates(&client);
    s.run_harness_check("demo", "demo-harness");
    assert_eq!(creates(&client), made + 1, "a new check starts");
}

/// What the harness shows (or echoes) is the person's, and the log is made to be shared: the
/// check's lines record that a step passed or why not, never the screen's words.
#[test]
fn the_check_log_never_holds_what_the_screen_said() {
    let (mut s, client) = state();
    *client.quiet.lock().unwrap() = Some("echo");
    run(&mut s);
    let log = crate::diag::lines().join("\n");
    assert!(log.contains("step 3"), "the check did log: {log}");
    assert!(!log.contains("hunter2"), "a screen's words reach the log: {log}");
    assert!(!log.contains("password"), "{log}");
}

#[test]
fn onboarding_makes_its_box_on_a_connected_computer_once_the_check_passed() {
    let (mut s, client) = state();
    run(&mut s);
    assert_eq!(s.harness_check("demo", "demo-harness").unwrap().outcome, Outcome::Passed);
    let creates =
        |client: &Wrapped| client.asked.lock().unwrap().iter().filter(|(op, _)| *op == Operation::CreateBox).count();
    let before = creates(&client);
    s.start_onboarding();
    for t in 0..4 {
        s.tick(50.0 + f64::from(t));
    }
    assert!(s.onboarding.agent().is_some(), "the task was made: {:?}", s.onboarding.error());
    assert!(s.onboarding.error().is_none());
    assert_eq!(creates(&client), before + 1, "one task was asked for");
}

fn lines(screen: &[&str]) -> Vec<String> {
    screen.iter().map(|l| (*l).to_owned()).collect()
}

/// The failure the desktop showed: the harness's status line was read as its answer.
#[test]
fn a_status_line_and_an_empty_prompt_box_are_no_answer() {
    let waiting = lines(&[
        "❯ Say hello in one short sentence.",
        "",
        "✻ Pondering… (3s · esc to interrupt)",
        "╭──────────────────────────────╮",
        "│ >                            │",
        "╰──────────────────────────────╯",
        "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
    ]);
    assert_eq!(reply(&waiting), None, "a harness that started but hasn't answered is no pass");
    let answered = lines(&[
        "> Say hello in one short sentence.",
        "",
        "● Hello! Good to meet you.",
        "",
        "╭──────────────────────────────╮",
        "│ >                            │",
        "╰──────────────────────────────╯",
        "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt",
    ]);
    assert_eq!(reply(&answered).as_deref(), Some("Hello! Good to meet you."));
}

/// The false pass the desktop showed: Claude Code's working spinner was read as the answer.
#[test]
fn a_working_spinner_is_no_answer_and_a_pass_waits_for_the_agent_to_finish() {
    let spinner = lines(&["❯ Say hello in one short sentence.", "", "✶ Swirling…", "", "╭────╮", "│ >  │", "╰────╯"]);
    assert_eq!(reply(&spinner), None, "a spinner alone");
    let status =
        lines(&["❯ Say hello in one short sentence.", "", "  ⏵⏵ auto mode on (shift+tab to cycle) · esc to interrupt"]);
    assert_eq!(reply(&status), None, "a status line alone");
    // An answer that is still streaming, with the spinner below it, is not finished.
    let streaming = lines(&["❯ Say hello in one short sentence.", "● Hello! Good", "✽ Cogitating…"]);
    assert_eq!(reply(&streaming), None, "still working");
    let one_word = lines(&["❯ Say hello in one short sentence.", "● Hello", "", "╭────╮", "│ >  │", "╰────╯"]);
    assert_eq!(reply(&one_word), None, "not a sentence");
    let done = lines(&[
        "❯ Say hello in one short sentence.",
        "",
        "✶ Swirling…",
        "● Hello! Nice to meet you.",
        "",
        "╭────╮",
        "│ >  │",
        "╰────╯",
    ]);
    assert_eq!(reply(&done), None, "a spinner still on screen means it hasn't finished");
    let finished =
        lines(&["❯ Say hello in one short sentence.", "● Hello! Nice to meet you.", "╭────╮", "│ >  │", "╰────╯"]);
    assert_eq!(reply(&finished).as_deref(), Some("Hello! Nice to meet you."));
}

#[test]
fn the_log_says_why_there_was_no_answer() {
    assert_eq!(why_no_reply(&lines(&["Loading…"])), "the hello isn't on screen");
    let spinner = lines(&["> Say hello in one short sentence.", "✶ Swirling…"]);
    assert!(why_no_reply(&spinner).contains("spinner"));
    let bare = lines(&["> Say hello in one short sentence.", "╭──╮"]);
    assert!(why_no_reply(&bare).contains("no finished sentence"));
}

#[test]
fn replies_are_found_in_other_harnesses_and_tool_calls_are_not_replies() {
    let codex = lines(&[
        "› Say hello in one short sentence.",
        "",
        "• Hello there!",
        "",
        "  ? for shortcuts   98% context left",
    ]);
    assert_eq!(reply(&codex).as_deref(), Some("Hello there!"));
    let tools = lines(&["> Say hello in one short sentence.", "● Bash(ls -la)", "● Hello!"]);
    assert_eq!(reply(&tools).as_deref(), Some("Hello!"));
    let plain = lines(&["Say hello in one short sentence.", "Hello, nice to meet you."]);
    assert_eq!(reply(&plain).as_deref(), Some("Hello, nice to meet you."));
    assert_eq!(reply(&lines(&["Loading…"])), None, "no hello on screen yet");
}

#[test]
fn a_check_that_only_shows_chrome_fails_at_its_last_step() {
    // Chrome is no answer, so the last step runs out.
    let _short = super::steps::short_wait();
    let (mut s, client) = state();
    *client.quiet.lock().unwrap() = Some("chrome");
    run(&mut s);
    let check = s.harness_check("demo", "demo-harness").unwrap();
    assert_eq!(check.outcome, Outcome::Failed);
    assert_eq!(check.failure.as_ref().map(|f| f.0), Some(3));
    assert_eq!(leftovers(&s), 0);
}

/// The server refuses a purge while a box is still archiving; the demo now does too, so the
/// check has to wait for archived instead of asking the moment it archived.
#[test]
fn the_check_box_is_purged_only_after_it_has_finished_archiving() {
    let (mut s, client) = state();
    run(&mut s);
    assert_eq!(s.harness_check("demo", "demo-harness").unwrap().outcome, Outcome::Passed);
    assert!(
        s.harness_check("demo", "demo-harness").unwrap().cleanup.is_none(),
        "{:?}",
        s.harness_check("demo", "demo-harness")
    );
    assert_eq!(leftovers(&s), 0);
    let asked = client.asked.lock().unwrap();
    let purge = asked.iter().position(|(_, a)| a.as_deref() == Some("purge")).expect("purged");
    let archive = asked.iter().position(|(_, a)| a.as_deref() == Some("archive")).expect("archived");
    assert!(archive < purge);
}

#[test]
fn only_check_boxes_proven_to_be_over_are_purged_when_a_computer_connects() {
    let (mut s, client) = state();
    let make = |name: &str, tags: Option<(&str, &str)>| {
        let mut create = Request::new(Operation::CreateBox).project("demo");
        create.harness_id = Some("demo-harness".into());
        let body = client.perform(&create).unwrap();
        let id = decode::<Sandbox>(Operation::CreateBox, &body).unwrap().id;
        let mut meta = Request::new(Operation::BoxAction).project("demo").sandbox(&id).action("meta");
        meta.name = Some(name.to_owned());
        meta.tags = Some(tags.map(|(k, v)| BTreeMap::from([(k.to_owned(), v.to_owned())])).unwrap_or_default());
        client.perform(&meta).unwrap();
        id
    };
    let now = chrono::Utc::now().timestamp();
    let long_ago = tag_value(now - EXPIRES_AFTER - 60);
    let expired = make("whatever", Some((TAG, &long_ago)));
    // A box the tag says is over, but this desktop never recorded making (an earlier build's, or
    // forged by anyone who copied the desktop's id): never purged on the tag alone.
    let old_build = make("whatever", Some((TAG, &long_ago)));
    let address = s.hosts[0].server_key();
    s.ledger.record(&address, &expired, crate::ledger::Purpose::Check);
    // Another desktop's check is never purged here, however old it is.
    let other_desktop = make("whatever", Some((TAG, &format!("dsomeoneelse:{}", now - EXPIRES_AFTER * 10))));
    let running_elsewhere = make("whatever", Some((TAG, &tag_value(now - 30))));
    // A name proves nothing (review #1), and neither does a tag with no start time.
    let named = make(BOX_NAME, None);
    let tag_only = make("someone's", Some((TAG, "")));
    let mine = make("My own task", None);
    // A sign-in box left by an earlier session is listed, never purged.
    let signin = make("Sign in to Demo", Some((super::super::signin::TAG, "")));
    s.refresh_host("demo");
    s.harness.check_swept.clear();
    for t in 0..8 {
        s.tick(100.0 + f64::from(t));
    }
    let body = client.perform(&Request::new(Operation::Sandboxes).project("demo")).unwrap();
    let ids: Vec<String> = decode::<crate::model::SandboxList>(Operation::Sandboxes, &body)
        .unwrap()
        .sandboxes
        .into_iter()
        .map(|b| b.id)
        .collect();
    assert!(!ids.contains(&expired), "the one that is over is gone: {ids:?}");
    assert!(ids.contains(&old_build), "a tag without a record of making it never authorises a purge: {ids:?}");
    for (id, why) in [
        (&old_build, "an earlier build's leftover"),
        (&running_elsewhere, "a check another desktop may still be running"),
        (&other_desktop, "another desktop's check, whatever its age"),
        (&named, "a name alone"),
        (&tag_only, "a tag without a start time"),
        (&mine, "someone's own task"),
        (&signin, "a sign-in task"),
    ] {
        assert!(ids.contains(id), "{why} is never purged: {ids:?}");
    }
    let notice = s.notice.as_ref().map(|n| n.0.clone()).unwrap_or_default();
    assert!(notice.contains("2 tasks") && notice.contains("left alone"), "the unproven ones are listed: {notice}");
    assert!(notice.contains("1 sign-in task is left over"), "and the sign-in task: {notice}");
    assert!(notice.contains("1 harness check task from another desktop"), "and the other desktop's: {notice}");
    assert!(notice.contains("1 left over from an earlier version"), "and the earlier build's: {notice}");
    // Listed once: the next connection doesn't say it again.
    s.notice = None;
    s.harness.check_swept.clear();
    for t in 0..4 {
        s.tick(200.0 + f64::from(t));
    }
    let again = s.notice.as_ref().map(|n| n.0.clone()).unwrap_or_default();
    assert!(!again.contains("earlier version"), "not on every connect: {again}");
    assert!(!s.ledger.has(&address, &expired, crate::ledger::Purpose::Check), "and a removed task leaves the ledger");
}

#[test]
fn a_check_boxes_tag_says_when_it_started_and_only_an_old_one_is_expired() {
    let now = 1_000_000;
    assert_eq!(classify(Some(&tag_value(now - EXPIRES_AFTER)), None, now), Some(Found::Expired));
    assert_eq!(classify(Some(&tag_value(now - 10)), Some(BOX_NAME), now), Some(Found::Leave));
    // A bare time (an earlier build's) or another desktop's ID is not ours to purge.
    assert_eq!(classify(Some(&(now - 99_999).to_string()), None, now), Some(Found::Unproven));
    assert_eq!(classify(Some(&format!("dother:{}", now - 99_999)), None, now), Some(Found::Elsewhere));
    assert_eq!(classify(Some(""), None, now), Some(Found::Unproven));
    assert_eq!(classify(None, Some(BOX_NAME), now), Some(Found::Unproven));
    assert_eq!(classify(None, Some("My task"), now), None);
}

/// A check that is dropped because its computer disconnected after it had made its box (steps 1 to 3
/// were still to come) keeps the box's id, and removes the box once the computer is back: it is not
/// left for the sweep to find half an hour later.
#[test]
fn a_box_a_check_made_before_the_computer_disconnected_is_removed_when_it_is_back() {
    let (mut s, _client) = state();
    s.run_harness_check("demo", "demo-harness");
    // The first step answered, so the box exists and is known; the rest is still to come.
    s.tick(10.0);
    assert_eq!(leftovers(&s), 1, "the check's task exists");
    assert_eq!(s.harness.check_boxes.len(), 1, "and its id is known");
    s.disconnect("demo");
    for t in 0..6 {
        s.tick(20.0 + f64::from(t));
    }
    assert!(s.harness_check("demo", "demo-harness").is_none(), "the check is dropped");
    s.connect("demo");
    for t in 0..8 {
        s.tick(40.0 + f64::from(t));
    }
    assert_eq!(leftovers(&s), 0, "its task is gone once the computer is back");
    assert!(s.harness.retired.is_empty());
}
