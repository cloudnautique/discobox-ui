use super::configs::Reply;
use super::*;
use crate::app::State;
use crate::hosts;
use crate::prefs::{Prefs, ShellLayout};

fn shell_state() -> State {
    let mut s = State::new(vec![hosts::demo()], Prefs::default());
    s.prefs.shell_layout = ShellLayout::Managers;
    s.jobs.set_inline(true);
    s.connect_all();
    for t in 0..4 {
        s.tick(f64::from(t));
    }
    s
}

#[test]
fn a_stale_harness_read_is_dropped() {
    let mut s = shell_state();
    let generation = s.host("demo").unwrap().generation();
    s.now = 9.0;
    s.update_harness(HarnessMsg::Configs(Reply {
        host: "demo".into(),
        generation: generation + 1,
        default_revision: 0,
        result: Ok((Vec::new(), None)),
    }));
    assert_eq!(s.harness_health(), Health::Ready, "an answer for an old connection changes nothing");
}

fn details(secret: serde_json::Value, rejections: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "bindings": [{"bindingId":"b","secretId":"s","use":true}],
        "secrets": [secret],
        "rejections": rejections,
    })
}

/// A saved-login secret existing is not being signed in: the evidence decides.
#[test]
fn a_saved_login_is_signed_in_only_with_evidence() {
    let now = 1_800_000_000.0;
    // `Secret.oauth`: accessTokenExpiresAt is unix milliseconds, refreshable a bool.
    let oauth = |ms: i64, refreshable: bool| serde_json::json!({"id":"s","type":"oauth","oauth":{"accessTokenExpiresAt":ms,"refreshable":refreshable}});
    let none = serde_json::json!([]);
    // An access token that hasn't expired.
    assert_eq!(login_of(&details(oauth(1_800_003_600_000, true), none.clone()), now), Login::Saved);
    // One that ran out and can't renew itself: expired. One that can renew itself says nothing
    // against the login, and nothing for it either.
    assert_eq!(login_of(&details(oauth(1_700_000_000_000, false), none.clone()), now), Login::Expired);
    assert_eq!(login_of(&details(oauth(1_700_000_000_000, true), none.clone()), now), Login::Unknown);
    // Seconds are not milliseconds: a seconds value reads as 1970, long expired.
    assert_eq!(login_of(&details(oauth(1_800_003_600, false), none.clone()), now), Login::Expired);
    // A secret that says nothing about itself proves nothing; 0 is "unknown" too.
    let bare = serde_json::json!({"id":"s","type":"oauth"});
    assert_eq!(login_of(&details(bare.clone(), none.clone()), now), Login::Unknown);
    assert_eq!(login_of(&details(oauth(0, true), none.clone()), now), Login::Unknown);
    // The server's own record that it refused the secret wins over a token that still looks
    // valid: any of the schema's three reasons.
    for reason in ["unrefreshable", "refresh-failed", "rejected-after-refresh"] {
        let rejections = serde_json::json!([{"secretId":"s","reason":reason,"host":"api.example.com"}]);
        assert_eq!(login_of(&details(oauth(1_800_003_600_000, true), rejections), now), Login::Refused, "{reason}");
    }
    // A rejection of some other secret doesn't count against this one.
    let other = serde_json::json!([{"secretId":"elsewhere","reason":"refresh-failed"}]);
    assert_eq!(login_of(&details(oauth(1_800_003_600_000, true), other), now), Login::Saved);
    // Nothing bound: not signed in. A token that isn't a login is a credential.
    assert_eq!(login_of(&serde_json::json!({"bindings":[],"secrets":[]}), now), Login::NotSignedIn);
    let key = serde_json::json!({"id":"s","type":"token"});
    assert_eq!(login_of(&details(key, none), now), Login::Credential);
    // The words.
    assert_eq!(Login::Expired.title(), "Saved login \u{b7} expired");
    assert_eq!(Login::Refused.title(), "Sign-in refused");
    assert!(Login::Expired.needs_sign_in() && Login::Refused.needs_sign_in() && !Login::Saved.needs_sign_in());
}

/// cc2:M3, cx2:t3. A configuration read that began before *Make default* was answered can't put
/// the old default back, whichever order the two answers land in.
#[test]
fn an_older_read_cannot_undo_a_make_default() {
    let mut s = shell_state();
    let configs = s.harness.configs("demo").and_then(|c| c.configs().clone()).expect("read");
    let current = s.harness.configs("demo").and_then(|c| c.default().clone());
    let other = configs
        .iter()
        .find(|c| c.configured != Some(false) && Some(&c.id) != current.as_ref())
        .map(|c| c.id.clone())
        .expect("a second harness to make default");
    s.make_default_harness("demo", &other);
    s.tick(10.0);
    assert_eq!(s.harness.configs("demo").and_then(|c| c.default().clone()), Some(other.clone()));
    let generation = s.host("demo").unwrap().generation();
    s.update_harness(HarnessMsg::Configs(Reply {
        host: "demo".into(),
        generation,
        default_revision: 0,
        result: Ok((configs, current)),
    }));
    assert_eq!(
        s.harness.configs("demo").and_then(|c| c.default().clone()),
        Some(other),
        "a read begun before the answer is older than it"
    );
}
