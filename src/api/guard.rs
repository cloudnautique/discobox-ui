//! The guard behind ARCHITECTURE §2.1: a request is built, sent and decoded only in `src/api` (and
//! `src/client`, the transport under it). Anywhere else, a feature asks the typed `Api`.

use crate::source_scan::{is_test_file, sources, without_test_code};

/// Files that may name the wire although they are outside `api` and `client`, each with why.
const ALLOWED: &[(&str, &str)] = &[
    (
        "src/desktop/workspace.rs",
        "implements `Client` for the desktop's own workspace: it answers requests, it doesn't build them",
    ),
    ("src/ui/psycho/model.rs", "decodes a view's `Action`, not a server's answer"),
];

/// What in `text` reaches for the wire, line by line.
fn flaws(text: &str) -> Vec<String> {
    let code = without_test_code(text);
    let mut out = Vec::new();
    for line in code.lines() {
        let code = line.split("//").next().unwrap_or("");
        for token in ["Request::new(", "Operation::", "decode::<", "client::decode(", ".perform("] {
            if code.contains(token) && !(token == "Operation::" && code.contains("api::Operation")) {
                out.push(format!("{token} in `{}`", line.trim()));
            }
        }
        if let Some(at) = code.find("decode(") {
            let before = &code[..at];
            let bare = !before.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':' || c == '.')
                && !before.trim_end().ends_with("fn");
            if bare {
                out.push(format!("a bare decode( in `{}`", line.trim()));
            }
        }
    }
    out
}

/// `(path, flaw)` for every file outside `api` and `client` that reaches for the wire.
fn offenders(files: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (path, text) in files {
        let path = path.replace('\\', "/");
        let inside = ["/src/api/", "/src/client/", "/src/client.rs"].iter().any(|home| path.contains(home));
        if inside || is_test_file(&path) || ALLOWED.iter().any(|(allowed, _)| path.ends_with(allowed)) {
            continue;
        }
        out.extend(flaws(text).into_iter().map(|f| (path.clone(), f)));
    }
    out
}

#[test]
fn nothing_outside_api_and_client_builds_sends_or_decodes_a_request() {
    let files = sources();
    assert!(files.iter().any(|(p, _)| p.ends_with("api/read.rs")), "the scan sees the source tree");
    let found = offenders(&files);
    assert!(found.is_empty(), "the wire is touched outside src/api and src/client: {found:#?}");
    for (path, why) in ALLOWED {
        assert!(!why.is_empty() && files.iter().any(|(p, _)| p.replace('\\', "/").ends_with(path)), "{path}");
    }
}

#[test]
fn the_guard_catches_each_way_round_api_and_ignores_what_is_not_the_wire() {
    let caught = |text: &str| offenders(&[("src\\app\\x.rs".into(), text.into())]).len();
    assert_eq!(caught("let r = Request::new(Operation::Sandboxes);"), 2);
    assert_eq!(caught("let v = decode::<Thing>(op, &body)?;"), 1);
    assert_eq!(caught("let v: Thing = decode(op, &body)?;"), 1);
    assert_eq!(caught("let v: Thing = crate::client::decode(op, &body)?;"), 1);
    assert_eq!(caught("let body = client.perform(&request)?;"), 1);
    // Not the wire: another decode, a definition, a comment, and test code.
    assert_eq!(caught("let a = Action::decode(&data);"), 0);
    assert_eq!(caught("fn decode(json: &str) -> Sandbox {"), 0);
    assert_eq!(caught("// Operation::Sandboxes is read in api"), 0);
    assert_eq!(caught("#[cfg(test)]\nmod tests { fn t() { Request::new(Operation::Sandboxes); } }"), 0);
    // What follows a test module is still scanned.
    assert_eq!(caught("#[cfg(test)]\nmod tests {}\nfn f() { client.perform(&r); }"), 1);
    // The homes, on either separator.
    for path in ["/w/src/api/read.rs", "C:\\w\\src\\client\\api.rs"] {
        assert!(offenders(&[(path.into(), "Request::new(Operation::Sandboxes);".into())]).is_empty(), "{path}");
    }
}
