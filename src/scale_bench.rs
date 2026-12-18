//! The app at the size people run it: two computers, one with hundreds of boxes
//! ([`crate::hosts::demo_at_scale`]). `cargo test --release scale_bench -- --ignored --nocapture`
//! prints what one launch asks of each computer and what a frame and a keystroke cost at 2, 50 and
//! 250 boxes. The tests that aren't ignored guard the counts, which don't depend on the machine.

use crate::app::{BoxRef, State};
use crate::client::timed::{Call, CallLog};
use crate::prefs::Prefs;
use rune::{Env, Runtime};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// Two computers, the second listing `n` boxes, connected with inline jobs and settled.
pub(crate) fn state(n: usize, log: &CallLog) -> State {
    let mut s = State::new(crate::hosts::demo_at_scale(n, (Duration::ZERO, Duration::ZERO), log), Prefs::default());
    s.jobs.set_inline(true);
    s.connect_all();
    for _ in 0..4 {
        s.tick(0.0);
    }
    assert!(s.hosts.iter().all(|h| h.loaded()), "both computers listed");
    s
}

/// The calls, by computer and operation.
pub(crate) fn counts(calls: &[Call]) -> BTreeMap<(String, String), usize> {
    let mut out = BTreeMap::new();
    for c in calls {
        *out.entry((c.host.clone(), c.operation.clone())).or_default() += 1;
    }
    out
}

/// The median time of `runs` calls of `f`.
fn median(runs: usize, mut f: impl FnMut()) -> Duration {
    let mut times: Vec<Duration> = (0..runs)
        .map(|_| {
            let at = Instant::now();
            f();
            at.elapsed()
        })
        .collect();
    times.sort();
    times[runs / 2]
}

fn us(d: Duration) -> String {
    format!("{:.0} µs", d.as_secs_f64() * 1e6)
}

