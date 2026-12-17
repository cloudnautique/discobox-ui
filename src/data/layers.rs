//! The layer rule (docs/ARCHITECTURE.md §8): the views never reach the server, the features
//! never reach the views, and the data layer reaches neither. This walks `src/` and reads every
//! `crate::` path, in `use` lines and in code: a file under `src/ui/` may not name
//! `crate::client` or `crate::api`; one under `src/features/` may not name `crate::ui`; and one
//! under `src/client/`, `src/api/` or `src/data/` may not name `crate::features`, `crate::ui` or
//! `crate::app`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Files that broke the rule when it was written. **This list may only shrink**: fix a file and
/// take it off; never add one. A new file that needs to cross a layer is in the wrong layer.
const ALLOWED: &[&str] = &[
    // Views that draw a client type (a file entry, a terminal's status, an audit record).
    "src/ui/audit_tools.rs",
    "src/ui/files.rs",
    "src/ui/terminal_status.rs",
    // View tests that stand up a demo or a recording client.
    "src/ui/psycho/tests/mod.rs",
    "src/ui/psycho/tests/new_shell/approvals.rs",
    "src/ui/psycho/tests/new_shell/approvals_bound.rs",
    "src/ui/psycho/tests/new_shell/find_tests.rs",
    "src/ui/psycho/tests/new_shell/harnesses_tests.rs",
    "src/ui/psycho/tests/new_shell/home_layout.rs",
    "src/ui/psycho/tests/new_shell/home_rules.rs",
    "src/ui/psycho/tests/new_shell/home_tests.rs",
    "src/ui/psycho/tests/new_shell/mod.rs",
    "src/ui/psycho/tests/new_shell/onboarding_computers.rs",
    "src/ui/psycho/tests/new_shell/onboarding_confirm.rs",
    "src/ui/psycho/tests/new_shell/onboarding_create.rs",
    "src/ui/psycho/tests/new_shell/onboarding_resume.rs",
    "src/ui/psycho/tests/new_shell/purge.rs",
    "src/ui/psycho/tests/new_shell/sidebar.rs",
    "src/ui/psycho/tests/new_shell/signin_tests.rs",
    "src/ui/psycho/tests/new_shell/statusbar.rs",
    "src/ui/psycho/tests/new_shell/task_rail.rs",
    "src/ui/psycho/tests/new_shell/terminal.rs",
    "src/ui/psycho/tests/settings_window.rs",
    // Features that use `ui::bound` (an answer's binding) to check what an answer was for.
    "src/features/approvals/review.rs",
    "src/features/approvals/tests.rs",
    "src/features/box_editor/mod.rs",
    // The data layer reaching up: a feature's types on the wire (a port, a box reference), the
    // approval checks that live with the approvals feature, and the demo's fixtures.
    "src/api/read.rs",
    "src/client/api.rs",
    "src/client/approval_api.rs",
    "src/client/demo/credentials.rs",
    "src/client/demo_files.rs",
    "src/client/mod.rs",
    "src/client/usage_api.rs",
];

/// What a file under `layer` may not name.
fn forbidden(layer: &str) -> &'static [&'static str] {
    match layer {
        "ui" => &["client", "api"],
        "features" => &["ui"],
        "client" | "api" | "data" => &["features", "ui", "app"],
        _ => &[],
    }
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The source without comments, so a doc line that mentions a path doesn't count.
fn code(source: &str) -> String {
    source.lines().map(|line| line.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n")
}

/// The modules a source names right under `crate::`: `crate::client::X` and
/// `use crate::{client::X, jobs}` both name `client` (and the second `jobs`).
pub(super) fn crate_modules(source: &str) -> BTreeSet<String> {
    let code = code(source);
    let mut out = BTreeSet::new();
    let mut rest = code.as_str();
    while let Some(at) = rest.find("crate::") {
        let before = rest[..at].chars().next_back();
        rest = &rest[at + "crate::".len()..];
        if before.is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue; // `my_crate::`, not this crate
        }
        let tail = rest.trim_start();
        if let Some(group) = tail.strip_prefix('{') {
            for item in top_level_items(group) {
                let name: String = item.trim().chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                if !name.is_empty() {
                    out.insert(name);
                }
            }
        } else {
            let name: String = tail.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            if !name.is_empty() {
                out.insert(name);
            }
        }
    }
    out
}

/// The comma-separated items of a `{…}` group up to its closing brace, nested groups kept whole.
fn top_level_items(group: &str) -> Vec<&str> {
    let mut items = Vec::new();
    let (mut depth, mut start) = (0usize, 0usize);
    for (i, c) in group.char_indices() {
        match c {
            '{' => depth += 1,
            '}' if depth == 0 => {
                items.push(&group[start..i]);
                return items;
            }
            '}' => depth -= 1,
            ',' if depth == 0 => {
                items.push(&group[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(&group[start..]);
    items
}

fn offenders() -> BTreeSet<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut out = BTreeSet::new();
    for layer in ["ui", "features", "client", "api", "data"] {
        let mut paths = Vec::new();
        files(&root.join("src").join(layer), &mut paths);
        // This file names the forbidden paths in its own tests.
        for path in paths.into_iter().filter(|p| !p.ends_with("data/layers.rs")) {
            let named = crate_modules(&std::fs::read_to_string(&path).unwrap());
            if forbidden(layer).iter().any(|module| named.contains(*module)) {
                let relative = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
                out.insert(relative);
            }
        }
    }
    out
}

#[test]
fn views_never_reach_the_server_and_features_never_reach_the_views() {
    let found = offenders();
    let allowed: BTreeSet<String> = ALLOWED.iter().map(|s| (*s).to_owned()).collect();
    let new: Vec<_> = found.difference(&allowed).collect();
    assert!(
        new.is_empty(),
        "these files cross a layer (src/ui may not use crate::client or crate::api; src/features may not \
         use crate::ui; src/client, src/api and src/data may not use crate::features, crate::ui or \
         crate::app). Move the code to its layer instead of allowing it: {new:#?}"
    );
    let fixed: Vec<_> = allowed.difference(&found).collect();
    assert!(fixed.is_empty(), "these files keep the rule now: take them off ALLOWED: {fixed:#?}");
}

#[test]
fn the_rule_reads_paths_in_use_lines_groups_and_code() {
    let names = |s: &str| crate_modules(s).into_iter().collect::<Vec<_>>();
    assert_eq!(names("use crate::client::Entry;"), ["client"]);
    assert_eq!(names("use crate::{api::Api, jobs::{Scope, Scoped}};"), ["api", "jobs"]);
    assert_eq!(names("let t = crate::ui::bound::suffix(&[]);"), ["ui"]);
    assert_eq!(names("use crate::{\n    client,\n    cx::Cx,\n};"), ["client", "cx"]);
    assert!(names("// crate::client in a comment\nuse other_crate::client;").is_empty());
}
