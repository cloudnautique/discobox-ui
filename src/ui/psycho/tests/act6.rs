//! Act 6's foundation: every lane has its area, view and scene list, and each is reachable now.
//! A manager opens on its chat; asks and the Tasks page have their own tests (`tests/asks.rs`,
//! `tests/taskboard.rs`).

use super::*;
use crate::features::shell::ManagerTab;

#[test]
fn a_manager_opens_on_its_chat() {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::managers_scene(&mut s, Some("demo-manager"));
    assert_eq!(s.manager_tab(), ManagerTab::Chat);
    // Its tabs are Chat and Reports: the others went to the pane, or went.
    for gone in ["terminal", "files", "overview", "jobs"] {
        let text = format!(r#"{{"type":"managers","action":{{"op":"tab","tab":"{gone}"}}}}"#);
        assert!(Action::decode(&json(&text)).is_err(), "{gone}");
    }
    let text = r#"{"type":"managers","action":{"op":"tab","tab":"reports"}}"#;
    crate::ui::psycho::apply(&mut s, Action::decode(&json(text)).unwrap(), None);
    assert_eq!(s.manager_tab(), ManagerTab::Reports);
    let text = r#"{"type":"managers","action":{"op":"tab","tab":"chat"}}"#;
    crate::ui::psycho::apply(&mut s, Action::decode(&json(text)).unwrap(), None);
    assert_eq!(s.manager_tab(), ManagerTab::Chat);
}
