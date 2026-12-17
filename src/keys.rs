//! Keyboard: app shortcuts (no leader) and leader commands, as discobox-ui defines them
//! (UX-SPEC §3), with the same validation, storage keys, and the leader's runtime behaviour.
//!
//! Off macOS the primary modifier is Ctrl, and Ctrl-A stays the leader, so app shortcuts
//! default to Ctrl+Shift chords that leave the terminal's own control keys alone (§7).

use rune::{Chord, ChordKey, ChordMod, Key, KeyEvent, KeyPlatform};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---- app shortcuts -------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppAction {
    NewBox,
    SwitchBox,
    PreviousTab,
    NextTab,
    PreviousPane,
    NextPane,
    ToggleInspector,
    ToggleShells,
    Help,
}

impl AppAction {
    pub const ALL: [AppAction; 9] = [
        AppAction::NewBox,
        AppAction::SwitchBox,
        AppAction::PreviousTab,
        AppAction::NextTab,
        AppAction::PreviousPane,
        AppAction::NextPane,
        AppAction::ToggleInspector,
        AppAction::ToggleShells,
        AppAction::Help,
    ];

    pub fn title(self) -> &'static str {
        match self {
            AppAction::NewBox => "New Task",
            AppAction::SwitchBox => "Switch Task",
            AppAction::PreviousTab => "Previous Tab",
            AppAction::NextTab => "Next Tab",
            AppAction::PreviousPane => "Previous Pane",
            AppAction::NextPane => "Next Pane",
            AppAction::ToggleInspector => "Toggle Inspector",
            AppAction::ToggleShells => "Show or Hide Shells",
            AppAction::Help => "Workspace Help",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            AppAction::NewBox => "newBox",
            AppAction::SwitchBox => "switchBox",
            AppAction::PreviousTab => "previousTab",
            AppAction::NextTab => "nextTab",
            AppAction::PreviousPane => "previousPane",
            AppAction::NextPane => "nextPane",
            AppAction::ToggleInspector => "toggleInspector",
            AppAction::ToggleShells => "toggleShells",
            AppAction::Help => "help",
        }
    }

    /// The default chord on this platform.
    pub fn default_chord(self) -> &'static str {
        if cfg!(target_os = "macos") {
            match self {
                AppAction::NewBox => "mod+n",
                AppAction::SwitchBox => "mod+k",
                AppAction::PreviousTab => "mod+shift+[",
                AppAction::NextTab => "mod+shift+]",
                AppAction::PreviousPane => "mod+[",
                AppAction::NextPane => "mod+]",
                AppAction::ToggleInspector => "mod+alt+i",
                AppAction::ToggleShells => "mod+j",
                AppAction::Help => "mod+h",
            }
        } else {
            match self {
                AppAction::NewBox => "mod+shift+n",
                AppAction::SwitchBox => "mod+shift+k",
                AppAction::PreviousTab => "mod+shift+tab",
                AppAction::NextTab => "mod+tab",
                AppAction::PreviousPane => "mod+shift+[",
                AppAction::NextPane => "mod+shift+]",
                AppAction::ToggleInspector => "mod+alt+i",
                AppAction::ToggleShells => "mod+shift+j",
                AppAction::Help => "f1",
            }
        }
    }
}

/// `appShortcuts.v1`: action id → chord (`""` disables the action).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AppShortcuts(pub BTreeMap<AppAction, String>);

impl Default for AppShortcuts {
    fn default() -> Self {
        AppShortcuts(AppAction::ALL.iter().map(|a| (*a, a.default_chord().to_string())).collect())
    }
}

/// Fixed shortcuts that can't be rebound: Refresh, Toggle Sidebar, Settings.
pub const REFRESH_SHORTCUT: &str = if cfg!(target_os = "macos") { "mod+r" } else { "mod+shift+r" };

pub fn fixed_refresh() -> Chord {
    Chord::parse(REFRESH_SHORTCUT).unwrap()
}
pub fn fixed_sidebar() -> Chord {
    Chord::parse(if cfg!(target_os = "macos") { "ctrl+mod+s" } else { "mod+shift+b" }).unwrap()
}
/// Opens and tucks the new shell's panel. Ctrl+I is Tab in a terminal, so off macOS it takes
/// Shift too (§7).
pub const PANEL_CHORD: &str = if cfg!(target_os = "macos") { "mod+i" } else { "mod+shift+i" };

