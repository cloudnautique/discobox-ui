use super::*;

/// How long a step waits for what it needs before it fails. Tests poll the demo, so this only has
/// to outlast a slow runner: 40 ms didn't for removals on macOS CI (#131). A test that wants a step
/// to run out sets its own with [`short_wait`].
const WAIT: Duration = if cfg!(test) { Duration::from_secs(10) } else { Duration::from_secs(90) };

#[cfg(test)]
thread_local! {
    static TEST_WAIT: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

fn wait() -> Duration {
    #[cfg(test)]
    if let Some(wait) = TEST_WAIT.get() {
        return wait;
    }
    WAIT
}

/// While this lives, a step on this thread (inline jobs run on it) waits 40 ms: for tests whose
/// harness never answers, so the step runs out.
#[cfg(test)]
pub(super) fn short_wait() -> ShortWait {
    ShortWait(TEST_WAIT.replace(Some(Duration::from_millis(40))))
}

#[cfg(test)]
pub(super) struct ShortWait(Option<Duration>);

#[cfg(test)]
impl Drop for ShortWait {
    fn drop(&mut self) {
        TEST_WAIT.set(self.0);
    }
}

pub(super) fn pause() {
    std::thread::sleep(Duration::from_millis(if cfg!(test) { 1 } else { 1000 }));
}

/// Polls until `read` yields a value; fails with `timeout` after [`WAIT`] (in tests, [`wait`]).
pub(super) fn until<T>(timeout: &str, mut read: impl FnMut() -> Result<Option<T>>) -> Result<T> {
    let start = Instant::now();
    loop {
        if let Some(value) = read()? {
            return Ok(value);
        }
        if start.elapsed() > wait() {
            return Err(crate::client::ClientError::new(timeout));
        }
        pause();
    }
}

pub(super) fn primary_exec(client: &SharedClient, project: &str, id: &str) -> Result<Option<String>> {
    let list = match crate::api::Api::new(client.clone(), project).execs(id) {
        Ok(list) => list,
        // The answer came and can't be read: that is the check's failure.
        Err(e) if e.is_unreadable() => return Err(e.into()),
        // Not running yet: the list isn't offered.
        Err(_) => return Ok(None),
    };
    Ok(list.execs.into_iter().find(|e| e.primary && e.status == "running").map(|e| e.id))
}

pub(super) fn screen(client: &SharedClient, project: &str, id: &str, exec: &str) -> Result<Screen> {
    Ok(crate::api::Api::new(client.clone(), project).screen(id, exec)?)
}

pub(super) fn text(screen: &Screen) -> Vec<String> {
    screen.scrollback.iter().chain(&screen.lines).map(|l| l.trim().to_owned()).filter(|l| !l.is_empty()).collect()
}

pub(super) fn clip(line: &str) -> String {
    let mut out: String = line.chars().take(72).collect();
    if line.chars().count() > 72 {
        out.push('…');
    }
    out
}

/// Runs one step. `box_id` is the check box once step 0 made it.
pub(super) fn step(client: &SharedClient, project: &str, harness: &str, index: usize, box_id: &str) -> Result<Seen> {
    let result = run_step(client, project, harness, index, box_id);
    match &result {
        // What the harness showed is never logged: its screen can hold anything that was typed.
        Ok(_) => crate::diag::log("check", format!("{harness} step {index} passed")),
        Err(e) => crate::diag::log("check", format!("{harness} step {index} FAILED: {}", e.message)),
    }
    result
}

pub(super) fn run_step(
    client: &SharedClient,
    project: &str,
    harness: &str,
    index: usize,
    box_id: &str,
) -> Result<Seen> {
    let seen = |text: String| Seen { text, box_id: None };
    match index {
        0 => {
            let new = crate::api::NewBox {
                harness: Some(harness.to_owned()),
                prompt: Some(HELLO.to_owned()),
                ..Default::default()
            };
            let created = crate::api::Api::new(client.clone(), project.to_owned()).boxes().create(new)?;
            // Named and tagged so it can be told apart while it exists, and found and removed if
            // the app stops before it does; a failed rename changes nothing.
            let tags = BTreeMap::from([(TAG.to_owned(), tag_value(chrono::Utc::now().timestamp()))]);
            let _ = crate::api::Api::new(client.clone(), project).set_meta(&created.id, BOX_NAME, &tags);
            Ok(Seen { text: created.id.clone(), box_id: Some(created.id) })
        }
        1 => until("The harness didn't start within 90 seconds.", || {
            let b = crate::api::Api::new(client.clone(), project).sandbox(box_id)?;
            if b.runtime.state == "failed" {
                return Err(crate::client::ClientError::new("The task failed to start."));
            }
            primary_exec(client, project, box_id)
        })
        .map(|_| seen("Running".into())),
        2 => {
            let exec = until("The harness didn't start within 90 seconds.", || primary_exec(client, project, box_id))?;
            until("It never showed the hello within 90 seconds.", || {
                let screen = screen(client, project, box_id, &exec)?;
                let lines = text(&screen);
                let found = lines.iter().find(|l| l.contains(HELLO)).map(|l| clip(l));
                crate::diag::log_changed(
                    &format!("check.hello.{box_id}"),
                    "check",
                    format!(
                        "{harness} step 2 (hello on screen): {} -> {}; {}",
                        box_id,
                        if found.is_some() { "pass" } else { "not yet" },
                        screen_shape(&lines)
                    ),
                );
                Ok(found)
            })
            .map(seen)
        }
        _ => {
            let exec = until("The harness didn't start within 90 seconds.", || primary_exec(client, project, box_id))?;
            until("It never finished answering within 90 seconds.", || {
                let screen = screen(client, project, box_id, &exec)?;
                let lines = text(&screen);
                let answer = reply(&lines).map(|l| clip(&l));
                crate::diag::log_changed(
                    &format!("check.answer.{box_id}"),
                    "check",
                    format!(
                        "{harness} step 3 (its answer): {box_id} -> {}; {}",
                        match &answer {
                            Some(_) => "pass".to_owned(),
                            None => format!("not yet: {}", why_no_reply(&lines)),
                        },
                        screen_shape(&lines)
                    ),
                );
                Ok(answer)
            })
            .map(seen)
        }
    }
}

/// Words the harness's own chrome is made of: status lines, key hints and spinners. None of them
/// is an answer, however much they look like text.
pub(super) const CHROME: [&str; 22] = [
    "shift+tab",
    "esc to interrupt",
    "esc to cancel",
    "? for shortcuts",
    "ctrl+c",
    "ctrl+t",
    "ctrl+o",
    "auto mode",
    "auto-accept",
    "accept edits",
    "plan mode",
    "bypass permissions",
    "bypassing permissions",
    "context left",
    "auto-compact",
    "tab to cycle",
    "press enter",
    "to interrupt",
    "tokens",
    "/help",
    "(thinking)",
    "thinking…",
];

/// What the harness puts before its answer: Claude Code `●`/`⏺`, Codex and OpenCode `•`.
pub(super) const ANSWER_MARKS: [char; 6] = ['\u{25cf}', '\u{23fa}', '\u{2022}', '\u{25c6}', '\u{2726}', '\u{25b8}'];

pub(super) fn is_chrome(line: &str) -> bool {
    let lower = line.to_lowercase();
    !line.chars().any(char::is_alphanumeric)
        || line.starts_with(['\u{2502}', '\u{256d}', '\u{2570}', '\u{2500}', '\u{250c}', '\u{2514}', '\u{23f5}'])
        || CHROME.iter().any(|c| lower.contains(c))
}

/// A tool call (`Bash(ls)`), not words.
pub(super) fn is_tool_call(line: &str) -> bool {
    line.split_once('(').is_some_and(|(head, _)| !head.is_empty() && head.chars().all(char::is_alphanumeric))
}

/// A working spinner (`✶ Swirling…`, `✻ Pondering… (3s · esc to interrupt)`): a glyph, then one word
/// ending in an ellipsis. It means the agent is still busy, and is never words of its own.
pub(super) fn is_spinner(line: &str) -> bool {
    let rest = line.trim_start_matches(|c: char| !c.is_alphanumeric());
    let first = rest.split_whitespace().next().unwrap_or("");
    line.len() > rest.len() && (first.ends_with('\u{2026}') || first.ends_with("..."))
}

/// A sentence: two or more words, or one closed with punctuation (`Hello!`), and not left hanging
/// on an ellipsis.
pub(super) fn is_sentence(line: &str) -> bool {
    let words = line.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).count();
    (words >= 2 || (words == 1 && line.ends_with(['!', '.', '?']))) && !line.ends_with('\u{2026}')
}

