//! Small controls shared by every screen, drawn in the Studio palette.

use crate::model::Indicator;
use crate::theme::{Palette, font};
use rune::{Cursor, El, Icon, el, icon, row, text};

/// A borderless toolbar button: an icon that takes a hover wash, with a tooltip.
pub fn icon_button(key: &str, glyph: &'static Icon, help: &str, p: &Palette) -> El {
    el().key(key)
        .size(26.0, 24.0)
        .center()
        .radius(5.0)
        .hover_fill(p.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(help)
        .help(help)
        .child(icon(glyph, 15.0).color(p.text_secondary))
}

/// A bordered push button, as `.bordered` in SwiftUI; `prominent` fills it with the accent.
pub fn button(key: &str, title: &str, prominent: bool, p: &Palette) -> El {
    let (fill, fg) =
        if prominent { (p.accent, if p.dark { p.canvas } else { rune::Color::WHITE }) } else { (p.surface, p.text) };
    row()
        .key(key)
        .h(24.0)
        .px(10.0)
        .center_y()
        .radius(6.0)
        .fill(fill)
        .border(if prominent { 0.0 } else { 1.0 }, p.border)
        .hover_fill(if prominent { fill.alpha(0.88) } else { p.hover })
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(title)
        .child(text(title.to_string()).font(font::CALLOUT_MEDIUM).color(fg))
}

/// The sidebar's status light: a 6 pt dot (a ring when the box can't be reached).
pub fn status_light(indicator: Indicator, p: &Palette) -> El {
    let color = match indicator {
        Indicator::On => p.success,
        Indicator::Off | Indicator::Unavailable => p.text_secondary.alpha(0.55),
        Indicator::Attention => p.activity_attention,
        Indicator::Error => p.activity_failure,
    };
    let dot = el().size(6.0, 6.0).radius(3.0);
    let dot = if indicator == Indicator::Unavailable { dot.border(1.0, color) } else { dot.fill(color) };
    el().size(18.0, 18.0).center().child(dot)
}

/// A segmented control: one choice of a few, as macOS draws `.segmented` pickers.
pub fn segmented<S: 'static, T: Copy + PartialEq + 'static>(
    key: &str,
    options: &[(T, &str)],
    selected: T,
    p: &Palette,
    pick: fn(&mut S, T),
) -> El {
    let mut bar = row().key(key).h(22.0).padding(2.0).gap(2.0).radius(6.0).fill(p.hover).role("radiogroup");
    for (i, (value, title)) in options.iter().enumerate() {
        let on = *value == selected;
        let value = *value;
        let mut seg =
            el().key(format!("{key}-{i}"))
                .grow(1.0)
                .h_full()
                .center()
                .radius(4.0)
                .cursor(Cursor::Pointer)
                .role("radio")
                .label(title.to_string())
                .checked(on)
                .focusable(true)
                .on_press(move |s: &mut S| pick(s, value))
                .child(
                    text(title.to_string())
                        .font(if on { font::CAPTION_SEMIBOLD } else { font::CAPTION })
                        .color(if on { p.text } else { p.text_secondary }),
                );
        if on {
            seg = seg.fill(p.canvas).shadow(0.5, 1.0, rune::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.15 });
        } else {
            seg = seg.hover_fill(p.hover);
        }
        bar = bar.child(seg);
    }
    bar
}

/// A hairline divider.
pub fn hairline_h(p: &Palette) -> El {
    el().w_full().h(1.0).fill(p.border)
}

pub fn hairline_v(p: &Palette) -> El {
    el().w(1.0).h_full().fill(p.border)
}

/// A small outlined label: tags, repositories, platforms.
pub fn chip(label: &str, p: &Palette) -> El {
    row()
        .h(18.0)
        .px(6.0)
        .center_y()
        .radius(4.0)
        .border(1.0, p.border)
        .child(text(label.to_string()).font(font::CAPTION).color(p.text_secondary))
}
