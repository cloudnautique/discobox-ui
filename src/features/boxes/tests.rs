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

#[test]
fn an_automatic_confirmation_covers_the_one_box_the_ledger_vouched_for() {
    let (mine, other) = (BoxRef::new("local", "mine"), BoxRef::new("local", "other"));
    let c = Confirmed::automatic(Reason::GettingStarted, "mine");
    assert!(destroy::request("p", &mine, Action::Archive, Some(&c)).is_some());
    assert!(destroy::request("p", &other, Action::Archive, Some(&c)).is_none(), "not another task");
}
