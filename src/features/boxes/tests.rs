use super::*;

#[test]
fn archive_and_purge_are_never_asked_for_without_a_confirmation() {
    let target = BoxRef::new("local", "demo-ui");
    for action in [Action::Archive, Action::Purge] {
        assert!(destroy::request("p", &target, action, None).is_none(), "{}", action.id());
        assert!(
            destroy::request("p", &target, action, Some(&Confirmed::automatic(Reason::SignIn, "demo-ui"))).is_some()
        );
    }
    for action in [Action::Start, Action::Stop, Action::Restore, Action::Rename] {
        assert!(destroy::request("p", &target, action, None).is_some(), "{}", action.id());
    }
    assert_eq!(Reason::ALL.len(), 3, "the sanctioned automatic cases are listed in one place");
}

/// No file but the destructive module builds the archive or purge request.
#[test]
fn only_the_destructive_module_builds_an_archive_or_purge_request() {
    fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }
    let mut files = Vec::new();
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    let needles = [".action(\"archive\")", ".action(\"purge\")"];
    let offenders: Vec<_> = files
        .iter()
        .filter(|p| {
            let s = p.to_string_lossy();
            !s.contains("/client/")
                && !s.contains("/tests/") // only compiled under `#[cfg(test)] mod tests;`
                && !s.ends_with("boxes/tests.rs") && !s.ends_with("boxes/destroy.rs")
        })
        .filter(|p| {
            let text = std::fs::read_to_string(p).unwrap();
            // Code before a file's test module only.
            let code = text.split("#[cfg(test)]").next().unwrap_or("");
            needles.iter().any(|n| code.contains(n))
        })
        .collect();
    assert!(offenders.is_empty(), "archive/purge requests built outside destroy.rs: {offenders:?}");
}

#[test]
fn an_automatic_confirmation_covers_the_one_box_the_ledger_vouched_for() {
    let (mine, other) = (BoxRef::new("local", "mine"), BoxRef::new("local", "other"));
    let c = Confirmed::automatic(Reason::GettingStarted, "mine");
    assert!(destroy::request("p", &mine, Action::Archive, Some(&c)).is_some());
    assert!(destroy::request("p", &other, Action::Archive, Some(&c)).is_none(), "not another box");
}
