//! Which managers get a card on Home and in what order (Act 5 SPEC, rule 4). Order and card-or-line
//! are decided when Home opens, and change during a visit only when a manager starts to need you,
//! or a manager comes or goes. A report read after Home opened gives its manager a card, in place.

use std::collections::HashSet;

/// Up to this many managers, every one has a card.
pub const ALL_CARDS: usize = 3;

/// A manager's host and box id.
pub type Key = (String, String);

/// What decides a manager's place, read from the state when Home is built.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    pub key: Key,
    /// The display name: the order inside each group.
    pub name: String,
    /// It, or one of its workers, waits for you or has a request.
    pub needs: bool,
    /// It, or one of its workers, is working.
    pub working: bool,
    /// It wrote a report since the last visit.
    pub reported: bool,
}

/// The order Home shows managers in, and which of them are cards.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arrangement {
    pub order: Vec<Key>,
    pub cards: HashSet<Key>,
    /// Those that needed you when this was decided or last checked.
    needing: HashSet<Key>,
}

impl Arrangement {
    /// Whether a manager has a card; one not arranged yet has.
    pub fn card(&self, key: &Key) -> bool {
        self.cards.contains(key) || !self.order.contains(key)
    }
}

fn group(f: &Facts) -> u8 {
    if f.needs {
        0
    } else if f.working {
        1
    } else {
        2
    }
}

/// Decides afresh: needs you, then working, then the rest, by name inside each. With more than
/// `ALL_CARDS`, only the active (needs you, working, or reported) get cards.
fn fresh(facts: &[Facts]) -> Arrangement {
    let mut sorted: Vec<&Facts> = facts.iter().collect();
    sorted.sort_by(|a, b| group(a).cmp(&group(b)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    let few = facts.len() <= ALL_CARDS;
    Arrangement {
        order: sorted.iter().map(|f| f.key.clone()).collect(),
        cards: sorted.iter().filter(|f| few || f.needs || f.working || f.reported).map(|f| f.key.clone()).collect(),
        needing: facts.iter().filter(|f| f.needs).map(|f| f.key.clone()).collect(),
    }
}

/// Keeps `before` unless a manager came, went or started to need you. A manager whose report was
/// read since (its folder is read after Home opens) gets a card where it stands.
pub fn arrange(before: Option<&Arrangement>, facts: &[Facts]) -> Arrangement {
    let Some(before) = before else { return fresh(facts) };
    let now: HashSet<&Key> = facts.iter().map(|f| &f.key).collect();
    let same_set = now.len() == before.order.len() && before.order.iter().all(|k| now.contains(k));
    let started = facts.iter().any(|f| f.needs && !before.needing.contains(&f.key));
    if !same_set || started {
        return fresh(facts);
    }
    let mut cards = before.cards.clone();
    cards.extend(facts.iter().filter(|f| f.reported).map(|f| f.key.clone()));
    Arrangement {
        order: before.order.clone(),
        cards,
        needing: facts.iter().filter(|f| f.needs).map(|f| f.key.clone()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(name: &str, needs: bool, working: bool, reported: bool) -> Facts {
        Facts { key: ("h".into(), name.into()), name: name.into(), needs, working, reported }
    }

    fn names(a: &Arrangement) -> Vec<&str> {
        a.order.iter().map(|k| k.1.as_str()).collect()
    }

    #[test]
    fn up_to_three_managers_are_all_cards() {
        let a = arrange(None, &[f("c", false, false, false), f("a", false, false, false), f("b", false, false, false)]);
        assert_eq!(names(&a), ["a", "b", "c"]);
        assert_eq!(a.cards.len(), 3);
    }

    #[test]
    fn with_four_or_more_only_the_active_are_cards_needs_you_first() {
        let a = arrange(
            None,
            &[
                f("docs", false, false, false),
                f("web", false, true, false),
                f("tf", true, false, false),
                f("qa", false, false, true),
                f("rel", false, false, false),
            ],
        );
        assert_eq!(names(&a), ["tf", "web", "docs", "qa", "rel"]);
        let cards: Vec<&str> = a.order.iter().filter(|k| a.card(k)).map(|k| k.1.as_str()).collect();
        assert_eq!(cards, ["tf", "web", "qa"]);
    }

    #[test]
    fn all_quiet_are_all_lines() {
        let quiet: Vec<Facts> = ["a", "b", "c", "d"].iter().map(|n| f(n, false, false, false)).collect();
        assert!(arrange(None, &quiet).cards.is_empty());
    }

    #[test]
    fn a_manager_that_stops_or_starts_working_keeps_its_place() {
        let first = arrange(
            None,
            &[
                f("a", false, true, false),
                f("b", false, false, false),
                f("c", false, false, false),
                f("d", false, false, false),
            ],
        );
        let later = arrange(
            Some(&first),
            &[
                f("a", false, false, false),
                f("b", false, false, false),
                f("c", false, false, false),
                f("d", false, true, false),
            ],
        );
        assert_eq!(later, first);
    }

    #[test]
    fn a_manager_that_starts_to_need_you_moves_up_and_gets_a_card() {
        let facts = |d: bool| {
            [
                f("a", false, true, false),
                f("b", false, false, false),
                f("c", false, false, false),
                f("d", d, false, false),
            ]
        };
        let first = arrange(None, &facts(false));
        assert!(!first.card(&("h".into(), "d".into())));
        let later = arrange(Some(&first), &facts(true));
        assert_eq!(names(&later), ["d", "a", "b", "c"]);
        assert!(later.card(&("h".into(), "d".into())));
        // Still needing you on the next build changes nothing; neither does no longer needing you.
        assert_eq!(arrange(Some(&later), &facts(true)), later);
        assert_eq!(arrange(Some(&later), &facts(false)).order, later.order);
    }

    #[test]
    fn a_report_read_after_home_opened_gives_a_card_in_place() {
        let facts = |c: bool| {
            [
                f("a", false, true, false),
                f("b", false, false, false),
                f("c", false, false, c),
                f("d", false, false, false),
            ]
        };
        let first = arrange(None, &facts(false));
        let c: Key = ("h".into(), "c".into());
        assert!(!first.card(&c));
        let later = arrange(Some(&first), &facts(true));
        assert!(later.card(&c), "the report gives it a card");
        assert_eq!(later.order, first.order, "where it stood");
        assert!(!later.card(&("h".into(), "b".into())));
    }

    #[test]
    fn a_new_manager_rearranges() {
        let first = arrange(None, &[f("b", false, false, false)]);
        let later = arrange(Some(&first), &[f("b", false, false, false), f("a", false, false, false)]);
        assert_eq!(names(&later), ["a", "b"]);
    }
}
