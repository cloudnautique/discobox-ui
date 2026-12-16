//! Delivering a new box's repository, as `discobox run` does after a create (`DeliverSource`).
//!
//! The server parks the box in `awaiting_source` and its pool pulls a public repository itself,
//! reporting each source in `runtime.sourceDeliveries[slug]`. When every source is `delivered` the
//! client reports the commits it pinned with `complete-source-push`, and the box starts.
//!
//! The CLI has two more ways to deliver: lending Git credentials to the pool
//! (`sources/{slug}/pull`, after the person agrees), and fetching on this computer and pushing
//! through the server's git route. Rune does neither yet, so a source that needs one stops here with
//! the reason, and the box stays in `awaiting_source`.

use super::super::{ClientError, Result};
use serde_json::{Value, json};
use std::time::Duration;

/// How long the box may go without any change before the wait gives up (the CLI's five minutes).
const STALL: Duration = Duration::from_secs(5 * 60);
const POLL: Duration = Duration::from_secs(1);

pub const UNSUPPORTED: &str = "This server needs the repository sent from this computer, which Rune can’t do yet.";

/// The server, as delivery sees it. `wait` is the pause between reads.
pub(super) trait Server {
    fn sandbox(&mut self) -> Result<Value>;
    fn complete(&mut self, sources: Value) -> Result<()>;
    fn wait(&mut self, pause: Duration);
}

/// One source the client is expected to deliver: slug, url and the commit the create pinned.
struct Owed<'a> {
    slug: &'a str,
    url: &'a str,
    commit: &'a str,
}

fn owed(sandbox: &Value) -> Vec<Owed<'_>> {
    let config = &sandbox["config"];
    let mut sources = vec![&config["source"]];
    if let Some(references) = config["sourceCodeReferences"].as_object() {
        sources.extend(references.values());
    }
    sources
        .into_iter()
        .filter(|s| s["delivery"] == "cache")
        // A skills source is linked by the sandbox itself, from the pool.
        .filter_map(|s| {
            Some(Owed {
                slug: s["slug"].as_str().filter(|slug| !slug.is_empty())?,
                url: s["url"].as_str().unwrap_or(""),
                commit: s["checkout"]["commit"].as_str().unwrap_or(""),
            })
        })
        .collect()
}

fn short(commit: &str) -> &str {
    &commit[..commit.len().min(12)]
}

pub(super) fn deliver(server: &mut impl Server) -> Result<()> {
    deliver_within(server, STALL, POLL)
}

