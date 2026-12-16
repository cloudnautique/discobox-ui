use super::*;
use crate::features::details::DetailsMsg;
use crate::features::shells::Update;
use crate::model::{Exec, ExecList};

fn r(id: &str) -> BoxRef {
    BoxRef::new("local", id)
}

fn settle(s: &mut State) {
    for _ in 0..4 {
        s.tick(1.0);
    }
}

/// cc2:M6 (cx2:t14). Following A, then B, then A again starts A's terminal-list revisions where
/// the first visit left them, so a read from the first visit passed for a current one.
#[test]
fn a_terminal_list_read_of_an_earlier_visit_is_dropped() {
    let mut s = demo();
    s.select(r("demo-ui"));
    settle(&mut s);
    let first = s.details.current().unwrap().exec_revision();
    s.select(r("demo-api"));
    settle(&mut s);
    s.select(r("demo-ui"));
    settle(&mut s);
    let d = s.details.current().unwrap();
    assert_ne!(d.exec_revision(), first, "each visit has revisions of its own");
    let generation = d.generation();
    let before = d.execs().len();
    s.apply(
        Msg::from(DetailsMsg::Execs {
            target: r("demo-ui"),
            generation,
            revision: first,
            result: Ok(ExecList { execs: Vec::new(), observed_at: None }),
        }),
        2.0,
    );
    assert_eq!(s.details.current().unwrap().execs().len(), before, "the old visit's list isn't taken");
}

/// cc2:M6 (cx2:t93, t73). A shell reply for the box that was just selected, while the pane still
/// follows the one before it, doesn't land in the other box's terminals.
#[test]
fn a_shell_reply_for_the_selected_box_does_not_edit_the_box_the_pane_follows() {
    let mut s = demo();
    s.select(r("demo-ui"));
    settle(&mut s);
    let followed = s.details.current().unwrap().target().clone();
    let generation = s.details.current().unwrap().generation();
    let before = s.details.current().unwrap().execs().len();
    s.select(r("demo-api"));
    let exec = Exec {
        id: "sh-new".into(),
        status: "running".into(),
        command: vec!["bash".into()],
        startup_command: Vec::new(),
        workdir: None,
        tty: true,
        primary: false,
        harness_id: None,
        current_harness_id: None,
        metadata: Default::default(),
        observed_at: None,
    };
    s.apply(Msg::Shell(Update::Created { target: r("demo-api"), generation, split_with: None, result: Ok(exec) }), 2.0);
    let d = s.details.current().unwrap();
    assert_eq!(d.target(), &followed);
    assert_eq!(d.execs().len(), before, "the new shell isn't added to the other task");
}
