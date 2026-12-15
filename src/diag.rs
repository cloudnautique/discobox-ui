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

/// Anything that looks like a credential becomes `[redacted]`: a PEM block, the userinfo of a URL,
/// the value of a `password=`/`token:`-style pair whatever its length, a known token prefix, or a
/// long unbroken run of letters and digits that isn't one of our ids. Control characters (an
/// escape sequence in an error body) become `�` so a line can't repaint a terminal.
pub fn redact(text: &str) -> String {
    let text = redact_pem(text);
    let text = redact_url_userinfo(&text);
    let text = redact_schemes(&text);
    let text = redact_pairs(&text);
    redact_words(&text)
        .chars()
        .map(|c| if c.is_control() && !matches!(c, '\n' | '\r' | '\t') { '\u{fffd}' } else { c })
        .collect()
}

/// `-----BEGIN … -----` through its `-----END … -----` (or to the end, if it never closes).
fn redact_pem(text: &str) -> String {
    const BEGIN: &str = "-----BEGIN ";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(BEGIN) {
        out.push_str(&rest[..start]);
        out.push_str("[redacted PEM block]");
        let after = &rest[start + BEGIN.len()..];
        rest = match after.find("-----END ") {
            Some(end) => {
                let tail = &after[end + "-----END ".len()..];
                tail.find("-----").map_or("", |close| &tail[close + 5..])
            }
            None => "",
        };
    }
    out.push_str(rest);
    out
}

/// A URL as it may be shown to a person or written to a log: no userinfo, and no query or
/// fragment (`?token=…` is as much a secret as `user:token@`).
pub fn redact_url(url: &str) -> String {
    let url = redact_url_userinfo(url);
    match url.find(['?', '#']) {
        Some(at) => format!("{}{}", &url[..at], if url[at..].len() > 1 { "?[redacted]" } else { "" }),
        None => url,
    }
}

/// `https://user:password@host/` keeps the host and loses who it was for.
fn redact_url_userinfo(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("://") {
        let (head, after) = rest.split_at(at + 3);
        out.push_str(head);
        let authority = after.find(|c: char| matches!(c, '/' | '?' | '#') || c.is_whitespace()).unwrap_or(after.len());
        match after[..authority].rfind('@') {
            Some(userinfo) => {
                out.push_str("[redacted]");
                rest = &after[userinfo..];
            }
            None => rest = after,
        }
    }
    out.push_str(rest);
    out
}

/// What may follow a name for its value to be a secret: names that say so, `=` always, `:` only
/// for the names that are never plain words (`token: expired` is a sentence), or any name a JSON
/// key quotes.
fn secret_name(name: &str, separator: char, quoted: bool) -> bool {
    const STRONG: [&str; 8] =
        ["password", "passwd", "secret", "authorization", "cookie", "apikey", "api_key", "api-key"];
    const WEAK: [&str; 3] = ["token", "credential", "pwd"];
    let strong = STRONG.iter().any(|n| name.contains(n));
    let weak = name == "auth"
        || name == "key"
        || name.ends_with("_key")
        || name.ends_with("-key")
        || WEAK.iter().any(|n| name.contains(n));
    // A header (`X-Auth-Token: …`, `X-GitHub-Token: …`) is a name whose colon is a separator.
    let header = name.starts_with("x-");
    strong || ((separator == '=' || quoted || header) && weak)
}

/// `Bearer <credential>` and `Basic <credential>` wherever they appear, not only after
/// `Authorization:`. The credential must look like one (long, with a digit or a symbol), so the
/// sentence "basic usage" is left alone.
fn redact_schemes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, scheme)) = next_scheme(rest) {
        let after = at + scheme.len();
        let tail = &rest[after..];
        let spaces = tail.len() - tail.trim_start_matches([' ', '\t']).len();
        let word_end = tail[spaces..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || "._~+/=-".contains(c)))
            .unwrap_or(tail.len() - spaces);
        let word = &tail[spaces..spaces + word_end];
        let credential = spaces > 0
            && word.len() >= if scheme == "bearer" { 8 } else { 12 }
            && word.chars().any(|c| c.is_ascii_digit() || "._~+/=-".contains(c));
        out.push_str(&rest[..after]);
        if credential {
            out.push_str(&tail[..spaces]);
            out.push_str("[redacted]");
            rest = &tail[spaces + word_end..];
        } else {
            rest = tail;
        }
    }
    out.push_str(rest);
    out
}

