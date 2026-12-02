//! The Studio palette discobox-ui draws its chrome in (`DiscoboxAppearance`), plus the brand's
//! state colours. Every colour a view uses comes from a [`Palette`] role; nothing else names a hex.

use rune::Color;
use rune::tok::{Family, TextStyle};

/// The person's appearance preference (Settings ▸ Appearance), persisted as `appAppearance`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];

    pub fn title(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    pub fn from_key(key: &str) -> Appearance {
        match key {
            "light" => Appearance::Light,
            "dark" => Appearance::Dark,
            _ => Appearance::System,
        }
    }

    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    /// Restrained brand purple for focus, selection and native controls.
    pub accent: Color,
    /// The workspace's background, behind panes.
    pub canvas: Color,
    /// Toolbars and tab strips.
    pub chrome: Color,
    pub sidebar: Color,
    /// Sheets, cards and the inspector.
    pub surface: Color,
    pub border: Color,
    pub selection: Color,
    pub hover: Color,
    pub text: Color,
    pub text_secondary: Color,
    pub text_tertiary: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    /// Quieter sidebar activity signals.
    pub activity_attention: Color,
    pub activity_failure: Color,
    /// Terminal panes stay dark in both themes, as the console does.
    pub terminal_bg: Color,
    pub terminal_fg: Color,
}

fn rgb(r: f32, g: f32, b: f32) -> Color {
    let lin = |c: f32| rune::color::srgb_decode(c);
    Color { r: lin(r), g: lin(g), b: lin(b), a: 1.0 }
}

fn hex(s: &str) -> Color {
    rune::color::hex(s).expect("palette hex")
}

impl Palette {
    pub fn new(dark: bool) -> Palette {
        let pick = |l: Color, d: Color| if dark { d } else { l };
        let accent = pick(rgb(0.50, 0.37, 0.72), rgb(0.74, 0.64, 0.90));
        Palette {
            dark,
            accent,
            canvas: pick(rgb(0.985, 0.985, 0.993), rgb(0.125, 0.125, 0.14)),
            chrome: pick(rgb(0.972, 0.972, 0.98), rgb(0.162, 0.16, 0.18)),
            sidebar: pick(rgb(0.943, 0.939, 0.96), rgb(0.147, 0.145, 0.164)),
            surface: pick(rgb(0.958, 0.954, 0.973), rgb(0.18, 0.175, 0.20)),
            border: pick(rgb(0.86, 0.85, 0.89), rgb(0.225, 0.22, 0.25)),
            selection: accent.alpha(0.14),
            hover: pick(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.045 }, Color { r: 1.0, g: 1.0, b: 1.0, a: 0.05 }),
            text: pick(hex("#1d1424"), hex("#f1edf5")),
            text_secondary: pick(hex("#5e4f6c"), hex("#a79fb2")),
            text_tertiary: pick(hex("#8a7b98"), hex("#776f84")),
            success: pick(hex("#28a745"), hex("#32d74b")),
            warning: pick(hex("#c76a00"), hex("#ff9f0a")),
            danger: pick(hex("#d70015"), hex("#ff453a")),
            activity_attention: pick(rgb(0.588, 0.388, 0.078), rgb(0.898, 0.702, 0.427)),
            activity_failure: pick(rgb(0.729, 0.271, 0.306), rgb(0.925, 0.557, 0.592)),
            terminal_bg: hex("#0a0410"),
            terminal_fg: hex("#f4ecf9"),
        }
    }
}

/// Type scale, following macOS's text styles (callout 12, caption 10, body 13).
pub mod font {
    use super::*;
    pub const BODY: TextStyle = TextStyle::new(13.0, 400.0);
    pub const BODY_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0);
    pub const CALLOUT: TextStyle = TextStyle::new(12.0, 400.0);
    pub const CALLOUT_MEDIUM: TextStyle = TextStyle::new(12.0, 500.0);
    pub const CALLOUT_SEMIBOLD: TextStyle = TextStyle::new(12.0, 600.0);
    pub const CAPTION: TextStyle = TextStyle::new(10.5, 400.0);
    pub const CAPTION_SEMIBOLD: TextStyle = TextStyle::new(10.5, 600.0);
    pub const CAPTION2: TextStyle = TextStyle::new(10.0, 400.0);
    pub const HEADLINE: TextStyle = TextStyle::new(13.0, 600.0);
    pub const TITLE: TextStyle = TextStyle::new(17.0, 600.0);
    pub const TITLE2: TextStyle = TextStyle::new(15.0, 600.0);
    pub const MONO: TextStyle = TextStyle::new(12.0, 400.0).family(Family::Mono);
    pub const MONO_CAPTION: TextStyle = TextStyle::new(10.5, 400.0).family(Family::Mono);
}

/// The sans family list per platform, so the app reads as native: the platform's UI face where
/// one is installed, the bundled Inter otherwise. Mono is the bundled JetBrains Mono.
pub fn families() -> (&'static str, &'static str) {
    #[cfg(target_os = "windows")]
    let sans = "Segoe UI Variable Text, Segoe UI, Inter";
    #[cfg(target_os = "linux")]
    let sans = "Inter";
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    let sans = "Inter";
    (sans, "JetBrains Mono")
}

pub const JETBRAINS_MONO: &[u8] = include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf");
