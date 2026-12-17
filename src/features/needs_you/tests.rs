use super::*;

fn entry(id: &str, at: Option<f64>) -> Entry {
    Entry { key: Key { host: "demo".into(), kind: "credential".into(), id: id.into() }, box_id: "b".into(), at }
}

fn listed(rows: &[(&str, Option<&str>, &str, Option<f64>)]) -> Vec<(String, Option<String>, Entry)> {
    rows.iter().map(|(host, m, id, at)| (host.to_string(), m.map(str::to_owned), entry(id, *at))).collect()
}

fn ids(groups: &[Group]) -> Vec<Vec<&str>> {
    groups.iter().map(|g| g.entries.iter().map(|e| e.key.id.as_str()).collect()).collect()
}

#[test]
fn groups_go_by_their_longest_wait_and_entries_oldest_first() {
    let groups = arrange(listed(&[
        ("demo", Some("web"), "w1", Some(300.0)),
        ("demo", Some("tf"), "t2", Some(500.0)),
        ("demo", None, "n1", Some(400.0)),
        ("demo", Some("tf"), "t1", Some(100.0)),
    ]));
    assert_eq!(ids(&groups), [vec!["t1", "t2"], vec!["w1"], vec!["n1"]]);
    assert_eq!(groups[0].manager.as_deref(), Some("tf"));
}

#[test]
fn a_manager_on_two_computers_is_two_groups_and_unknown_times_wait_least() {
    let groups = arrange(listed(&[
        ("lab", Some("m"), "a", None),
        ("demo", Some("m"), "b", Some(10.0)),
        ("demo", Some("m"), "c", None),
        ("demo", Some("m"), "d", Some(5.0)),
    ]));
    assert_eq!(ids(&groups), [vec!["d", "b", "c"], vec!["a"]]);
    assert_eq!(groups[1].host, "lab");
}

#[test]
fn a_new_entry_joins_at_its_place() {
    let before = arrange(listed(&[("demo", None, "a", Some(1.0)), ("demo", None, "c", Some(3.0))]));
    let after = arrange(listed(&[
        ("demo", None, "a", Some(1.0)),
        ("demo", None, "c", Some(3.0)),
        ("demo", None, "b", Some(2.0)),
    ]));
    assert_eq!(ids(&before), [vec!["a", "c"]]);
    assert_eq!(ids(&after), [vec!["a", "b", "c"]]);
}
