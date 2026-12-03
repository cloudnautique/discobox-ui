//! Bounded line comparison for public harness configuration previews.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Same,
    Removed,
    Added,
}

pub fn compare<'a>(before: &'a str, after: &'a str) -> Option<Vec<(Change, &'a str)>> {
    if before.len() + after.len() > 256 * 1024 {
        return None;
    }
    let old: Vec<_> = (!before.is_empty()).then(|| before.split('\n')).into_iter().flatten().collect();
    let new: Vec<_> = (!after.is_empty()).then(|| after.split('\n')).into_iter().flatten().collect();
    if old.len() + new.len() > 2000 || old.len() * new.len() > 500_000 {
        return None;
    }
    let columns = new.len() + 1;
    let mut common = vec![0_u16; (old.len() + 1) * columns];
    for (a, previous) in old.iter().enumerate().rev() {
        for (b, current) in new.iter().enumerate().rev() {
            let at = a * columns + b;
            common[at] = if previous == current {
                common[at + columns + 1] + 1
            } else {
                common[at + columns].max(common[at + 1])
            };
        }
    }
    let (mut a, mut b) = (0, 0);
    let mut diff = Vec::new();
    while a < old.len() || b < new.len() {
        if a < old.len() && b < new.len() && old[a] == new[b] {
            diff.push((Change::Same, old[a]));
            a += 1;
            b += 1;
        } else if a < old.len() && (b == new.len() || common[(a + 1) * columns + b] >= common[a * columns + b + 1]) {
            diff.push((Change::Removed, old[a]));
            a += 1;
        } else {
            diff.push((Change::Added, new[b]));
            b += 1;
        }
    }
    Some(diff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_context_and_bounds_review_work() {
        assert_eq!(
            compare("one\ntwo\nthree\n", "one\nfour\nthree\n").unwrap(),
            [
                (Change::Same, "one"),
                (Change::Removed, "two"),
                (Change::Added, "four"),
                (Change::Same, "three"),
                (Change::Same, "")
            ]
        );
        let large = "line\n".repeat(1_001);
        assert!(compare(&large, &large).is_none());
    }
}
