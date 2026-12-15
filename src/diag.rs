//! The diagnostics log: what the app decided and why, for a person to send back when something
//! doesn't work. One line each, at info level, never a secret value or a token: names, ids, kinds
//! and states only, and everything written is scrubbed of anything that looks like a credential.
//!
//! macOS: `~/Library/Logs/Discobox/discobox.log`. Elsewhere: the XDG state directory
//! (`~/.local/state/discobox/discobox.log`). At about 5 MB it rotates to `discobox.log.1`.

use std::collections::HashMap;
use std::path::PathBuf;

const ROTATE_AT: u64 = 5 * 1024 * 1024;

/// Where the log is.
pub fn path() -> PathBuf {
    #[cfg(target_os = "macos")]
    let dir = dirs::home_dir().unwrap_or_default().join("Library/Logs/Discobox");
    #[cfg(not(target_os = "macos"))]
    let dir = dirs::state_dir().or_else(dirs::data_local_dir).unwrap_or_default().join("discobox");
    dir.join("discobox.log")
}

/// Writes one line under `area` (`onboarding`, `attach`, `signin`, `check`, `proposal`).
pub fn log(area: &str, message: impl AsRef<str>) {
    let line = format!(
        "{} {area:<10} {}",
        chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        redact(message.as_ref()).replace(['\n', '\r'], " \u{23ce} ")
    );
    sink::write(&line);
}

/// Like [`log`], but only when `message` differs from the last one under `key`: for decisions made
/// again on every tick, so the log records each change, not each look.
pub fn log_changed(key: &str, area: &str, message: impl AsRef<str>) {
    // What is remembered is the redacted message, so a credential is never held in memory for
    // comparison any longer than it takes to look at it.
    let message = redact(message.as_ref());
    let changed = LAST.with(|last| {
        let mut last = last.borrow_mut();
        if last.get(key).is_some_and(|m| *m == message) {
            false
        } else {
            last.insert(key.to_owned(), message.clone());
            true
        }
    });
    if changed {
        log(area, message);
    }
}

thread_local! {
    static LAST: std::cell::RefCell<HashMap<String, String>> = std::cell::RefCell::new(HashMap::new());
}

/// Ids this app and the server name things with: long, but not secrets.
const ID_PREFIXES: [&str; 9] = ["sbx_", "ex_", "harness_", "proj_", "pool_", "secret_", "sec_", "user_", "req_"];
const TOKEN_PREFIXES: [&str; 9] = ["ghp_", "gho_", "ghs_", "ghu_", "github_pat_", "sk-", "xox", "eyJ", "Bearer"];