pub fn fixed_panel() -> Chord {
    Chord::parse(PANEL_CHORD).unwrap()
}

pub fn fixed_settings() -> Chord {
    Chord::parse("mod+,").unwrap()
}

/// A manager's *Terminal* (Act 6, §2): its terminal in the pane beside the chat, or Summary again.
/// Ctrl+2 reaches a terminal, so off macOS it takes Shift too (§7).
pub const TERMINAL_CHORD: &str = if cfg!(target_os = "macos") { "mod+2" } else { "mod+shift+2" };

pub fn fixed_terminal() -> Chord {
    Chord::parse(TERMINAL_CHORD).unwrap()
}

fn fixed_shortcuts() -> [Chord; 5] {
    [fixed_refresh(), fixed_sidebar(), fixed_settings(), fixed_panel(), fixed_terminal()]
}

impl AppShortcuts {
    pub fn spec(&self, action: AppAction) -> &str {
        self.0.get(&action).map(String::as_str).unwrap_or_else(|| action.default_chord())
    }

    pub fn chord(&self, action: AppAction) -> Option<Chord> {
        let spec = self.spec(action);
        if spec.trim().is_empty() { None } else { Chord::parse(spec).ok() }
    }

    pub fn matching(&self, ev: &KeyEvent) -> Option<AppAction> {
        AppAction::ALL.into_iter().find(|a| self.chord(*a).is_some_and(|c| c.matches(ev)))
    }

    /// Every rule a shortcut must pass; the first failure per action.
    pub fn errors(&self) -> BTreeMap<AppAction, String> {
        let mut out = BTreeMap::new();
        let mut seen: Vec<(Chord, AppAction)> = Vec::new();
        for action in AppAction::ALL {
            let spec = self.spec(action).trim();
            if spec.is_empty() {
                continue;
            }
            match validate_shortcut(spec) {
                Err(e) => {
                    out.insert(action, e);
                }
                Ok(chord) => {
                    if let Some((_, other)) = seen.iter().find(|(c, _)| c.same_keys(&chord, KeyPlatform::current())) {
                        out.insert(action, format!("Already used by {}", other.title()));
                    } else {
                        seen.push((chord, action));
                    }
                }
            }
        }
        out
    }

    pub fn validate(&self) -> Result<(), String> {
        match self.errors().into_iter().next() {
            Some((a, e)) => Err(format!("{}: {e}", a.title())),
            None => Ok(()),
        }
    }
}

/// One shortcut: it must hold the primary modifier (a function key may stand alone), may add
/// Shift, Option/Alt or Control, and must not take a reserved chord or a fixed one.
pub fn validate_shortcut(spec: &str) -> Result<Chord, String> {
    let chord = Chord::parse(spec).map_err(|_| format!("“{spec}” isn’t a shortcut; try mod+shift+k"))?;
    let platform = KeyPlatform::current();
    let modifiers = chord.mods_on(platform);
    if fixed_shortcuts().iter().any(|fixed| fixed.same_keys(&chord, platform)) {
        return Err("That shortcut is fixed".into());
    }
    if !modifiers.contains(&ChordMod::Primary) && !matches!(chord.key(), ChordKey::Function(_)) {
        return Err(format!("Include {}", if platform == KeyPlatform::Mac { "⌘" } else { "Ctrl" }));
    }
    if let ChordKey::Char(c) = chord.key() {
        if platform != KeyPlatform::Mac && c.is_ascii_alphabetic() && modifiers == [ChordMod::Primary] {
            return Err("Ctrl+letter shortcuts are reserved for the terminal".into());
        }
        let plain = !modifiers.contains(&ChordMod::Shift) && !modifiers.contains(&ChordMod::Alt);
        if plain && "acvxzqw,rs".contains(c) {
            return Err("That shortcut belongs to the system or to Discobox".into());
        }
        if platform != KeyPlatform::Mac && modifiers == [ChordMod::Primary, ChordMod::Shift] && "acv".contains(c) {
            return Err("Ctrl+Shift+A, C and V select all, copy and paste in terminals".into());
        }
    }
    Ok(chord)
}

// ---- leader commands -----------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/settings.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Command {
    Tools,
    Changes,
    Files,
    Approvals,
    Audit,
    Agent,
    PreviousTerminal,
    NextTerminal,
    NewShell,
    Services,
    BoxChooser,
    PreviousBox,
    NextBox,
    Focus,
    Refresh,
    Help,
    Disconnect,
}

