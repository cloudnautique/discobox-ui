//! The Commands sheet (UX-SPEC §3.4), drawn by `psycho/commands/sheet.tsx`: every shortcut,
//! and the leader commands, which run when pressed. The sheet itself (scrim, Escape) and its
//! Done button, the default button, stay Rust.

use crate::app::State;
use crate::keys::{AppAction, Command, display};
use rune::Tx;
use serde::{Deserialize, Serialize};

/// A shortcut pressed directly.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/commands.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Shortcut {
    pub title: String,
    /// As this platform writes it (`⌘N`, `Ctrl+Shift+N`), or `—` when unbound.
    pub keys: String,
}

/// A command run after the leader.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/commands.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LeaderCommand {
    pub command: Command,
    pub title: String,
    pub keys: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/commands.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CommandsModel {
    /// The first heading says "macOS shortcuts" there.
    pub mac: bool,
    pub shortcuts: Vec<Shortcut>,
    /// The leader chord, as this platform writes it.
    pub leader: String,
    pub commands: Vec<LeaderCommand>,
}

pub fn model(s: &State) -> CommandsModel {
    let shortcuts = AppAction::ALL
        .into_iter()
        .map(|a| {
            let spec = s.shortcuts.0.get(&a).cloned().unwrap_or_else(|| a.default_chord().to_string());
            let keys = if spec.trim().is_empty() { "—".to_string() } else { display(&spec) };
            Shortcut { title: a.title().to_owned(), keys }
        })
        .collect();
    let commands = Command::ALL
        .into_iter()
        .map(|c| LeaderCommand {
            command: c,
            title: c.title().to_owned(),
            keys: s.bindings.bindings.get(&c).cloned().unwrap_or_else(|| c.default_keys().to_string()),
        })
        .collect();
    CommandsModel { mac: cfg!(target_os = "macos"), shortcuts, leader: display(&s.bindings.leader_label()), commands }
}

/// What a script may ask of the Commands sheet (`Action::Commands`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/commands.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum CommandsAction {
    /// Closes the sheet and runs a leader command.
    Run { command: Command },
}

/// Runs a command the sheet lists, while the sheet is open.
pub fn apply(s: &mut State, action: CommandsAction, tx: Option<&mut Tx>) {
    match action {
        CommandsAction::Run { command } => {
            if s.commands_open
                && let Some(tx) = tx
            {
                s.commands_open = false;
                crate::run_command(s, command, tx);
            }
        }
    }
}
