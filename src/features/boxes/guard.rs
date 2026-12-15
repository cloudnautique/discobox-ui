//! The guard behind ARCHITECTURE §2.4: no code builds a box action except `api/destroy.rs`, and
//! every other file states a literal action that isn't `archive` or `purge`. The scan is a function
//! of (path, text) pairs so the tests can show it catching what the old literal search missed.

use std::path::Path;

const HOME: &str = "src/api/destroy.rs";

/// `text` without the items under `#[cfg(test)]` (a module, a function or a use), so test code that
/// archives a demo box isn't flagged but everything after it in the file still is.
fn without_test_code(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("#[cfg(test)]") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "#[cfg(test)]".len()..];
        let (mut depth, mut end) = (0usize, after.len());
        for (i, c) in after.char_indices() {
            match c {
                ';' if depth == 0 => {
                    end = i + 1;
                    break;
                }
                '{' => depth += 1,
                '}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// Files compiled only under test: a `tests` directory or a `tests.rs`.
fn is_test_file(path: &str) -> bool {
    path.contains("/tests/") || path.ends_with("/tests.rs") || path.ends_with("features/boxes/guard.rs")
}

/// What each `Request::new(Operation::BoxAction)` in `text` says its action is, or why it can't be
/// told: the argument of the `.action(..)` in the same statement must be a string literal that
/// isn't `archive` or `purge`.
fn flaws(text: &str) -> Vec<String> {
    let code = without_test_code(text);
    let mut out = Vec::new();
    for (at, _) in code.match_indices("Request::new(Operation::BoxAction)") {
        let statement = &code[at..];
        let statement = &statement[..statement.find(';').unwrap_or(statement.len())];
        match statement.find(".action(") {
            None => out.push("no literal .action(..) in the statement".to_owned()),
            Some(i) => {
                let arg = statement[i + ".action(".len()..].trim_start();
                match arg.strip_prefix('"').and_then(|a| a.split_once('"')) {
                    Some(("archive" | "purge", _)) => out.push("an archive or purge request".to_owned()),
                    Some(_) => {}
                    None => out.push(format!("a non-literal action: .action({})", arg.lines().next().unwrap_or(""))),
                }
            }
        }
    }
    for odd in ["operation: Operation::BoxAction", "operation = Operation::BoxAction"] {
        if code.contains(odd) {
            out.push(format!("a request built another way: {odd}"));
        }
    }
    out
}

/// `(path, flaw)` for every file that builds a box action it may not. Paths use `/` or `\`.
pub(super) fn offenders(files: &[(String, String)]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (path, text) in files {
        let path = path.replace('\\', "/");
        if is_test_file(&path) || path.ends_with(HOME) {
            continue;
        }
        out.extend(flaws(text).into_iter().map(|f| (path.clone(), f)));
    }
    out
}

fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push((path.to_string_lossy().into_owned(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out
}

#[test]
fn only_api_destroy_builds_an_archive_or_purge_and_every_other_action_is_a_literal() {
    let files = sources();
    assert!(files.iter().any(|(p, _)| p.ends_with("api/destroy.rs")), "the scan sees the source tree");
    let found = offenders(&files);
    assert!(found.is_empty(), "box actions built outside src/api/destroy.rs: {found:#?}");
}

#[test]
fn the_guard_catches_the_old_bypass_that_the_literal_search_missed() {
    let bypass = "fn go(p: &str, id: &str, action: &str) -> Request {\n    Request::new(Operation::BoxAction).project(p).sandbox(id).action(&action)\n}\n;";
    let found = offenders(&[("src\\app\\bypass.rs".into(), bypass.into())]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("non-literal"), "{found:?}");
    // The literal ones, and the other ways to name them.
    let literal = "let r = Request::new(Operation::BoxAction).project(p).action(\"purge\");";
    assert_eq!(offenders(&[("src/a.rs".into(), literal.into())]).len(), 1);
    let field = "let r = Request { operation: Operation::BoxAction, ..Default::default() };";
    assert_eq!(offenders(&[("src/a.rs".into(), field.into())]).len(), 1);
    let fine = "let r = Request::new(Operation::BoxAction).project(p).sandbox(id)\n    .action(\"start\");";
    assert!(offenders(&[("src/a.rs".into(), fine.into())]).is_empty());
}

#[test]
fn what_follows_a_test_module_is_still_scanned_and_windows_paths_are_not_special() {
    let late = "#[cfg(test)]\nmod tests {\n    fn t() { let _ = Request::new(Operation::BoxAction).action(\"archive\"); }\n}\nfn late(a: &str) { let _ = Request::new(Operation::BoxAction).action(a); }";
    let found = offenders(&[("src\\app\\late.rs".into(), late.into())]);
    assert_eq!(found.len(), 1, "only the code after the test module: {found:?}");
    // The home of the request, and test files, on either separator.
    for path in ["src\\api\\destroy.rs", "src/api/destroy.rs", "src\\app\\tests\\lists.rs", "src/x/tests.rs"] {
        assert!(offenders(&[(path.into(), late.into())]).is_empty(), "{path}");
    }
}
