//! Act 6's foundation: every lane has its area, view and scene list, and none of it is reachable
//! yet: a lane's action decodes to nothing, the manager's Chat tab can't be opened, and nothing
//! opens the Tasks page.

use super::*;
use crate::features::shell::{ManagerTab, Page};

#[test]
fn the_lanes_actions_are_empty() {
    for area in ["chat", "asks", "taskboard"] {
        let text = format!(r#"{{"type":"{area}","action":{{"op":"open"}}}}"#);
        assert!(Action::decode(&json(&text)).is_err(), "{area} took an action");
        let text = format!(r#"{{"type":"{area}","action":{{}}}}"#);
        assert!(Action::decode(&json(&text)).is_err(), "{area} took an empty action");
    }
}

#[test]
fn the_chat_tab_cannot_be_opened_yet() {
    let mut s = State::new(vec![crate::hosts::demo()], Default::default());
    crate::scenes::managers_scene(&mut s, Some("demo-manager"));
    for tab in [ManagerTab::Terminal, ManagerTab::Overview] {
        s.set_manager_tab(tab);
        let files = s.view().files_visible;
        s.set_manager_tab(ManagerTab::Chat);
        assert_eq!((s.manager_tab(), s.view().files_visible), (tab, files), "from {tab:?}");
        let text = r#"{"type":"managers","action":{"op":"tab","tab":"chat"}}"#;
        crate::ui::psycho::apply(&mut s, Action::decode(&json(text)).unwrap(), None);
        assert_eq!(s.manager_tab(), tab, "a script asking for it, from {tab:?}");
    }
    assert_ne!(s.shell.page(), Page::Taskboard);
}
