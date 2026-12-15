//! `--classic` and `--new-shell` chose a window that no longer exists. Launchers (`open
//! Discobox.app --args --new-shell`) and scripts still pass them: they are accepted and ignored.

use std::process::Command;

fn windows_with(flags: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_discobox"))
        .arg("--demo")
        .args(flags)
        .arg("--list-windows")
        // Never a real server, whatever the environment holds.
        .env("DISCOBOX_SERVER", "http://127.0.0.1:9")
        .output()
        .expect("the binary runs");
    assert!(out.status.success(), "{flags:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn the_retired_window_flags_are_accepted_and_ignored() {
    let plain = windows_with(&[]);
    assert!(plain.lines().any(|w| w == "main"), "{plain}");
    for flags in [&["--classic"][..], &["--new-shell"], &["--classic", "--new-shell"]] {
        assert_eq!(windows_with(flags), plain, "{flags:?} changed what launches");
    }
}
