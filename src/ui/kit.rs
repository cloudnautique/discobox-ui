//! Every status light and every icon of the Act 4 set on one page, for the
//! `shell-lights-and-icons` `--snap` scene: the way to see them in both themes at once.

use super::widgets::status_light;
use crate::model::{Indicator, IndicatorState};
use crate::theme::{Palette, font};
use rune::{El, col, el, icon, row, text};

const LIGHTS: [(&str, IndicatorState, bool); 6] = [
    ("Stopped", IndicatorState::Off, false),
    ("Running", IndicatorState::On, false),
    ("Working", IndicatorState::On, true),
    ("Waiting on you", IndicatorState::Attention, false),
    ("Failed", IndicatorState::Error, false),
    ("Unavailable", IndicatorState::Unavailable, false),
];

const ICONS: [(&str, &rune::Icon); 12] = [
    ("home", &super::icons::line::HOME),
    ("inbox", &super::icons::line::INBOX),
    ("sparkles", &super::icons::line::SPARKLES),
    ("gear", &super::icons::line::GEAR),
    ("search", &super::icons::line::SEARCH),
    ("file", &super::icons::line::FILE),
    ("services", &super::icons::line::SERVICES),
    ("issue", &super::icons::line::ISSUE),
    ("doc", &super::icons::line::DOC),
    ("clock", &super::icons::line::CLOCK),
    ("computer", &super::icons::line::COMPUTER),
    ("panel", &super::icons::line::PANEL),
];

/// The Act 5 agent glyphs on their colours (docs/design/act5/tokens.json, `harnessHue`).
const AGENTS: [(&str, &rune::Icon, u32); 5] = [
    ("claude", &super::icons::agent::CLAUDE, 0xb0532f),
    ("codex", &super::icons::agent::CODEX, 0x2f62c9),
    ("opencode", &super::icons::agent::OPENCODE, 0x57505f),
    ("copilot", &super::icons::agent::COPILOT, 0xa63d6f),
    ("gemini", &super::icons::agent::GEMINI, 0x0f7796),
];

fn heading(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::HEADLINE).color(p.text)
}

pub fn view(p: &Palette, animate: bool) -> El {
    let mut lights = row().gap(28.0);
    for (label, state, working) in LIGHTS {
        let indicator = Indicator { state, is_working: working };
        lights = lights.child(
            col()
                .gap(8.0)
                .center()
                .child(status_light(indicator, animate, p))
                .child(text(label.to_string()).font(font::CAPTION).color(p.text_secondary)),
        );
    }
    let mut grid = col().gap(18.0);
    for chunk in ICONS.chunks(6) {
        let mut line = row().gap(22.0);
        for (name, glyph) in chunk {
            let mut sizes = row().gap(12.0).center();
            for size in [14.0, 16.0, 18.0] {
                sizes = sizes.child(icon(*glyph, size).color(p.text_secondary));
            }
            line = line.child(
                col()
                    .gap(6.0)
                    .w(96.0)
                    .child(sizes)
                    .child(text((*name).to_string()).font(font::CAPTION).color(p.text_secondary)),
            );
        }
        grid = grid.child(line);
    }
    // Each agent's tile at 16, 18, 22 and 28: the glyph at 64%, radius 30%.
    let mut agents = row().gap(22.0);
    for (name, glyph, hue) in AGENTS {
        let mut sizes = row().gap(10.0).center();
        for size in [16.0_f32, 18.0, 22.0, 28.0] {
            sizes = sizes.child(
                row()
                    .w(size)
                    .h(size)
                    .center()
                    .radius((size * 0.3).round())
                    .fill(rune::Color::srgb(hue))
                    .child(icon(glyph, (size * 0.64).round()).color(rune::Color::WHITE)),
            );
        }
        agents = agents.child(
            col()
                .gap(6.0)
                .w(120.0)
                .child(sizes)
                .child(text(name.to_string()).font(font::CAPTION).color(p.text_secondary)),
        );
    }
    col()
        .key("kit")
        .w_full()
        .h_full()
        .fill(p.canvas)
        .padding(40.0)
        .gap(28.0)
        .child(heading("Status lights", p))
        .child(lights)
        .child(el().h(1.0).w_full().fill(p.border))
        .child(heading("Icons at 14, 16 and 18", p))
        .child(grid)
        .child(el().h(1.0).w_full().fill(p.border))
        .child(heading("Agents at 16, 18, 22 and 28", p))
        .child(agents)
}