/// How much the screen shows, for the diagnostics log: counts only, never its text, which can
/// hold anything the person or the harness typed.
pub(super) fn screen_shape(lines: &[String]) -> String {
    let shown = lines.iter().filter(|l| !l.trim().is_empty()).count();
    format!("screen: {shown} non-empty of {} lines", lines.len())
}

/// Why [`reply`] found nothing, for the diagnostics log.
pub(super) fn why_no_reply(lines: &[String]) -> &'static str {
    let Some(at) = lines.iter().position(|l| l.contains(HELLO)) else { return "the hello isn't on screen" };
    if lines[at + 1..].iter().any(|l| is_spinner(l)) {
        "a working spinner is showing: the agent hasn't finished"
    } else {
        "no finished sentence after the hello (only chrome, tool calls or a single word)"
    }
}

/// The harness's reply to the hello, once the agent has finished: the first line after it that is
/// its own words, with its marker taken off. Nothing but a prompt box and a status line is no
/// reply, a spinner anywhere after the hello means it is still working, and a lone word is no
/// sentence, so a harness that started but never answered doesn't pass.
pub(super) fn reply(lines: &[String]) -> Option<String> {
    let at = lines.iter().position(|l| l.contains(HELLO))?;
    let rest = &lines[at + 1..];
    if rest.iter().any(|l| is_spinner(l)) {
        return None;
    }
    let words = |l: &str| is_sentence(l);
    let marked = rest.iter().find_map(|l| {
        let body = l.strip_prefix(ANSWER_MARKS)?.trim();
        (!is_chrome(body) && !is_tool_call(body) && words(body)).then(|| body.to_owned())
    });
    marked.or_else(|| {
        rest.iter()
            .find(|l| !l.contains(HELLO) && !is_chrome(l) && !l.starts_with(['>', '\u{276f}']) && words(l))
            .map(|l| l.trim_start_matches(ANSWER_MARKS).trim().to_owned())
    })
}

/// Removes a box a check or a sign-in made, through the one destructive path.
pub(in crate::features::harness) fn remove(
    client: &SharedClient,
    project: &str,
    removal: Option<&crate::features::boxes::destroy::Authorised>,
) -> Result<()> {
    match removal {
        Some(removal) => crate::features::boxes::destroy::remove_blocking(client, project, removal),
        None => Err(crate::client::ClientError::new(
            "This desktop has no record of making that task, so it was left alone.",
        )),
    }
}