fn deliver_within(server: &mut impl Server, stall: Duration, poll: Duration) -> Result<()> {
    let mut quiet = Duration::ZERO;
    let mut last = Value::Null;
    loop {
        let sandbox = server.sandbox()?;
        let runtime = &sandbox["runtime"];
        if runtime["state"] == "failed" {
            let why = runtime["errorMessage"].as_str().filter(|m| !m.trim().is_empty()).unwrap_or("unknown error");
            return Err(ClientError::new(format!("The task failed while it waited for its source: {why}")));
        }
        if !runtime["sourceDeliveredAt"].is_null() {
            return Ok(());
        }
        let sources = owed(&sandbox);
        if sources.is_empty() {
            return Ok(());
        }
        let mut waiting = false;
        for source in &sources {
            let state = &runtime["sourceDeliveries"][source.slug];
            let place = || {
                let (host, path) = (state["host"].as_str().unwrap_or(""), state["path"].as_str().unwrap_or(""));
                if host.is_empty() { source.url.to_string() } else { format!("{host}/{path}") }
            };
            match state["status"].as_str() {
                Some("delivered") => {}
                Some("pending") => waiting = true,
                Some("needs_credential") => {
                    return Err(ClientError::new(format!(
                        "{} needs Git credentials to be read. Rune can’t lend credentials or send the repository from this computer yet. Create the task from a public repository, or use the discobox command line.",
                        place()
                    )));
                }
                Some("missing_commit") => {
                    return Err(ClientError::new(format!(
                        "{} no longer has commit {}. Create the task again to pick up its current commit.",
                        place(),
                        short(source.commit)
                    )));
                }
                Some("unreachable") => {
                    return Err(ClientError::new(format!(
                        "The server couldn’t reach {}. Check the address, or whether the repository is private.",
                        place()
                    )));
                }
                // No per-source state is an older server, which asks the client to send it.
                _ => return Err(ClientError::new(UNSUPPORTED)),
            }
        }
        if !waiting {
            let pinned: serde_json::Map<String, Value> =
                sources.iter().map(|s| (s.slug.to_string(), json!(s.commit))).collect();
            return match server.complete(json!({ "sources": pinned })) {
                Ok(()) => Ok(()),
                // Another delivery reported first, and the box has moved on: delivered, not failed.
                Err(error) => match server.sandbox() {
                    Ok(now) if !now["runtime"]["sourceDeliveredAt"].is_null() => Ok(()),
                    _ => Err(error),
                },
            };
        }
        let progress = json!([runtime["state"], runtime["displayState"], runtime["sourceDeliveries"]]);
        if progress != last {
            last = progress;
            quiet = Duration::ZERO;
        } else if quiet >= stall {
            return Err(ClientError::new(
                "Timed out waiting for the server to pull the repository. The task is still waiting for its source.",
            ));
        }
        server.wait(poll);
        quiet += poll;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

    fn sandbox(state: &str, delivery: Option<Value>, delivered: bool) -> Value {
        let mut runtime = json!({ "state": state });
        if let Some(delivery) = delivery {
            runtime["sourceDeliveries"] = json!({ "work": delivery });
        }
        if delivered {
            runtime["sourceDeliveredAt"] = json!("2026-12-09T20:00:00Z");
        }
        json!({
            "config": { "source": {
                "kind": "git", "slug": "work", "delivery": "cache",
                "url": "https://example.test/o/r.git", "checkout": { "commit": SHA },
            }},
            "runtime": runtime,
        })
    }

    struct Script {
        reads: std::collections::VecDeque<Value>,
        completed: Vec<Value>,
        complete_error: Option<&'static str>,
        waits: usize,
    }

    impl Script {
        fn new(reads: Vec<Value>) -> Script {
            Script { reads: reads.into(), completed: Vec::new(), complete_error: None, waits: 0 }
        }
    }

    impl Server for Script {
        fn sandbox(&mut self) -> Result<Value> {
            // The last answer repeats, as a server's does.
            Ok(if self.reads.len() > 1 { self.reads.pop_front().unwrap() } else { self.reads[0].clone() })
        }

        fn complete(&mut self, sources: Value) -> Result<()> {
            self.completed.push(sources);
            self.complete_error.map_or(Ok(()), |m| Err(ClientError::new(m)))
        }

        fn wait(&mut self, _: Duration) {
            self.waits += 1;
        }
    }

    #[test]
    fn waits_for_the_pool_then_reports_the_pinned_commit() {
        let mut server = Script::new(vec![
            sandbox("awaiting_source", Some(json!({"status": "pending"})), false),
            sandbox("awaiting_source", Some(json!({"status": "pending"})), false),
            sandbox("awaiting_source", Some(json!({"status": "delivered"})), false),
        ]);
        deliver_within(&mut server, STALL, POLL).unwrap();
        assert_eq!(server.waits, 2);
        assert_eq!(server.completed, vec![json!({"sources": {"work": SHA}})]);
    }

    #[test]
    fn a_delivery_someone_else_reported_is_done() {
        let mut server = Script::new(vec![sandbox("ready", None, true)]);
        deliver_within(&mut server, STALL, POLL).unwrap();
        assert!(server.completed.is_empty());

        let mut raced = Script::new(vec![
            sandbox("awaiting_source", Some(json!({"status": "delivered"})), false),
            sandbox("ready", Some(json!({"status": "delivered"})), true),
        ]);
        raced.complete_error = Some("not awaiting its source");
        deliver_within(&mut raced, STALL, POLL).unwrap();
        assert_eq!(raced.completed.len(), 1);

        let mut refused = Script::new(vec![sandbox("awaiting_source", Some(json!({"status": "delivered"})), false)]);
        refused.complete_error = Some("refused");
        assert_eq!(deliver_within(&mut refused, STALL, POLL).unwrap_err().message, "refused");
    }

    #[test]
    fn says_what_a_source_the_pool_cannot_pull_needs() {
        let credential = json!({"status": "needs_credential", "protocol": "https", "host": "git.example.test", "path": "team/app.git"});
        let mut server = Script::new(vec![sandbox("awaiting_source", Some(credential), false)]);
        let message = deliver_within(&mut server, STALL, POLL).unwrap_err().message;
        assert!(message.starts_with("git.example.test/team/app.git needs Git credentials to be read."), "{message}");
        assert!(server.completed.is_empty());

        let missing = sandbox("awaiting_source", Some(json!({"status": "missing_commit"})), false);
        let message = deliver_within(&mut Script::new(vec![missing]), STALL, POLL).unwrap_err().message;
        assert!(message.contains("no longer has commit 0123456789ab"), "{message}");

        let unreachable = sandbox("awaiting_source", Some(json!({"status": "unreachable"})), false);
        let message = deliver_within(&mut Script::new(vec![unreachable]), STALL, POLL).unwrap_err().message;
        assert!(message.starts_with("The server couldn’t reach https://example.test/o/r.git."), "{message}");

        let older = sandbox("awaiting_source", None, false);
        assert_eq!(deliver_within(&mut Script::new(vec![older]), STALL, POLL).unwrap_err().message, UNSUPPORTED);

        let mut failed = sandbox("failed", None, false);
        failed["runtime"]["errorMessage"] = json!("image pull failed");
        let message = deliver_within(&mut Script::new(vec![failed]), STALL, POLL).unwrap_err().message;
        assert_eq!(message, "The task failed while it waited for its source: image pull failed");
    }

    #[test]
    fn gives_up_after_a_quiet_stall_but_not_while_it_changes() {
        let pending = sandbox("awaiting_source", Some(json!({"status": "pending"})), false);
        let mut quiet = Script::new(vec![pending]);
        let error = deliver_within(&mut quiet, Duration::from_secs(3), Duration::from_secs(1)).unwrap_err();
        assert!(error.message.starts_with("Timed out waiting"), "{}", error.message);
        assert_eq!(quiet.waits, 3);

        let mut changing = Script::new(
            (0..6)
                .map(|n| {
                    let mut s = sandbox("awaiting_source", Some(json!({"status": "pending"})), false);
                    s["runtime"]["displayState"] = json!(format!("step {n}"));
                    s
                })
                .chain([sandbox("awaiting_source", Some(json!({"status": "delivered"})), false)])
                .collect(),
        );
        deliver_within(&mut changing, Duration::from_secs(3), Duration::from_secs(1)).unwrap();
    }

    #[test]
    fn a_box_with_nothing_to_deliver_is_done() {
        let mut empty = json!({"config": {"name": "box"}, "runtime": {"state": "ready"}});
        deliver_within(&mut Script::new(vec![empty.clone()]), STALL, POLL).unwrap();
        empty["config"]["source"] = json!({"kind": "git", "slug": "work", "delivery": "clone"});
        deliver_within(&mut Script::new(vec![empty]), STALL, POLL).unwrap();
    }
}