/// A view pass with nothing changed but the frame being asked for again: what each keystroke,
/// terminal chunk or answer costs at least.
fn frame(rt: &mut Runtime<State>, at: &mut f64) -> Duration {
    median(31, || {
        *at += 1.0 / 60.0;
        rt.invalidate();
        rt.frame(*at);
    })
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn scale_bench() {
    use std::hash::{Hash, Hasher};
    println!("| boxes | calls at launch | sidebar model | its hash | its JSON | frame, Home | frame, a task |");
    println!("|---|---|---|---|---|---|---|");
    for n in [2, 50, 250] {
        let log = CallLog::new();
        let s = state(n, &log);
        let launch = log.calls().len();
        let model = crate::ui::psycho::shell::model(&s, true);
        let build = median(51, || {
            std::hint::black_box(crate::ui::psycho::shell::model(&s, true));
        });
        let hash = median(51, || {
            let mut h = std::hash::DefaultHasher::new();
            model.hash(&mut h);
            std::hint::black_box(h.finish());
        });
        let json = median(51, || {
            std::hint::black_box(serde_json::to_value(&model).unwrap());
        });
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        let mut at = 0.0;
        rt.frame(at);
        let home = frame(&mut rt, &mut at);
        rt.state.select(BoxRef::new("lab", "lab-t001"));
        rt.frame(at);
        let task = frame(&mut rt, &mut at);
        println!("| {n} | {launch} | {} | {} | {} | {} | {} |", us(build), us(hash), us(json), us(home), us(task));
        if n == 250 {
            let list: Vec<String> =
                counts(&log.calls()).into_iter().map(|((host, op), count)| format!("{host} {op} ×{count}")).collect();
            println!("\nCalls at launch, 250 boxes: {}\n", list.join(", "));
        }
    }
}

/// A `sandbox.updated` for one of Lab's boxes, its agent `working` or not: what a server sends
/// each time an agent starts or finishes a step.
pub(crate) fn upsert(id: &str, working: bool) -> crate::client::events::Update {
    let event = serde_json::json!({"projectId":"demo","sandboxId":id,"name":"scale","state":"ready",
        "displayState":"Running","runtimeState":"running",
        "program":{"state": if working { "working" } else { "idle" }}});
    crate::client::events::Update::Upsert(Box::new(serde_json::from_value(event).unwrap()))
}

/// The snapshot a new event stream starts with: every box Lab lists.
pub(crate) fn snapshot(s: &State) -> crate::client::events::Update {
    let lab = s.hosts.find("lab").unwrap();
    let all = lab
        .boxes()
        .iter()
        .map(|b| {
            let event = serde_json::json!({"projectId":"demo","sandboxId":b.id,"name":"scale","state":b.runtime.state,
                "displayState":"Running","runtimeState":b.runtime.runtime_state,"parentSandboxId":b.parent_sandbox_id,
                "program":{"state":"working"}});
            (b.id.clone(), serde_json::from_value(event).unwrap())
        })
        .collect();
    crate::client::events::Update::Replace(all)
}

pub(crate) fn deliver(s: &mut State, update: crate::client::events::Update, now: f64) {
    let generation = s.hosts.find("lab").unwrap().generation();
    let scope = crate::jobs::Scope::new("lab", generation);
    s.apply(crate::app::Msg::Host(scope, crate::app::HostMsg::Events(update)), now);
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn scale_bench_events() {
    println!("| boxes | one event: apply | + tick | + frame (Home) | requests after 100 events |");
    println!("|---|---|---|---|---|");
    for n in [2, 50, 250] {
        let log = CallLog::new();
        let mut s = state(n, &log);
        let first = snapshot(&s);
        deliver(&mut s, first, 1.0);
        s.tick(1.0);
        let ids: Vec<String> = s.hosts.find("lab").unwrap().boxes().iter().map(|b| b.id.clone()).collect();
        let before = log.calls().len();
        let mut k = 0usize;
        let mut at = 2.0;
        let apply = median(101, || {
            k += 1;
            at += 0.01;
            deliver(&mut s, upsert(&ids[k % ids.len()], k.is_multiple_of(2)), at);
        });
        let tick = median(101, || {
            k += 1;
            at += 0.01;
            deliver(&mut s, upsert(&ids[k % ids.len()], k.is_multiple_of(2)), at);
            s.tick(at);
        });
        let asked = log.calls().len() - before;
        let mut rt = Runtime::new(s, crate::ui::view, (1320.0, 850.0), Env::new(true, 1.0));
        rt.frame(at);
        let framed = median(51, || {
            k += 1;
            at += 0.02;
            deliver(&mut rt.state, upsert(&ids[k % ids.len()], k.is_multiple_of(2)), at);
            rt.state.tick(at);
            rt.invalidate();
            rt.frame(at);
        });
        println!("| {n} | {} | {} | {} | {asked} |", us(apply), us(tick), us(framed));
    }
}

thread_local! {
    static IN_VIEW: std::cell::Cell<Duration> = const { std::cell::Cell::new(Duration::ZERO) };
}

/// The app's view, timed: how much of a frame is the app's own view build.
fn timed_view(s: &State, cx: &mut rune::Cx<State>) -> rune::El {
    let at = Instant::now();
    let el = crate::ui::view(s, cx);
    IN_VIEW.set(IN_VIEW.get() + at.elapsed());
    el
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn scale_bench_frame_parts() {
    println!(
        "| boxes | frame after an event | of it, ui::view | sidebar model | Home model | status bar model | Home JSON |"
    );
    println!("|---|---|---|---|---|---|---|");
    for n in [2, 50, 250] {
        let log = CallLog::new();
        let mut s = state(n, &log);
        let first = snapshot(&s);
        deliver(&mut s, first, 1.0);
        s.tick(1.0);
        let ids: Vec<String> = s.hosts.find("lab").unwrap().boxes().iter().map(|b| b.id.clone()).collect();
        let sidebar = median(51, || {
            std::hint::black_box(crate::ui::psycho::shell::model(&s, true));
        });
        let home = median(51, || {
            std::hint::black_box(crate::ui::psycho::home::model(&s, 900.0, true));
        });
        let status = median(51, || {
            std::hint::black_box(crate::ui::psycho::statusbar::model(&s));
        });
        let home_model = crate::ui::psycho::home::model(&s, 900.0, true);
        let home_json = median(51, || {
            std::hint::black_box(serde_json::to_value(&home_model).unwrap());
        });
        let mut rt = Runtime::new(s, timed_view, (1320.0, 850.0), Env::new(true, 1.0));
        let (mut k, mut at) = (0usize, 2.0);
        rt.frame(at);
        let mut views = Vec::new();
        let framed = median(51, || {
            k += 1;
            at += 0.02;
            deliver(&mut rt.state, upsert(&ids[k % ids.len()], k.is_multiple_of(2)), at);
            rt.state.tick(at);
            IN_VIEW.set(Duration::ZERO);
            rt.invalidate();
            rt.frame(at);
            views.push(IN_VIEW.get());
        });
        views.sort();
        println!(
            "| {n} | {} | {} | {} | {} | {} | {} |",
            us(framed),
            us(views[views.len() / 2]),
            us(sidebar),
            us(home),
            us(status),
            us(home_json)
        );
    }
}

#[test]
#[ignore = "for a profiler: applies 3,000 events to Lab at 250 boxes"]
fn scale_profile_events() {
    let log = CallLog::new();
    let mut s = state(250, &log);
    let first = snapshot(&s);
    deliver(&mut s, first, 1.0);
    let ids: Vec<String> = s.hosts.find("lab").unwrap().boxes().iter().map(|b| b.id.clone()).collect();
    for k in 0..3_000 {
        let at = 2.0 + k as f64 * 0.01;
        deliver(&mut s, upsert(&ids[k % ids.len()], k.is_multiple_of(2)), at);
        s.tick(at);
    }
}

#[test]
#[ignore = "a measurement: run with --release --ignored --nocapture"]
fn scale_bench_listing() {
    println!("| boxes | list bytes | decode (worker) | apply (UI thread) | inventory in memory |");
    println!("|---|---|---|---|---|");
    for n in [2, 50, 250] {
        let log = CallLog::new();
        let mut s = state(n, &log);
        let client = crate::client::DemoClient::scale(n);
        let bytes = crate::client::scale_listing(&client);
        let decode = median(21, || {
            std::hint::black_box(serde_json::from_slice::<crate::model::SandboxList>(&bytes).unwrap());
        });
        let generation = s.hosts.find("lab").unwrap().generation();
        let mut at = 10.0;
        let mut applied = Vec::new();
        median(21, || {
            // A fresh read each time: its counters moved, as a server's do.
            let fresh = crate::client::scale_listing(&client);
            let list = serde_json::from_slice::<crate::model::SandboxList>(&fresh).unwrap().sandboxes;
            at += 1.0;
            let message =
                crate::app::Msg::Host(crate::jobs::Scope::new("lab", generation), crate::app::HostMsg::Boxes(Ok(list)));
            let started = Instant::now();
            s.apply(message, at);
            applied.push(started.elapsed());
        });
        applied.sort();
        let apply = applied[applied.len() / 2];
        let kept: usize = s.hosts.find("lab").unwrap().boxes().iter().map(|b| format!("{b:?}").len()).sum();
        println!("| {n} | {} KB | {} | {} | ~{} KB |", bytes.len() / 1024, us(decode), us(apply), kept / 1024);
    }
}

/// A far computer that doesn't answer (a slow dial, a dead link) holds up neither the window nor
/// the near computer: the near one lists its boxes while the far one is still connecting, and no
/// turn of the window waits on the network.
///
/// The far computer answers only when the test opens its gate, so a turn that waited on it would
/// never end, whatever the machine's load. A wall-clock bound on each turn (once `< 200 ms` with a
/// one-second far latency) failed on a loaded CI runner when the whole test process stalled for
/// ~0.5 s with no turn waiting on anything.
#[test]
fn a_slow_computer_never_holds_up_the_window_or_the_other_computer() {
    use crate::client::DemoClient;
    use crate::client::timed::{Gate, Gated, Timed};
    use crate::features::hosts::Host;
    use std::sync::Arc;
    let log = CallLog::new();
    let gate = Gate::new(Duration::from_secs(20));
    let near = Timed::new(Arc::new(DemoClient::new(true).with_tasks()), "demo", Duration::from_millis(5), log.clone());
    let far = Timed::new(Arc::new(DemoClient::scale(50).posing_as_computer()), "lab", Duration::ZERO, log.clone());
    let hosts = vec![
        Host::new("demo", "Demo computer", "demo://", true, Arc::new(near)),
        Host::new("lab", "Lab", "demo://lab", false, Arc::new(Gated::new(Arc::new(far), gate.clone()))),
    ];
    let mut s = State::new(hosts, Prefs::default());
    s.connect_all();
    let started = Instant::now();
    let listed = |s: &State, id: &str| s.hosts.find(id).is_some_and(|h| h.loaded());
    let turn = |s: &mut State| {
        s.tick(started.elapsed().as_secs_f64());
        assert!(!gate.forced(), "a turn of the window waited on the far computer");
        std::thread::sleep(Duration::from_millis(5));
    };
    while !listed(&s, "demo") && started.elapsed() < Duration::from_secs(15) {
        turn(&mut s);
    }
    assert!(listed(&s, "demo"), "the near computer listed its boxes");
    assert!(!listed(&s, "lab"), "while the far one is still on its first answer");
    assert!(gate.held() > 0, "the far computer was asked");
    gate.open();
    while !listed(&s, "lab") && started.elapsed() < Duration::from_secs(30) {
        turn(&mut s);
    }
    assert!(listed(&s, "lab"), "the far computer lists its boxes in the end");
}
