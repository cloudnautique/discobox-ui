//! What the source-tree guards share: reading every `.rs` file, and setting aside the code that is
//! only compiled for tests. Each guard is a function of (path, text) pairs, so its own tests can
//! show it catching what a simpler search would miss.

use std::path::Path;

/// `text` without the items under `#[cfg(test)]` (a module, a function or a use), so test code
/// isn't flagged but everything after it in the file still is.
pub(crate) fn without_test_code(text: &str) -> String {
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

/// Files compiled only under test: a `tests` directory, a `tests.rs`, a guard or the spec pins.
/// `path` uses `/`.
pub(crate) fn is_test_file(path: &str) -> bool {
    path.contains("/tests/")
        || path.ends_with("/tests.rs")
        || path.ends_with("/guard.rs")
        || path.ends_with("/spec_pins.rs")
        || path.ends_with("/source_scan.rs")
}

/// Every `.rs` file under `src`, as (path, text).
pub(crate) fn sources() -> Vec<(String, String)> {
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
