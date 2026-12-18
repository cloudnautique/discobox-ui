//! A box's name without the live status the server writes into it (docs/design/act5/SPEC.md,
//! Rule 3): *Review PR: Running tests* is the box *Review PR*, running tests.
//!
//! The server should send the status as its own field beside a stable `displayName`. Until it
//! does, this splits only at endings it is known to write, and never at any other colon:
//! *Review PR #93: new-shell follow-ups* is a name. Renaming still shows and saves the full
//! stored name (`Sandbox::title`).

/// The name to show, and the live status that came with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub name: String,
    /// *Running tests*, *3 monitors still running*.
    pub doing: Option<String>,
}

/// Endings the server writes after a box's name, each after `": "`.
const VERBS: [&str; 3] = ["Running ", "Writing ", "Reading "];

pub fn shown(stored: &str) -> Shown {
    // Bidi controls go first (`Sandbox::title` drops them too): a name can't reorder its row.
    let stored = &*crate::model::without_bidi(stored);
    // A spinner frame in front: Braille patterns, U+2800–U+28FF, and the spaces after them.
    let name = stored.trim_start_matches(|c: char| ('\u{2800}'..='\u{28FF}').contains(&c)).trim_start();
    // A name that is only a spinner keeps what was stored: never an empty name.
    if name.is_empty() {
        return Shown { name: stored.to_owned(), doing: None };
    }
    // The first known ending wins: a status can itself hold a colon (*Running cd /work: …*).
    let mut at = 0;
    while let Some(found) = name[at..].find(": ") {
        let split = at + found;
        let (head, tail) = (&name[..split], &name[split + 2..]);
        if !head.trim().is_empty() && is_status(tail) {
            return Shown { name: head.trim_end().to_owned(), doing: Some(tail.trim().to_owned()) };
        }
        at = split + 2;
    }
    Shown { name: name.to_owned(), doing: None }
}

fn is_status(tail: &str) -> bool {
    if VERBS.iter().any(|v| tail.starts_with(v)) || tail.starts_with("answer: ") {
        return true;
    }
    // *N monitor(s) still running*, and nothing after it.
    let mut words = tail.trim_end().split(' ');
    matches!(
        (words.next(), words.next(), words.next(), words.next(), words.next()),
        (Some(n), Some("monitor" | "monitors"), Some("still"), Some("running"), None)
            if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_that_is_only_a_spinner_is_never_empty() {
        assert_eq!(shown("\u{280b}").name, "\u{280b}");
        assert_eq!(shown("\u{280b}  ").name, "\u{280b}  ");
    }

    fn split(s: &str) -> (String, Option<String>) {
        let s = shown(s);
        (s.name, s.doing)
    }

    #[test]
    fn known_endings_are_status() {
        assert_eq!(
            split("Build the new shell: Running tests"),
            ("Build the new shell".into(), Some("Running tests".into()))
        );
        assert_eq!(split("Docs: Writing README.md"), ("Docs".into(), Some("Writing README.md".into())));
        assert_eq!(split("Audit: Reading src/app.rs"), ("Audit".into(), Some("Reading src/app.rs".into())));
        assert_eq!(split("Triage: answer: yes, go ahead"), ("Triage".into(), Some("answer: yes, go ahead".into())));
        assert_eq!(
            split("Watch CI: 3 monitors still running"),
            ("Watch CI".into(), Some("3 monitors still running".into()))
        );
        assert_eq!(
            split("Watch CI: 1 monitor still running"),
            ("Watch CI".into(), Some("1 monitor still running".into()))
        );
    }

    #[test]
    fn other_colons_are_part_of_the_name() {
        assert_eq!(split("Review PR #93: new-shell follow-ups"), ("Review PR #93: new-shell follow-ups".into(), None));
        assert_eq!(split("Fix: Runner flakes"), ("Fix: Runner flakes".into(), None), "a verb needs its space");
        assert_eq!(
            split("Watch: 3 monitors still running late"),
            ("Watch: 3 monitors still running late".into(), None)
        );
        assert_eq!(split("Watch: many monitors still running"), ("Watch: many monitors still running".into(), None));
        assert_eq!(split(": Running tests"), (": Running tests".into(), None), "never an empty name");
    }

    #[test]
    fn the_first_known_ending_wins_and_a_name_colon_is_kept() {
        assert_eq!(
            split("Review PR #93: new-shell follow-ups: Running cd /work: make"),
            ("Review PR #93: new-shell follow-ups".into(), Some("Running cd /work: make".into()))
        );
    }

    #[test]
    fn a_leading_spinner_goes() {
        assert_eq!(split("\u{280B} Framework bump"), ("Framework bump".into(), None));
        assert_eq!(
            split("\u{2819}\u{2838}  Framework bump: Running a command"),
            ("Framework bump".into(), Some("Running a command".into()))
        );
        assert_eq!(split("Framework \u{280B} bump"), ("Framework \u{280B} bump".into(), None), "only in front");
    }
}
