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
    /// Quieter sidebar activity signals. `activity_attention` is the solid stand-in for the disco
    /// gradient (*needs you*): lights and borders.
    pub activity_attention: Color,
    /// The count badge's solid fill.
    pub badge_solid: Color,
    pub activity_failure: Color,
    /// Text on a primary button.
    pub on_accent: Color,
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
    /// The Act 4 values (`docs/design/act4/tokens.json`), contrast-checked: light and dark are
    /// designed separately, neither is the other inverted.
    pub fn new(dark: bool) -> Palette {
        let pick = |l: &str, d: &str| hex(if dark { d } else { l });
        let accent = pick("#7a55b8", "#c9b2f2");
        Palette {
            dark,
            accent,
            canvas: pick("#fbfaf8", "#1c1b20"),
            chrome: pick("#fbfaf8", "#1c1b20"),
            sidebar: pick("#f1edf4", "#1f1d23"),
            surface: pick("#ffffff", "#25242a"),
            border: pick("#e8e5ea", "#2c2b30"),
            selection: if dark { hex("#ffffff").alpha(0.07) } else { hex("#1d1424").alpha(0.06) },
            hover: if dark { hex("#ffffff").alpha(0.05) } else { hex("#1d1424").alpha(0.04) },
            text: pick("#1d1424", "#f3eff7"),
            text_secondary: pick("#5e4f6c", "#b6aec1"),
            text_tertiary: pick("#6b5c7a", "#9a91a6"),
            success: pick("#177a45", "#4ade80"),
            warning: pick("#c76a00", "#ff9f0a"),
            danger: pick("#b4233a", "#ff8a95"),
            // The solid stand-in for the disco gradient where one can't be drawn: lights and
            // borders. The badge's own solid fill is `badge_solid`.
            activity_attention: pick("#b44fd6", "#e08cff"),
            badge_solid: pick("#cc6eea", "#e08cff"),
            activity_failure: pick("#ba454e", "#ec8e97"),
            on_accent: pick("#fbfaf8", "#1c1b20"),
            terminal_bg: pick("#140b1c", "#120a18"),
            terminal_fg: hex("#efe6f6"),
        }
    }

    /// The disco gradient (docs/design/act4/DESIGN.md): 135 degrees, magenta to violet to gold,
    /// the same in both themes. Where a script draws it, evenly spaced; here the violet is at 48%.
    pub const DISCO: [(f32, &'static str); 3] = [(0.0, "#f45cff"), (0.48, "#a77bff"), (1.0, "#ffc95c")];

    /// [`Palette::DISCO`] as stops for `El::linear_gradient`.
    pub fn disco_stops() -> Vec<(f32, Color)> {
        Self::DISCO.iter().map(|(at, c)| (*at, hex(c))).collect()
    }

    /// The names a script gives `shadow`: an elevation, as its layers for this theme.
    pub fn shadow(name: &str, dark: bool) -> Option<Vec<rune::Shadow>> {
        let layer = |y: f32, blur: f32, color: Color| rune::Shadow { y, blur, color, ..rune::Shadow::default() };
        Some(match (name, dark) {
            ("card", false) => {
                let ink = hex("#28143c");
                vec![layer(1.0, 2.0, ink.alpha(0.05)), layer(4.0, 16.0, ink.alpha(0.05))]
            }
            ("card", true) => vec![
                layer(8.0, 24.0, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.28 }),
                // The 1 px highlight along the top edge.
                rune::Shadow { y: 1.0, color: hex("#ffffff").alpha(0.04), inset: true, ..rune::Shadow::default() },
            ],
            // A raised control: the secondary button.
            ("control", false) => vec![layer(1.0, 2.0, hex("#28143c").alpha(0.08))],
            ("control", true) => vec![layer(1.0, 2.0, Color { r: 0.0, g: 0.0, b: 0.0, a: 0.35 })],
            // The count badge's glow, at 35% of the card's.
            ("badge-glow", false) => vec![layer(3.0, 12.0, hex("#d65cff").alpha(0.35))],
            ("badge-glow", true) => vec![layer(3.0, 12.0, hex("#d65cff").alpha(0.35))],
            // Under needs-you surfaces only.
            ("disco-glow", false) => vec![layer(10.0, 36.0, hex("#d65cff").alpha(0.18))],
            ("disco-glow", true) => vec![layer(10.0, 40.0, hex("#d65cff").alpha(0.22))],
            _ => return None,
        })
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
