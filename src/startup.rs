use crate::app::State;
use crate::*;

pub(crate) fn demo_requested() -> bool {
    std::env::args().any(|a| a == "--demo") || std::env::var_os("DISCOBOX_DEMO").is_some()
}

/// `--name value` or `--name=value`.
pub(crate) fn flag(name: &str) -> Option<String> {
    let args: Vec<String> = std::env::args().collect();
    let long = format!("--{name}");
    args.iter().enumerate().find_map(|(i, a)| {
        if a == &long { args.get(i + 1).cloned() } else { a.strip_prefix(&format!("{long}=")).map(str::to_string) }
    })
}

// `--classic` and `--new-shell` once picked a window. They are not read now, and the argument
// parser ignores what it doesn't know, so launchers that still pass them start the one window
// (`tests/retired_flags.rs`).
pub(crate) fn init() -> State {
    if demo_requested() {
        if let Some(n) = flag("demo-boxes").and_then(|n| n.parse::<usize>().ok()) {
            // `--demo-latency NEAR,FAR` in milliseconds: each call to the demo computer, and to Lab.
            let ms = |i: usize| {
                let text = flag("demo-latency").unwrap_or_default();
                let part = text.split(',').nth(i).or_else(|| text.split(',').next()).unwrap_or("0");
                std::time::Duration::from_millis(part.trim().parse().unwrap_or(0))
            };
            let log = client::timed::CallLog::global();
            let hosts = hosts::demo_at_scale(n, (ms(0), ms(1)), &log);
            let mut s = State::new(hosts, Prefs::load());
            s.connect_all();
            return s;
        }
        let host = if std::env::args().any(|a| a == "--first-run") {
            hosts::demo_first_run()
        } else if std::env::args().any(|a| a == "--refused") {
            hosts::demo_refused()
        } else {
            hosts::demo_with_tasks()
        };
        let mut s = State::new(vec![host], Prefs::load());
        s.connect_all();
        return s;
    }
    let path = prefs::path();
    let (prefs, prefs_path, settings_problem) = match Prefs::load_from(&path) {
        Ok(prefs) => (prefs, Some(path), None),
        Err(error) => (Prefs::default(), None, Some(error)),
    };
    let (hosts, mut problems) = hosts::configured(&prefs);
    if let Some(error) = settings_problem {
        problems.insert(0, error);
    }
    let fallback = hosts.is_empty();
    let mut s = if fallback { State::new(vec![hosts::demo()], prefs) } else { State::new(hosts, prefs) };
    s.fallback_prefs = if fallback { prefs_path.clone() } else { None };
    s.prefs_path = persisted_prefs(fallback, prefs_path);
    s.ledger = if fallback { ledger::Ledger::default() } else { ledger::Ledger::open() };
    s.terminals.set_live(!std::env::args().any(|arg| arg == "--snap" || arg.starts_with("--snap=")));
    if !problems.is_empty() {
        s.notice = Some((problems.join(" · "), true));
    }
    s.connect_all();
    s
}

/// Where preferences are written back. The demo this falls back to when no computer is usable
/// (and `--demo`) never persists what a person does in it: a selection or layout change there
/// would overwrite the real preferences (cx:t20, sec:t9, cc:t68).
fn persisted_prefs(fallback_demo: bool, path: Option<std::path::PathBuf>) -> Option<std::path::PathBuf> {
    if fallback_demo { None } else { path }
}

pub(crate) fn flush_prefs_on_exit(s: &mut State, _: &mut Tx) {
    s.flush_prefs();
}

/// `discobox --probe [--server ADDRESS]`: connect as the window would and print what answers.
/// It only reads.
pub(crate) fn probe() -> i32 {
    let prefs = Prefs::load();
    let (hosts, problems) = hosts::configured(&prefs);
    for p in problems {
        eprintln!("warning  {p}");
    }
    let mut status = 0;
    for h in &hosts {
        println!("server   {} ({})", h.address(), h.name());
        let project = match h.server().project_id_or_default() {
            Ok(project) => project,
            Err(e) if e.kind() == client::ErrorKind::Unauthorized => {
                println!("project  record refused ({}); using default", e.message());
                "default".into()
            }
            Err(e) => {
                eprintln!("project  {e} [{:?}]", e.kind());
                status = 1;
                continue;
            }
        };
        println!("project  {project}");
        match crate::api::Api::new(h.transport().clone(), project.clone()).sandboxes() {
            Ok(list) => {
                println!("boxes    {}", list.sandboxes.len());
                for b in &list.sandboxes {
                    println!(
                        "  {:<22} {:<10} {:<40} {}",
                        b.id,
                        b.lifecycle().title(),
                        b.repository().unwrap_or_default(),
                        b.title()
                    );
                }
            }
            Err(e) => {
                eprintln!("boxes    {e} [{:?}]", e.kind());
                status = 1;
            }
        }
    }
    status
}

pub(crate) fn setup(s: &mut State, waker: Waker) {
    if !demo_requested() {
        s.reachability = Some(net::reachability::Reachability::start(waker.clone()));
    }
    s.psycho.set_waker(waker.clone());
    s.jobs.set_waker(waker);
    s.discover_editors(true);
}

/// `DISCOBOX_IROH_LOG` (off, error, warn, info, debug, trace, or a filter directive) logs the
/// network layer to stderr, as it does for the CLI.
pub(crate) fn init_logging() {
    let Ok(level) = std::env::var("DISCOBOX_IROH_LOG") else { return };
    let level = level.trim();
    if level.is_empty() || level.eq_ignore_ascii_case("off") {
        return;
    }
    if let Ok(filter) = tracing_subscriber::EnvFilter::try_new(level) {
        let _ = tracing_subscriber::fmt().with_env_filter(filter).with_writer(std::io::stderr).try_init();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fallback_demo_never_gets_the_real_prefs_path() {
        let real = Some(std::path::PathBuf::from("prefs.json"));
        assert_eq!(persisted_prefs(true, real.clone()), None);
        assert_eq!(persisted_prefs(false, real.clone()), real);
    }
}
