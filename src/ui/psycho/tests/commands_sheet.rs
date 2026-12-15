use super::*;
use crate::keys::{AppAction, Command};

fn open() -> State {
    let mut s = demo("demo-ui", "services");
    s.commands_open = true;
    s
}

#[test]
fn scene_commands_sheet() {
    let a11y = super::scene(open());
    says(&a11y, &["Workspace commands", "Press these shortcuts directly; no leader needed.", "Leader shortcuts"]);
    says(&a11y, &[AppAction::ALL[0].title(), "Show Commands", "Done"]);
    let mut s = open();
    s.shortcuts.0.insert(AppAction::ALL[0], String::new());
    let m = super::commands::model(&s);
    assert_eq!(m.shortcuts[0].keys, "—");
    assert_eq!(m.commands.len(), Command::ALL.len());
}

#[test]
fn a_leader_command_closes_the_sheet_and_runs() {
    let mut rt = runtime(open());
    rt.frame(0.25);
    let Some((x, y)) = rt.find("command-Tools") else { panic!("no command-Tools in {}", rt.a11y_json()) };
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.5);
    assert!(!rt.state.commands_open, "Tools left the sheet open");
    // Refused once the sheet is closed.
    let mut s = demo("demo-ui", "services");
    super::commands::apply(&mut s, Action::RunCommand { command: Command::Help }, None);
    assert!(!s.commands_open);
}