impl Command {
    pub const ALL: [Command; 17] = [
        Command::Tools,
        Command::Changes,
        Command::Files,
        Command::Approvals,
        Command::Audit,
        Command::Agent,
        Command::PreviousTerminal,
        Command::NextTerminal,
        Command::NewShell,
        Command::Services,
        Command::BoxChooser,
        Command::PreviousBox,
        Command::NextBox,
        Command::Focus,
        Command::Refresh,
        Command::Help,
        Command::Disconnect,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Command::Tools => "Tools",
            Command::Changes => "Changes",
            Command::Files => "Files",
            Command::Approvals => "Approvals",
            Command::Audit => "Audit",
            Command::Agent => "Focus Agent",
            Command::PreviousTerminal => "Previous Terminal",
            Command::NextTerminal => "Next Terminal",
            Command::NewShell => "New Shell",
            Command::Services => "Services",
            Command::BoxChooser => "Switch Task",
            Command::PreviousBox => "Previous Task",
            Command::NextBox => "Next Task",
            Command::Focus => "Maximize Agent",
            Command::Refresh => "Refresh",
            Command::Help => "Show Commands",
            Command::Disconnect => "Disconnect Computer",
        }
    }

    pub fn default_keys(self) -> &'static str {
        match self {
            Command::Tools => "o",
            Command::Changes => "v",
            Command::Files => "f",
            Command::Approvals => "!",
            Command::Audit => "A",
            Command::Agent => "a, 0",
            Command::PreviousTerminal => "h, left",
            Command::NextTerminal => "l, right",
            Command::NewShell => "s",
            Command::Services => "S 0",
            Command::BoxChooser => "d",
            Command::PreviousBox => "[",
            Command::NextBox => "]",
            Command::Focus => "z",
            Command::Refresh => "r",
            Command::Help => "?",
            Command::Disconnect => "q",
        }
    }
}

/// One key of a leader sequence: a character as typed (case matters) or a named key.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Token {
    Char(char),
    Left,
    Right,
    Up,
    Down,
    Tab,
    Enter,
    Space,
}

impl Token {
    pub fn parse(s: &str) -> Result<Token, String> {
        Ok(match s {
            "left" => Token::Left,
            "right" => Token::Right,
            "up" => Token::Up,
            "down" => Token::Down,
            "tab" => Token::Tab,
            "enter" => Token::Enter,
            "space" => Token::Space,
            _ => {
                let mut chars = s.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) if !c.is_whitespace() && !c.is_control() => Token::Char(c),
                    _ => {
                        return Err(format!(
                            "“{s}” isn’t a key; use one character or left, right, up, down, tab, enter, space"
                        ));
                    }
                }
            }
        })
    }

    pub fn label(self) -> String {
        match self {
            Token::Char(c) => c.to_string(),
            Token::Left => "←".into(),
            Token::Right => "→".into(),
            Token::Up => "↑".into(),
            Token::Down => "↓".into(),
            Token::Tab => "⇥".into(),
            Token::Enter => "↵".into(),
            Token::Space => "space".into(),
        }
    }

    /// The token a key press types, if any.
    pub fn of(ev: &KeyEvent) -> Option<Token> {
        Some(match &ev.key {
            Key::Left => Token::Left,
            Key::Right => Token::Right,
            Key::Up => Token::Up,
            Key::Down => Token::Down,
            Key::Tab => Token::Tab,
            Key::Enter => Token::Enter,
            Key::Text(t) if t == " " => Token::Space,
            Key::Text(t) => {
                let mut chars = t.chars();
                match (chars.next(), chars.next()) {
                    (Some(c), None) => Token::Char(c),
                    _ => return None,
                }
            }
            _ => return None,
        })
    }
}

/// `commandBindings.v1`: the leader letter and each command's keys ("a, 0"; "S 0").
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandBindings {
    pub leader: char,
    pub bindings: BTreeMap<Command, String>,
}

impl Default for CommandBindings {
    fn default() -> Self {
        CommandBindings {
            leader: 'a',
            bindings: Command::ALL.iter().map(|c| (*c, c.default_keys().to_string())).collect(),
        }
    }
}

pub type Sequence = Vec<Token>;