/// The next whole-word `bearer` or `basic` (any case): its offset, and which, lower-cased.
fn next_scheme(text: &str) -> Option<(usize, &'static str)> {
    let lower = text.to_ascii_lowercase();
    ["bearer", "basic"]
        .into_iter()
        .filter_map(|s| {
            let mut from = 0;
            while let Some(i) = lower[from..].find(s).map(|i| i + from) {
                let before = lower[..i].chars().next_back().is_none_or(|c| !c.is_ascii_alphanumeric());
                let after = lower[i + s.len()..].chars().next().is_none_or(|c| !c.is_ascii_alphanumeric());
                if before && after {
                    return Some((i, s));
                }
                from = i + s.len();
            }
            None
        })
        .min_by_key(|(i, _)| *i)
}

/// The value after the `=` or `:` at `i`, as a span, when the name before it says secret.
fn secret_value_after(c: &[char], i: usize) -> Option<(usize, usize)> {
    let blank = |ch: char| matches!(ch, ' ' | '\t');
    let mut j = i;
    while j > 0 && blank(c[j - 1]) {
        j -= 1;
    }
    let quoted = j > 0 && matches!(c[j - 1], '"' | '\'');
    if quoted {
        j -= 1;
        // JSON inside a JSON string: `\"token\":\"…\"`.
        if j > 0 && c[j - 1] == '\\' {
            j -= 1;
        }
    }
    let end = j;
    while j > 0 && (c[j - 1].is_ascii_alphanumeric() || matches!(c[j - 1], '_' | '-')) {
        j -= 1;
    }
    let name: String = c[j..end].iter().collect::<String>().to_lowercase();
    if name.is_empty() || !secret_name(&name, c[i], quoted) {
        return None;
    }
    let mut k = i + 1;
    while k < c.len() && blank(c[k]) {
        k += 1;
    }
    let escaped = c.get(k) == Some(&'\\') && matches!(c.get(k + 1), Some('"' | '\''));
    if escaped {
        let (q, start) = (c[k + 1], k + 2);
        let end = (start..c.len()).find(|&e| c[e] == q || c[e] == '\n').unwrap_or(c.len());
        // The value ends at its closing quote, and the backslash before it goes with the quote.
        let end = if end > start && c[end - 1] == '\\' { end - 1 } else { end };
        return (end > start).then_some((start, end));
    }
    let stops = |ch: char| ch.is_whitespace() || ",;&\"')}]".contains(ch);
    match c.get(k)? {
        &q @ ('"' | '\'') => {
            let start = k + 1;
            let end = (start..c.len()).find(|&e| c[e] == q || c[e] == '\n').unwrap_or(c.len());
            (end > start).then_some((start, end))
        }
        // A list or object (`secrets=[…]`) is structure, not a value; what is inside is checked by itself.
        '[' | '{' | '(' => None,
        _ => {
            let mut end = (k..c.len()).find(|&e| stops(c[e])).unwrap_or(c.len());
            // `Authorization: Bearer abc`: the scheme word and the credential after it.
            let scheme: String = c[k..end].iter().collect::<String>().to_lowercase();
            if matches!(scheme.as_str(), "bearer" | "basic" | "token") && c.get(end) == Some(&' ') {
                let next = (end + 1..c.len()).find(|&e| stops(c[e])).unwrap_or(c.len());
                if next > end + 1 {
                    end = next;
                }
            }
            (end > k).then_some((k, end))
        }
    }
}