/// Anything that looks like a credential becomes `[redacted]`: a known token prefix, or a long
/// unbroken run of letters and digits that isn't one of our ids.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            out.push_str(&if looks_secret(word) { "[redacted]".to_owned() } else { std::mem::take(word) });
            word.clear();
        }
    };
    for c in text.chars() {
        if c.is_alphanumeric() || "_-+/=.".contains(c) {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

fn looks_secret(word: &str) -> bool {
    if ID_PREFIXES.iter().any(|p| word.starts_with(p)) {
        return false;
    }
    if TOKEN_PREFIXES.iter().any(|p| word.starts_with(p)) {
        return true;
    }
    let dense = word.chars().filter(|c| c.is_ascii_alphanumeric() || "+/=_-".contains(*c)).count();
    // A path, a URL piece or a sentence word is not a token; a long mixed run is.
    word.len() >= 28
        && dense == word.chars().count()
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().any(|c| c.is_ascii_alphabetic())
        && !word.contains('/')
        && !word.contains('.')
}

/// Open options that create the log readable by this user only: it is shared on purpose, by the
/// person, not by default.
#[cfg_attr(test, allow(dead_code))]
fn private_options() -> std::fs::OpenOptions {
    #[cfg(unix)]
    {
        let mut options = std::fs::OpenOptions::new();
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options
    }
    #[cfg(not(unix))]
    std::fs::OpenOptions::new()
}

/// A log an earlier build made with the default permissions becomes private too.
#[cfg_attr(test, allow(dead_code))]
fn make_private(path: &std::path::Path) {
    #[cfg(unix)]
    let _ = std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(0o600));
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(not(test))]
mod sink {
    use super::{ROTATE_AT, make_private, path, private_options};
    use std::fs::File;
    use std::io::Write;
    use std::sync::Mutex;

    struct Open {
        file: File,
        size: u64,
    }

    static SINK: Mutex<Option<Open>> = Mutex::new(None);

    fn open() -> Option<Open> {
        let path = path();
        let dir = path.parent()?;
        std::fs::create_dir_all(dir).ok()?;
        let file = private_options().create(true).append(true).open(&path).ok()?;
        make_private(&path);
        let size = file.metadata().map(|m| m.len()).unwrap_or(0);
        Some(Open { file, size })
    }

    pub fn write(line: &str) {
        let Ok(mut guard) = SINK.lock() else { return };
        if guard.is_none() {
            *guard = open();
        }
        let rotate = guard.as_ref().is_some_and(|o| o.size + line.len() as u64 + 1 > ROTATE_AT);
        if rotate {
            let path = path();
            let mut old = path.clone().into_os_string();
            old.push(".1");
            let _ = std::fs::rename(&path, old);
            *guard = open();
        }
        if let Some(o) = guard.as_mut()
            && writeln!(o.file, "{line}").is_ok()
        {
            o.size += line.len() as u64 + 1;
        }
    }
}

/// Tests keep lines in memory, per thread, and never touch the real log.
#[cfg(test)]
mod sink {
    thread_local! {
        pub static LINES: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    pub fn write(line: &str) {
        LINES.with(|l| l.borrow_mut().push(line.to_owned()));
    }
}

/// What this thread has logged so far (tests).
#[cfg(test)]
pub fn lines() -> Vec<String> {
    sink::LINES.with(|l| l.borrow().clone())
}

/// Opens the folder holding the log, with the file selected where the platform can.
pub fn reveal() {
    let path = path();
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    if !path.exists() {
        let _ = private_options().create(true).append(true).open(&path);
    }
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg("-R").arg(&path).status();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).status();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(path.parent().unwrap_or(&path)).status();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_is_private_and_changed_lines_are_remembered_redacted() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let dir = tempfile::tempdir().unwrap();
            let new = dir.path().join("new.log");
            private_options().create(true).append(true).open(&new).unwrap();
            assert_eq!(std::fs::metadata(&new).unwrap().permissions().mode() & 0o777, 0o600);
            let old = dir.path().join("old.log");
            std::fs::write(&old, "x").unwrap();
            std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o644)).unwrap();
            make_private(&old);
            assert_eq!(std::fs::metadata(&old).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // The comparison cache holds the redacted text, never the credential.
        log_changed("k", "t", "reads ghp_abcdefghijklmnopqrstuvwxyz0123456789 now");
        LAST.with(|last| {
            let held = last.borrow().get("k").cloned().unwrap();
            assert!(!held.contains("ghp_abc") && held.contains("[redacted]"), "{held}");
        });
    }

    #[test]
    fn credentials_never_reach_the_log_but_ids_do() {
        let text = "token ghp_abcdefghijklmnopqrstuvwxyz0123456789 and Bearer abc, key sk-ant-api03-xyz, \
                    box sbx_w230538r39g35phe exec ex_njz4dryzqfpq9dms jwt eyJhbGciOiJIUzI1NiJ9.e30.sig \
                    raw aB3dE5gH7jK9mN1pQ3sT5vX7zA9cC1eE3gG5 path /home/me/projects/a-long-directory-name";
        let out = redact(text);
        for secret in ["ghp_abc", "sk-ant", "eyJhbG", "aB3dE5gH7jK9"] {
            assert!(!out.contains(secret), "{secret} leaked: {out}");
        }
        for kept in ["sbx_w230538r39g35phe", "ex_njz4dryzqfpq9dms", "/home/me/projects/a-long-directory-name"] {
            assert!(out.contains(kept), "{kept} lost: {out}");
        }
    }

    #[test]
    fn a_repeated_decision_is_logged_once_and_a_change_again() {
        log_changed("k", "onboarding", "found a");
        log_changed("k", "onboarding", "found a");
        log_changed("k", "onboarding", "found b");
        assert_eq!(lines().iter().filter(|l| l.contains("found")).count(), 2);
    }

    #[test]
    fn the_path_is_the_platforms_log_directory() {
        let p = path();
        assert!(p.ends_with("discobox.log"));
        #[cfg(target_os = "macos")]
        assert!(p.to_string_lossy().contains("Library/Logs/Discobox"));
    }
}