/// Parse one command's keys: alternatives split by ",", the keys of a sequence by spaces.
pub fn parse_keys(spec: &str) -> Result<Vec<Sequence>, String> {
    let mut out = Vec::new();
    for alt in spec.split(',').map(str::trim).filter(|a| !a.is_empty()) {
        let seq: Sequence = alt.split_whitespace().map(Token::parse).collect::<Result<_, _>>()?;
        if seq.len() > 3 {
            return Err("A sequence is at most three keys".into());
        }
        if let Some(Token::Char(c)) = seq.first()
            && c.is_ascii_digit()
            && *c != '0'
        {
            return Err("1–9 select terminal tabs".into());
        }
        out.push(seq);
    }
    Ok(out)
}

impl CommandBindings {
    pub fn leader_chord(&self) -> Chord {
        Chord::parse(&format!("ctrl+{}", self.leader.to_ascii_lowercase()))
            .unwrap_or_else(|_| Chord::parse("ctrl+a").unwrap())
    }

    /// The control byte a doubled leader sends: Ctrl-A is 0x01.
    pub fn leader_byte(&self) -> u8 {
        (self.leader.to_ascii_lowercase() as u8).wrapping_sub(b'a') + 1
    }

    pub fn leader_label(&self) -> String {
        format!("ctrl+{}", self.leader.to_ascii_lowercase())
    }

    pub fn sequences(&self, command: Command) -> Vec<Sequence> {
        let spec = self.bindings.get(&command).map(String::as_str).unwrap_or(command.default_keys());
        parse_keys(spec).unwrap_or_default()
    }

    pub fn errors(&self) -> BTreeMap<Command, String> {
        let mut out = BTreeMap::new();
        let mut all: Vec<(Sequence, Command)> = Vec::new();
        for command in Command::ALL {
            let spec = self.bindings.get(&command).map(String::as_str).unwrap_or(command.default_keys());
            match parse_keys(spec) {
                Err(e) => {
                    out.insert(command, e);
                }
                Ok(seqs) => {
                    for seq in seqs {
                        if let Some((_, other)) = all.iter().find(|(s, _)| s == &seq) {
                            out.insert(command, format!("Already used by {}", other.title()));
                        } else if let Some((_, other)) =
                            all.iter().find(|(s, _)| s.starts_with(&seq) || seq.starts_with(s))
                        {
                            out.insert(command, format!("Overlaps {}: one sequence starts the other", other.title()));
                        } else {
                            all.push((seq, command));
                        }
                    }
                }
            }
        }
        out
    }

    pub fn validate(&self) -> Result<(), String> {
        if !self.leader.is_ascii_alphabetic() {
            return Err("The leader is Control and a letter".into());
        }
        match self.errors().into_iter().next() {
            Some((c, e)) => Err(format!("{}: {e}", c.title())),
            None => Ok(()),
        }
    }
}

/// What a key press did to the leader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaderOutcome {
    /// Not the leader's: route the key on as usual.
    Pass,
    /// Taken; the sequence goes on (the hint shows the keys so far).
    Pending,
    Run(Command),
    /// Leader twice: send this control byte to the terminal.
    Literal(u8),
    /// Leader then 1–9: select that terminal tab.
    Tab(usize),
    Unknown,
    Cancelled,
}

/// The leader's sequence in progress. It times out after three seconds.
#[derive(Clone, Debug, Default)]
pub struct Leader {
    pub keys: Option<Sequence>,
    pub started: f64,
}

pub const LEADER_TIMEOUT: f64 = 3.0;

impl Leader {
    pub fn active(&self) -> bool {
        self.keys.is_some()
    }

    /// The status-bar hint: `ctrl+a  S…   Esc to cancel`.
    pub fn hint(&self, b: &CommandBindings) -> Option<String> {
        let keys = self.keys.as_ref()?;
        let typed: Vec<String> = keys.iter().map(|t| t.label()).collect();
        Some(format!("{}  {}…   Esc to cancel", b.leader_label(), typed.join(" ")))
    }

    pub fn expired(&self, now: f64) -> bool {
        self.active() && now - self.started >= LEADER_TIMEOUT
    }

