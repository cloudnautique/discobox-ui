//! Which coding agent a harness config runs, for its icon and colour (docs/design/act5/SPEC.md
//! §2). Decided from the config: its id, then its name, lowercased and matched on whole words.
//! Never from a usage reading's `provider`: OpenCode signed in with ChatGPT reports `codex`.

use super::HarnessConfig;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/harness.ts"))]
#[serde(rename_all = "lowercase")]
pub enum AgentKind {
    Claude,
    Codex,
    Opencode,
    Copilot,
    Gemini,
    /// Anything else: initials on a neutral tile.
    Other,
}

impl AgentKind {
    pub fn of(config: &HarnessConfig) -> Self {
        Self::named(&config.id, &config.name)
    }

    /// From a config's id, then its name.
    pub fn named(id: &str, name: &str) -> Self {
        match Self::in_words(id) {
            Self::Other => Self::in_words(name),
            kind => kind,
        }
    }

    fn in_words(text: &str) -> Self {
        let lower = text.to_lowercase();
        for word in lower.split(|c: char| !c.is_alphanumeric()) {
            let kind = match word {
                "claude" => Self::Claude,
                "codex" => Self::Codex,
                "opencode" => Self::Opencode,
                "copilot" => Self::Copilot,
                "gemini" => Self::Gemini,
                _ => continue,
            };
            return kind;
        }
        Self::Other
    }
}

#[cfg(test)]
mod tests {
    use super::AgentKind;

    #[test]
    fn names_map_to_their_agent() {
        // SPEC §6, Icons.
        for (name, kind) in [
            ("Claude Code", AgentKind::Claude),
            ("Codex", AgentKind::Codex),
            ("Codex (team)", AgentKind::Codex),
            ("GitHub Copilot", AgentKind::Copilot),
            ("pi", AgentKind::Other),
            ("Gemini CLI", AgentKind::Gemini),
            ("OpenCode", AgentKind::Opencode),
        ] {
            assert_eq!(AgentKind::named("", name), kind, "{name}");
        }
    }

    #[test]
    fn the_id_comes_first_and_words_are_whole() {
        assert_eq!(AgentKind::named("opencode", "My Codex setup"), AgentKind::Opencode);
        assert_eq!(AgentKind::named("h-7f3a", "claude-code"), AgentKind::Claude);
        assert_eq!(AgentKind::named("", "Claudette"), AgentKind::Other, "not part of a word");
        assert_eq!(AgentKind::named("", "Codexer"), AgentKind::Other);
    }

    /// An OpenCode config whose reading says `codex` is `opencode`: the kind comes from the
    /// config, and a reading's provider is never consulted.
    #[test]
    fn an_opencode_config_is_opencode_whatever_its_reading_says() {
        let config: super::HarnessConfig =
            serde_json::from_str(r#"{"id":"opencode","name":"OpenCode","provider":"codex"}"#).unwrap();
        assert_eq!(AgentKind::of(&config), AgentKind::Opencode);
    }
}
