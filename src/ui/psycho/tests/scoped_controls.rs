//! cc2:M7, P1: a control drawn for one computer's thing says which computer it is for. These
//! read the scripts, because the wrong dispatch is in the script and the model is right.

fn script(path: &str) -> String {
    let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("psycho").join(path);
    std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()))
}

#[test]
fn a_harness_cards_sign_out_names_its_computer_and_harness() {
    let cards = script("harnesses/harnesses.tsx");
    let line = cards.lines().find(|l| l.contains("sign-out")).expect("the Sign out button");
    assert!(
        line.contains("send.harnesses({ op: \"settings\"")
            && line.contains("host: c.host")
            && line.contains("id: c.id"),
        "{line}"
    );
}

#[test]
fn a_login_row_carries_its_scope_in_its_key_and_its_action() {
    let github = script("settings/github.tsx");
    for needle in ["remove\", id: a.id, scope: a.scope", "reconnect\", id: a.id, scope: a.scope"] {
        assert!(github.contains(needle), "{needle}");
    }
    assert!(github.contains("remove-${a.scope}-${a.id}${a.bind}") && github.contains("account-${a.scope}-${a.id}"));
}

#[test]
fn computers_with_the_same_name_have_rows_of_their_own() {
    let pages = script("settings/pages.tsx");
    assert!(!pages.contains("`computer-${c.name}`"), "a name is not a key");
    assert!(pages.contains("computer-${i}-${c.name}"));
}