    pub fn feed(&mut self, ev: &KeyEvent, b: &CommandBindings, now: f64) -> LeaderOutcome {
        let leader = b.leader_chord();
        if self.expired(now) {
            self.keys = None;
        }
        let Some(keys) = self.keys.as_mut() else {
            if leader.matches(ev) {
                self.keys = Some(Vec::new());
                self.started = now;
                return LeaderOutcome::Pending;
            }
            return LeaderOutcome::Pass;
        };
        if matches!(ev.key, Key::Escape) {
            self.keys = None;
            return LeaderOutcome::Cancelled;
        }
        if leader.matches(ev) {
            let first = keys.is_empty();
            self.keys = None;
            return if first { LeaderOutcome::Literal(b.leader_byte()) } else { LeaderOutcome::Cancelled };
        }
        if matches!(ev.key, Key::Modifier { .. }) {
            return LeaderOutcome::Pending;
        }
        let Some(token) = Token::of(ev) else {
            self.keys = None;
            return LeaderOutcome::Unknown;
        };
        if keys.is_empty()
            && let Token::Char(c) = token
            && let Some(d) = c.to_digit(10).filter(|d| (1..=9).contains(d))
        {
            self.keys = None;
            return LeaderOutcome::Tab(d as usize);
        }
        keys.push(token);
        let typed = keys.clone();
        let mut prefix = false;
        for command in Command::ALL {
            for seq in b.sequences(command) {
                if seq == typed {
                    self.keys = None;
                    return LeaderOutcome::Run(command);
                }
                prefix |= seq.starts_with(&typed);
            }
        }
        if prefix {
            self.started = now;
            LeaderOutcome::Pending
        } else {
            self.keys = None;
            LeaderOutcome::Unknown
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    fn text(c: &str) -> KeyEvent {
        KeyEvent { key: Key::Text(c.into()), mods: Mods::default() }
    }

    fn ctrl(c: char) -> KeyEvent {
        // Off macOS Ctrl is the primary modifier and arrives as a command key.
        let mods = Mods { ctrl: true, cmd: !cfg!(target_os = "macos"), ..Mods::default() };
        KeyEvent { key: Key::Command(c), mods }
    }

    #[test]
    fn defaults_are_valid() {
        AppShortcuts::default().validate().unwrap();
        CommandBindings::default().validate().unwrap();
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn fixed_and_default_shortcuts_leave_control_letters_to_the_terminal() {
        let chords = fixed_shortcuts()
            .into_iter()
            .chain(AppAction::ALL.map(|action| Chord::parse(action.default_chord()).unwrap()));
        for chord in chords {
            for letter in 'a'..='z' {
                assert!(!chord.matches(&ctrl(letter)), "{chord:?} takes Ctrl+{letter}");
            }
        }
        let mut refresh = ctrl('r');
        refresh.mods.shift = true;
        assert!(fixed_refresh().matches(&refresh));
    }

    #[test]
    fn shortcuts_reject_the_leader_and_terminal_edit_keys() {
        let leader = CommandBindings { leader: 'k', ..CommandBindings::default() };
        assert!(validate_shortcut(&leader.leader_label()).is_err());
        if !cfg!(target_os = "macos") {
            for spec in ["mod+k", "ctrl+g", "mod+shift+a", "ctrl+shift+c", "ctrl+shift+v"] {
                assert!(validate_shortcut(spec).is_err(), "accepted {spec}");
            }
        }
    }

    #[test]
    fn shortcut_collisions_use_platform_modifier_aliases() {
        let alias = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
        let mut shortcuts = AppShortcuts::default();
        shortcuts.0.insert(AppAction::NewBox, "mod+shift+y".into());
        shortcuts.0.insert(AppAction::SwitchBox, format!("{alias}+shift+y"));
        assert_eq!(shortcuts.errors().get(&AppAction::SwitchBox).unwrap(), "Already used by New Task");
        assert_eq!(validate_shortcut(&format!("{alias}+,")).unwrap_err(), "That shortcut is fixed");
    }

    #[test]
    fn leader_runs_sequences_and_doubles_to_a_literal() {
        let b = CommandBindings::default();
        let mut l = Leader::default();
        assert_eq!(l.feed(&ctrl('a'), &b, 0.0), LeaderOutcome::Pending);
        assert_eq!(l.feed(&text("d"), &b, 0.5), LeaderOutcome::Run(Command::BoxChooser));
        assert_eq!(l.feed(&ctrl('a'), &b, 1.0), LeaderOutcome::Pending);
        assert_eq!(l.feed(&text("S"), &b, 1.2), LeaderOutcome::Pending);
        assert_eq!(l.hint(&b).unwrap(), "ctrl+a  S…   Esc to cancel");
        assert_eq!(l.feed(&text("0"), &b, 1.4), LeaderOutcome::Run(Command::Services));
        l.feed(&ctrl('a'), &b, 2.0);
        assert_eq!(l.feed(&ctrl('a'), &b, 2.1), LeaderOutcome::Literal(1));
        l.feed(&ctrl('a'), &b, 3.0);
        assert_eq!(l.feed(&text("3"), &b, 3.1), LeaderOutcome::Tab(3));
        l.feed(&ctrl('a'), &b, 4.0);
        assert_eq!(l.feed(&text("x"), &b, 4.1), LeaderOutcome::Unknown);
        assert_eq!(l.feed(&text("x"), &b, 4.2), LeaderOutcome::Pass);
        l.feed(&ctrl('a'), &b, 5.0);
        assert!(l.expired(8.0));
        assert_eq!(l.feed(&text("d"), &b, 8.0), LeaderOutcome::Pass);
    }

    #[test]
    fn bindings_reject_what_discobox_rejects() {
        let mut b = CommandBindings::default();
        b.bindings.insert(Command::Tools, "S".into());
        assert!(b.errors().contains_key(&Command::Services) || b.errors().contains_key(&Command::Tools));
        let mut b = CommandBindings::default();
        b.bindings.insert(Command::Tools, "d".into());
        assert!(b.validate().is_err());
        assert!(parse_keys("a b c d").is_err());
        assert!(parse_keys("5").is_err());
        assert!(parse_keys("left, x y").is_ok());
    }

    #[test]
    fn shortcuts_reject_reserved_and_duplicate_chords() {
        assert!(validate_shortcut("mod+c").is_err());
        assert!(validate_shortcut("mod+r").is_err());
        assert!(validate_shortcut("shift+k").is_err());
        assert!(validate_shortcut("mod+shift+y").is_ok());
        let mut s = AppShortcuts::default();
        s.0.insert(AppAction::NewBox, AppAction::SwitchBox.default_chord().into());
        assert!(s.errors().contains_key(&AppAction::SwitchBox));
        s.0.insert(AppAction::NewBox, "".into());
        assert!(s.validate().is_ok());
        assert!(s.chord(AppAction::NewBox).is_none());
    }
}

/// A shortcut as people read it: `⌘⇧K` on macOS, `Ctrl+Shift+K` elsewhere.
pub fn display(spec: &str) -> String {
    let parts: Vec<&str> = spec.split('+').map(str::trim).filter(|p| !p.is_empty()).collect();
    let Some((key, mods)) = parts.split_last() else { return String::new() };
    let key = match key.to_ascii_lowercase().as_str() {
        "tab" => "Tab".to_string(),
        "enter" | "return" => "↵".to_string(),
        "space" => "Space".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        k => k.to_uppercase(),
    };
    let mac = cfg!(target_os = "macos");
    let mut out: Vec<String> = Vec::new();
    // Apple orders ⌃⌥⇧⌘; Windows and Linux write Ctrl+Alt+Shift.
    let order: &[&str] =
        if mac { &["ctrl", "alt", "shift", "mod", "cmd"] } else { &["mod", "ctrl", "alt", "shift", "cmd"] };
    for &m in order {
        if mods.iter().any(|x| x.eq_ignore_ascii_case(m) || (m == "alt" && x.eq_ignore_ascii_case("option"))) {
            out.push(
                match (m, mac) {
                    ("ctrl", true) => "⌃",
                    ("alt", true) => "⌥",
                    ("shift", true) => "⇧",
                    ("mod" | "cmd", true) => "⌘",
                    ("ctrl" | "mod", false) => "Ctrl",
                    ("alt", false) => "Alt",
                    ("shift", false) => "Shift",
                    (_, false) => "Super",
                    _ => "",
                }
                .to_string(),
            );
        }
    }
    out.dedup();
    if mac {
        out.push(key);
        out.concat()
    } else {
        out.push(key);
        out.join("+")
    }
}

#[cfg(test)]
mod display_tests {
    #[test]
    fn shortcuts_read_naturally() {
        let s = super::display("mod+shift+k");
        if cfg!(target_os = "macos") {
            assert_eq!(s, "⇧⌘K");
        } else {
            assert_eq!(s, "Ctrl+Shift+K");
        }
        assert_eq!(super::display("f1"), "F1");
    }
}
