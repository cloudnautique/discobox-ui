use super::*;

#[test]
fn only_paths_inside_the_repository_are_copied() {
    assert_eq!(crate::features::onboarding::safe_relative("./roles/x.json"), Some("roles/x.json"));
    assert_eq!(crate::features::onboarding::safe_relative("manager.yaml"), Some("manager.yaml"));
    for bad in [
        "../x",
        "/etc/passwd",
        "a/../b",
        "",
        "a//b",
        "..\\x",
        "a\\b",
        "C:\\Windows\\x",
        "C:/x",
        "c:x",
        "a/b\0c",
        "a/\nb",
        "//server/share/x",
        ".git/config",
        ".git/hooks/pre-commit",
        "sub/.git/hooks/x",
        ".GIT/config",
        ".github/workflows/ci.yml",
        "x/.Github/Workflows/y.yml",
    ] {
        assert_eq!(crate::features::onboarding::safe_relative(bad), None, "{bad:?}");
    }
    // Other dot-files, and a name that only starts with .git, are ordinary.
    for ok in [".github/CODEOWNERS", ".gitignore", ".gitattributes", "roles/.githooks/x"] {
        assert_eq!(crate::features::onboarding::safe_relative(ok), Some(ok), "{ok:?}");
    }
    assert!(crate::features::onboarding::copy_problem(".git/config").is_some_and(|w| w.contains(".git")));
    assert!(
        crate::features::onboarding::copy_problem(".github/workflows/ci.yml").is_some_and(|w| w.contains("workflow"))
    );
}

/// The agent's words for the name and the job are cleaned and capped where they are read.
#[test]
fn the_name_and_job_are_cleaned_and_capped() {
    let long = "x".repeat(1000);
    let json = serde_json::json!({"name": format!("\u{202E}my\u{7}manager{long}"), "repo": "a/b", "job": format!("do\n{long}")});
    let p = Proposal::parse(&json.to_string()).unwrap();
    assert!(
        p.name.starts_with("mymanager") && p.name.chars().count() == crate::features::onboarding::NAME_LIMIT,
        "{}",
        p.name
    );
    assert!(p.job.starts_with("do") && p.job.chars().count() == crate::features::onboarding::JOB_LIMIT);
    assert!(!p.name.chars().chain(p.job.chars()).any(|c| c.is_control() || c == '\u{202E}'));
}

