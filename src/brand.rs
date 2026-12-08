//! Which app this binary is: Discobox, or Discobox UI Next (`--features next-app`).
//!
//! Next is the onboarding prototype packaged to run beside Discobox on the same Mac. It has its
//! own name, bundle id, config folder and keychain entry, opens no `discobox://` links, and
//! starts on sample data unless it is asked for a real server with `--live`
//! (docs/design/onboarding/NEXT.md).

/// This is the Discobox UI Next build.
pub const NEXT: bool = cfg!(feature = "next-app");

/// The app's name: window title, menus, messages.
pub const NAME: &str = if NEXT { "Discobox UI Next" } else { "Discobox" };

/// The bundle id on macOS and the desktop-entry id on Linux. It also keys single-instance.
pub const APP_ID: &str = if NEXT { "ai.discobox.Rune.next" } else { "ai.discobox.Rune" };

/// The folder under the config home for `desktop.json`, `servers.json` and `client.yaml`.
/// Discobox shares `discobox` with the CLI; Next keeps to its own, so it can't change either.
pub const CONFIG_DIR: &str = if NEXT { "discobox-ui-next" } else { "discobox" };

/// The OS credential store entry for the desktop's Iroh identity.
pub const IDENTITY_SERVICE: &str = if NEXT { "ai.discobox.Rune.next.iroh" } else { "ai.discobox.desktop.iroh" };

/// Whether the app handles `discobox://` box links. Next leaves them to Discobox.
pub const BOX_LINKS: bool = !NEXT;

/// Whether to run on built-in sample data. Next does unless `--live` is given; Discobox only
/// with `--demo` or `DISCOBOX_DEMO`.
pub fn demo(args: &[String], demo_env: bool) -> bool {
    let asked = args.iter().any(|a| a == "--demo") || demo_env;
    if NEXT { asked || !args.iter().any(|a| a == "--live") } else { asked }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| a.to_string()).collect()
    }

    #[test]
    fn demo_is_asked_for_in_discobox_and_the_default_in_next() {
        assert!(demo(&args(&["discobox", "--demo"]), false));
        assert!(demo(&args(&["discobox"]), true));
        assert_eq!(demo(&args(&["discobox"]), false), NEXT);
        assert!(!demo(&args(&["discobox", "--live"]), false));
        assert!(demo(&args(&["discobox", "--live", "--demo"]), false), "--demo wins");
    }

    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn next_never_shares_discobox_identity_or_config() {
        if NEXT {
            assert_ne!(APP_ID, "ai.discobox.Rune");
            assert_ne!(CONFIG_DIR, "discobox");
            assert_ne!(IDENTITY_SERVICE, "ai.discobox.desktop.iroh");
            assert!(!BOX_LINKS);
        }
    }
}