fn redact_pairs(text: &str) -> String {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let (mut i, mut copied) = (0, 0);
    while i < c.len() {
        let pair = matches!(c[i], '=' | ':') && !(c[i] == ':' && c.get(i + 1) == Some(&'/'));
        if pair && let Some((start, end)) = secret_value_after(&c, i) {
            out.extend(&c[copied..start]);
            out.push_str("[redacted]");
            (i, copied) = (end, end);
            continue;
        }
        i += 1;
    }
    out.extend(&c[copied..]);
    out
}

fn redact_words(text: &str) -> String {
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

/// The log's directory, created readable by this user only (and made so if an earlier build made
/// it with the default permissions).
#[cfg_attr(test, allow(dead_code))]
fn private_dir(dir: &std::path::Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir)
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
    use super::{ROTATE_AT, make_private, path, private_dir, private_options};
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
        private_dir(dir).ok()?;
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
    let _ = private_dir(path.parent().unwrap_or(&path));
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
    #[test]
    fn quoted_tabbed_escaped_header_and_bare_bearer_secrets_are_redacted() {
        for (input, secret) in [
            ("got Bearer s3cr3tvalue back", "s3cr3tvalue"),
            ("password:\ts3cr3tvalue", "s3cr3tvalue"),
            ("secret =\ts3cr3tvalue", "s3cr3tvalue"),
            (r#"{\"token\":\"s3cr3tvalue\"}"#, "s3cr3tvalue"),
            ("X-Auth-Token: s3cr3tvalue", "s3cr3tvalue"),
            ("X-GitHub-Token: s3cr3tvalue", "s3cr3tvalue"),
            ("Basic dXNlcjpwYXNzd29yZA==", "dXNlcjpwYXNzd29yZA"),
        ] {
            let out = redact(input);
            assert!(!out.contains(secret), "{input:?} -> {out:?}");
        }
        let sentence = redact("basic usage of Bearer authentication");
        assert!(sentence.contains("basic usage") && sentence.contains("authentication"), "{sentence}");
        assert_eq!(redact("token: expired"), "token: expired", "a sentence is not a secret");
    }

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
            // Its directory too, new or already there with the default permissions.
            let logs = dir.path().join("a").join("Logs");
            private_dir(&logs).unwrap();
            assert_eq!(std::fs::metadata(&logs).unwrap().permissions().mode() & 0o777, 0o700);
            std::fs::set_permissions(&logs, std::fs::Permissions::from_mode(0o755)).unwrap();
            private_dir(&logs).unwrap();
            assert_eq!(std::fs::metadata(&logs).unwrap().permissions().mode() & 0o777, 0o700);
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

    /// L4, CC8: secrets that the word heuristic misses (short values, pairs, URLs, keys in PEM,
    /// escape sequences) are scrubbed, and ordinary words around them are kept.
    #[test]
    fn short_pairs_urls_pem_and_control_characters_are_scrubbed() {
        let text = "password=hunter2 and token=abc, api_key: xyz9 got \"secret\": \"s3\" \
                    Authorization: Bearer abc123 from https://bob:pw@lab.example.com/x?y=1 \
                    -----BEGIN PRIVATE KEY-----\nMIIEvQIBADANBg\n-----END PRIVATE KEY----- then \x1b[2Jdone";
        let out = redact(text);
        for secret in ["hunter2", "abc,", "xyz9", "s3", "abc123", "bob", "pw@", "MIIEv", "\x1b"] {
            assert!(!out.contains(secret), "{secret} leaked: {out}");
        }
        for kept in ["password=[redacted]", "lab.example.com/x?y=1", "[redacted PEM block]", "then", "done"] {
            assert!(out.contains(kept), "{kept} lost: {out}");
        }
        // Sentences and labels that only look like pairs stay readable.
        let plain =
            "token: expired. Key: kept in /state/discobox/desktop-identity.pem. Route: HTTPS https://lab.example.com";
        assert_eq!(redact(plain), plain);
        // An unclosed block loses everything after its start.
        assert_eq!(redact("x -----BEGIN RSA PRIVATE KEY-----\nAAAA"), "x [redacted PEM block]");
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