#[test]
fn staged_files_live_in_a_private_unpredictable_folder_that_goes_with_them() {
    let stage = || {
        crate::features::onboarding::Staged::new(
            crate::features::onboarding::stage_dir().unwrap(),
            vec!["roles/x.json".into()],
        )
    };
    let (a, b) = (stage(), stage());
    assert_ne!(a.path(), b.path(), "every staging gets its own folder");
    std::fs::create_dir_all(a.path().join("roles")).unwrap();
    std::fs::write(a.path().join("roles/x.json"), "{}").unwrap();
    // Not the name an earlier build used, which another user could have planted a link at.
    assert!(!a.path().ends_with("discobox-onboarding-demo-api"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(a.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o700, "only this user can open it");
    }
    // The folder goes when the last copy does, with no call to clean it up.
    let (pa, pb) = (a.path().to_path_buf(), b.path().to_path_buf());
    let copy = a.clone();
    drop(a);
    assert!(pa.exists(), "a copy in use keeps it");
    drop(copy);
    assert!(!pa.exists(), "the last drop removes it");
    // Unless it is kept for the person, after a copy that failed.
    let kept = b.keep();
    drop(b);
    assert_eq!(kept, pb);
    assert!(pb.exists(), "a kept folder stays");
    std::fs::remove_dir_all(pb).unwrap();
}

/// Everything the agent listed arrives whole and unaltered, and anything that can't makes the
/// staging fail by name instead of leaving a partial set behind.
#[test]
fn staging_copies_every_listed_file_whole_or_fails_by_name() {
    use crate::client::DemoClient;
    let client: crate::client::SharedClient = Arc::new(DemoClient::new(false));
    let access = || crate::features::files::transfer::Access {
        client: client.clone(),
        project: "demo".into(),
        sandbox: "demo-manager".into(),
        progress: Arc::new(|_| {}),
    };
    let rt = crate::net::transport::runtime();
    // What the agent left in its box: text, bytes that aren't text, and one over the old
    // 256,000-byte preview limit.
    let big: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let binary = vec![0u8, 255, 128, 1, 0, 200];
    let local = tempfile::tempdir().unwrap();
    for (name, bytes) in
        [("manager.yaml", b"name: m\n".to_vec()), ("big.bin", big.clone()), ("bin.dat", binary.clone())]
    {
        std::fs::write(local.path().join(name), bytes).unwrap();
    }
    rt.block_on(async {
        for dir in ["~/.discobox", "~/.discobox/proposals", crate::features::onboarding::FILES_DIR] {
            access().mkdir_for_test(dir).await.unwrap();
        }
        let files = ["manager.yaml", "big.bin", "bin.dat"].map(|n| local.path().join(n)).to_vec();
        access().upload(files, crate::features::onboarding::FILES_DIR, false).await.unwrap();
    });
    let listed: Vec<String> = ["manager.yaml", "big.bin", "bin.dat"].map(String::from).to_vec();
    let staged = rt.block_on(crate::features::onboarding::stage_files(access(), &listed)).unwrap().unwrap();
    assert_eq!(staged.files, listed);
    assert_eq!(std::fs::read(staged.path().join("big.bin")).unwrap(), big, "a large file is whole");
    assert_eq!(std::fs::read(staged.path().join("bin.dat")).unwrap(), binary, "bytes are not made text");
    assert_eq!(std::fs::read_to_string(staged.path().join("manager.yaml")).unwrap(), "name: m\n");
    let folder = staged.path().to_path_buf();

    // One listed file is missing: nothing is staged, the file is named, and the folder is gone.
    let mut with_missing = listed.clone();
    with_missing.push("gone.md".into());
    let e = rt
        .block_on(crate::features::onboarding::stage_files(access(), &with_missing))
        .expect_err("a missing file fails");
    assert!(e.message.contains("gone.md"), "{}", e.message);
    // So is a path that isn't plain.
    let e = rt
        .block_on(crate::features::onboarding::stage_files(access(), &["../x".into()]))
        .expect_err("an unsafe path fails");
    assert!(e.message.contains("../x"), "{}", e.message);
    drop(staged);
    assert!(!folder.exists());
}

/// The edited files go where the manager's source was checked out, which the source layer
/// names in lowercase (`Manager_Config` is `/workspace/manager-config`).
#[test]
fn edited_files_go_to_the_checkout_the_source_layer_made() {
    let url = "https://github.com/acme/Manager_Config.git";
    assert_eq!(crate::features::onboarding::checkout_dir(None, Some(url)), "/workspace/manager-config");
    assert_eq!(
        crate::features::onboarding::checkout_dir(None, Some("acme/Manager_Config/")),
        "/workspace/manager-config"
    );
    // What the box recorded wins.
    let recorded = serde_json::json!({"destination": {"directory": "/workspace/elsewhere"}});
    assert_eq!(crate::features::onboarding::checkout_dir(Some(&recorded), Some(url)), "/workspace/elsewhere");
    // A recorded directory outside the workspace is not trusted.
    let wild = serde_json::json!({"destination": {"directory": "/etc"}});
    assert_eq!(crate::features::onboarding::checkout_dir(Some(&wild), Some(url)), "/workspace/manager-config");
    assert_eq!(crate::features::onboarding::checkout_dir(None, None), "/workspace/manager");
}

/// sec:t28: a folder on the way to a listed file that isn't a plain folder (a link, here a file
/// standing where the folder should be) refuses the whole staging; a real folder is fine.
#[test]
fn a_listed_file_under_something_that_is_not_a_plain_folder_is_refused() {
    use crate::client::DemoClient;
    use std::sync::Arc;
    let client: crate::client::SharedClient = Arc::new(DemoClient::new(false));
    let access = || crate::features::files::transfer::Access {
        client: client.clone(),
        project: "demo".into(),
        sandbox: "demo-manager".into(),
        progress: Arc::new(|_| {}),
    };
    let rt = crate::net::transport::runtime();
    let local = tempfile::tempdir().unwrap();
    std::fs::write(local.path().join("sub"), b"x").unwrap();
    std::fs::write(local.path().join("a.md"), b"a").unwrap();
    let files_dir = crate::features::onboarding::FILES_DIR;
    rt.block_on(async {
        for dir in ["~/.discobox", "~/.discobox/proposals", files_dir, &format!("{files_dir}/notes")] {
            access().mkdir_for_test(dir).await.unwrap();
        }
        access().upload(vec![local.path().join("sub")], files_dir, false).await.unwrap();
        access().upload(vec![local.path().join("a.md")], &format!("{files_dir}/notes"), false).await.unwrap();
    });
    let refused = rt.block_on(crate::features::onboarding::stage_files(access(), &["sub/x.md".into()])).unwrap_err();
    assert!(refused.message.contains("sub isn’t a plain folder"), "{}", refused.message);
    let fine = rt.block_on(crate::features::onboarding::stage_files(access(), &["notes/a.md".into()]));
    assert!(fine.unwrap().is_some(), "a real folder is fine");
}
