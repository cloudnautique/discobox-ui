//! P3: a held press can't land on something else.
//!
//! Rune resolves a press at its path and sends the CURRENT handler on release, so a control that
//! confirms something (Allow once, Deny, Review, Recognise, Create it, Reconnect, Remove) has a key
//! that includes what it was drawn for. A redraw with different content changes the key, and the
//! press that began on the old one is dropped. This is the one helper that makes the suffix; the
//! scripted views take it from their model (`bind`), the Rust views call it.

/// A key suffix (`~` and 16 hex digits) that changes whenever any of `parts` does. Parts are
/// length-prefixed, so no choice of text can make two different lists hash alike by moving a
/// separator.
pub fn suffix(parts: &[&str]) -> String {
    // FNV-1a over `len:part` for each part.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |bytes: &[u8]| {
        for b in bytes {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    for part in parts {
        eat(part.len().to_string().as_bytes());
        eat(b":");
        eat(part.as_bytes());
    }
    format!("~{hash:016x}")
}

/// A key part that follows a secret (a pasted token) without being derived from it by anyone else:
/// keyed with a random per-process key, so it can't be used to test guesses, and it is never saved.
pub fn secret_part(secret: &str) -> String {
    use std::hash::BuildHasher;
    static KEY: std::sync::OnceLock<std::collections::hash_map::RandomState> = std::sync::OnceLock::new();
    let state = KEY.get_or_init(std::collections::hash_map::RandomState::new);
    format!("{}:{:016x}", secret.len(), state.hash_one(secret))
}

#[cfg(test)]
mod tests {
    use super::suffix;

    #[test]
    fn the_suffix_follows_every_part_and_cannot_be_forged_by_moving_a_separator() {
        assert_eq!(suffix(&["a", "b"]), suffix(&["a", "b"]));
        assert_ne!(suffix(&["a", "b"]), suffix(&["a", "c"]));
        assert_ne!(suffix(&["ab", "c"]), suffix(&["a", "bc"]));
        assert_ne!(suffix(&["a|b", "c"]), suffix(&["a", "b|c"]));
        assert_ne!(suffix(&["a\u{2}b"]), suffix(&["a", "b"]));
        assert!(suffix(&[]).starts_with('~'));
    }

    /// One Allow button for request `shown`, keyed by it or (`bound: false`) with a fixed key.
    struct Ask {
        shown: &'static str,
        bound: bool,
        allowed: Vec<&'static str>,
    }

    /// Presses Allow on request "a", swaps in "b" while the button is down, lets go, and returns
    /// what was allowed.
    fn allowed_by_a_press_held_across_a_redraw(bound: bool) -> Vec<&'static str> {
        let view = |s: &Ask, _: &mut rune::Cx<Ask>| {
            let shown = s.shown;
            let key = if s.bound { format!("allow{}", suffix(&[shown])) } else { "allow".to_string() };
            rune::col().child(rune::col().key(key).w(200.0).h(80.0).on_press(move |s: &mut Ask| s.allowed.push(shown)))
        };
        let ask = Ask { shown: "a", bound, allowed: Vec::new() };
        let mut rt = rune::Runtime::new(ask, view, (200.0, 80.0), rune::Env::new(true, 1.0));
        rt.frame(0.0);
        rt.pointer_down(100.0, 40.0);
        rt.frame(0.01);
        rt.state.shown = "b";
        rt.invalidate();
        rt.frame(0.02);
        rt.pointer_up(100.0, 40.0);
        rt.frame(0.03);
        rt.state.allowed
    }

    /// What P3 rests on, checked against the Rune we are pinned to. If the first half fails, Rune
    /// changed which handler a release runs: reread docs/REVIEW.md before touching the keys.
    #[test]
    fn rune_sends_a_release_to_the_current_handler_and_drops_it_when_the_key_is_gone() {
        assert_eq!(allowed_by_a_press_held_across_a_redraw(false), ["b"], "a fixed key hits the new request");
        assert!(allowed_by_a_press_held_across_a_redraw(true).is_empty(), "a bound key drops the held press");
    }
}
