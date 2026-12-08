//! Small controls shared by every screen, drawn in the Studio palette.

use crate::model::{Indicator, IndicatorState};
use crate::theme::{Palette, font};
use rune::{Cursor, El, Icon, LoopSpec, el, icon, row, text};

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

// 64% of a 14 pt circle, centered in the 18 pt icon to leave space for the stroke.
static WORKING_ARC: Icon = Icon {
    name: "box-working-arc",
    view: 18.0,
    body: r#"<path d="M16 9 A7 7 0 1 1 4.538 3.606" fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round"/>"#,
};

pub fn status_light(indicator: Indicator, animate: bool, p: &Palette) -> El {
    let color = match indicator.state {
        IndicatorState::On => p.success,
        IndicatorState::Off | IndicatorState::Unavailable => p.text_secondary.alpha(0.55),
        IndicatorState::Attention => p.activity_attention,
        IndicatorState::Error => p.activity_failure,
    };
    let dot = el().size(6.0, 6.0).radius(3.0);
    let dot = if indicator.state == IndicatorState::Unavailable { dot.border(1.0, color) } else { dot.fill(color) };
    let light = el().size(18.0, 18.0).min_w(18.0).min_h(18.0).center().a11y_hidden().child(dot);
    if !indicator.is_working {
        return light;
    }
    let arc = icon(&WORKING_ARC, 18.0).key("working-arc").absolute(0.0, 0.0).color(color);
    // Rune schedules paint-only icon frames while the arc is visible.
    light.child(if animate { arc.looping(LoopSpec::rotation(1.35)) } else { arc })
}

/// A segmented control: one choice of a few, as macOS draws `.segmented` pickers.
pub fn segmented<S: 'static, T: Copy + PartialEq + 'static>(
    key: &str,
    options: &[(T, &str)],
    selected: T,
    p: &Palette,
    pick: fn(&mut S, T),
) -> El {
    let titles: Vec<&str> = options.iter().map(|(_, title)| *title).collect();
    let on = options.iter().position(|(value, _)| *value == selected);
    segmented_with(key, &titles, on, p, |seg, i| {
        let value = options[i].0;
        seg.on_press(move |s: &mut S| pick(s, value))
    })
}

/// [`segmented`]'s bar with `press` attaching each segment's handler (by index). The scripted
/// views place this as the `segmented` host node, so the radio group, its `checked` state and
/// the pixels stay exactly the Rust control's.
pub fn segmented_with(
    key: &str,
    titles: &[&str],
    selected: Option<usize>,
    p: &Palette,
    press: impl Fn(El, usize) -> El,
) -> El {
    let mut bar = row().key(key).h(22.0).padding(2.0).gap(2.0).radius(6.0).fill(p.hover).role("radiogroup");
    for (i, title) in titles.iter().enumerate() {
        let on = selected == Some(i);
        let seg =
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
                .child(
                    text(title.to_string())
                        .font(if on { font::CAPTION_SEMIBOLD } else { font::CAPTION })
                        .color(if on { p.text } else { p.text_secondary }),
                );
        let mut seg = press(seg, i);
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

/// A switch, as SwiftUI's `.switch` toggle style. The caller adds the press handler.
pub fn switch(key: &str, on: bool, enabled: bool, p: &Palette) -> El {
    let track = if on { p.accent } else { p.text_tertiary.alpha(0.35) };
    let knob = el().size(14.0, 14.0).radius(7.0).fill(rune::Color::WHITE).shadow(
        1.0,
        1.0,
        rune::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.2 },
    );
    let mut t = row()
        .key(key)
        .size(30.0, 18.0)
        .padding(2.0)
        .radius(9.0)
        .fill(track)
        .center_y()
        .role("switch")
        .checked(on)
        .focusable(enabled)
        .opacity(if enabled { 1.0 } else { 0.45 });
    if enabled {
        t = t.cursor(Cursor::Pointer);
    }
    if on {
        t = t.child(el().grow(1.0));
    }
    t.child(knob)
}

/// A single-line text field with a rounded border.
pub fn field(key: &str, edit: &rune::TextEdit, placeholder: &str, mono: bool, p: &Palette) -> El {
    let style = if mono { font::MONO } else { font::BODY };
    // Rune draws text white unless told otherwise, which a light canvas hides.
    rune::text_input(edit, style)
        .key(key)
        .single_line()
        .color(p.text)
        .placeholder(placeholder.to_string(), p.text_tertiary)
        .caret(p.accent, p.accent.alpha(0.3))
        .py(4.0)
        .px(7.0)
        .radius(5.0)
        .fill(p.canvas)
        .border(1.0, if edit.focused { p.accent } else { p.border })
        .label(placeholder.to_string())
}

/// A pop-up button showing the current choice, as `StudioMenuField`. The caller opens the menu.
pub fn menu_button(key: &str, title: &str, p: &Palette) -> El {
    row()
        .key(key)
        .h(24.0)
        .pl(9.0)
        .pr(6.0)
        .gap(6.0)
        .center_y()
        .radius(6.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .hover_fill(p.hover)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(title.to_string())
        .child(text(title.to_string()).font(font::CALLOUT).color(p.text))
        .child(icon(&crate::ui::icons::CHEVRON_DOWN, 11.0).color(p.text_secondary))
}

/// A modal sheet centred over the window on a dimmed backdrop; Escape calls `dismiss`.
pub fn sheet<S: 'static>(key: &str, width: f32, content: El, p: &Palette, dismiss: impl Fn(&mut S) + 'static) -> El {
    el().key(format!("{key}-scrim"))
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(rune::Color { r: 0.0, g: 0.0, b: 0.0, a: if p.dark { 0.45 } else { 0.25 } })
        .child(
            rune::col()
                .key(key)
                .w(width)
                .radius(12.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .shadow(16.0, 24.0, rune::Color { r: 0.0, g: 0.0, b: 0.0, a: 0.28 })
                .role("dialog")
                .modal(false, dismiss)
                .child(content),
        )
}

/// A key in a shortcut legend, as `StudioKeycap`.
pub fn keycap(label: &str, p: &Palette) -> El {
    row()
        .h(18.0)
        .px(5.0)
        .center()
        .radius(4.0)
        .fill(p.canvas)
        .border(1.0, p.border)
        .child(text(label.to_string()).font(font::CAPTION).color(p.text_secondary))
}

/// Lays the open pop-up menu over `base`. Linux has no native pop-up menus, so Rune hands each
/// request to `App::on_popup_menu`, which stores it in state; here it is drawn in the window.
pub fn with_popup<S: 'static>(
    base: El,
    popup: &Option<rune::PopupMenuRequest>,
    dark: bool,
    slot: fn(&mut S) -> &mut Option<rune::PopupMenuRequest>,
) -> El {
    let Some(req) = popup else { return base };
    let kit = rune_kit::Kit::neutral(dark);
    let mut layer = Vec::new();
    let _ = rune_kit::Menu::from_popup_menu("popup-fallback", req, move |s: &mut S, picked, tx: &mut rune::Tx| {
        *slot(s) = None;
        tx.resolve_popup_menu(picked);
    })
    .build(&kit, &mut layer);
    rune_kit::root(base, layer)
}

/// A small indeterminate progress ring (`ProgressView().controlSize(.small)`).
pub fn spinner(size: f32, p: &Palette) -> El {
    rune_kit::Loader::new().size(size).color(p.text_secondary).build(&rune_kit::Kit::neutral(p.dark))
}

/// `StudioConfirmation`: a header with a tinted symbol, the content, and a footer on chrome.
pub fn confirmation(
    title: &str,
    symbol: &'static Icon,
    subtitle: Option<&str>,
    content: El,
    footer: El,
    p: &Palette,
) -> El {
    let mut heading = rune::col().gap(4.0).min_w(0.0).child(text(title.to_string()).font(font::TITLE2).color(p.text));
    if let Some(sub) = subtitle {
        heading = heading.child(text(sub.to_string()).font(font::CAPTION).color(p.text_secondary));
    }
    rune::col()
        .child(
            row()
                .padding(24.0)
                .gap(12.0)
                .center_y()
                .child(
                    row()
                        .size(36.0, 36.0)
                        .center()
                        .radius(10.0)
                        .fill(p.selection)
                        .child(icon(symbol, 18.0).color(p.accent)),
                )
                .child(heading),
        )
        .child(el().h(1.0).fill(p.border))
        .child(rune::col().padding(24.0).gap(12.0).child(content))
        .child(el().h(1.0).fill(p.border))
        .child(row().px(24.0).py(16.0).gap(12.0).center_y().fill(p.chrome).child(footer))
}

/// `StudioConfirmationSubject`: the box's name in a quiet card.
pub fn subject(name: &str, glyph: &'static Icon, p: &Palette) -> El {
    row()
        .padding(12.0)
        .gap(10.0)
        .radius(6.0)
        .fill(p.canvas)
        .border(0.5, p.border)
        .child(icon(glyph, 14.0).color(p.text_secondary))
        .child(text(name.to_string()).font(font::BODY_MEDIUM).color(p.text).wrap().max_lines(4))
}

#[cfg(test)]
mod status_light_tests {
    use super::*;
    use crate::app::{Presence, State};
    use crate::prefs::Prefs;
    use rune::{Cx, Env, Runtime};

    #[test]
    fn only_visible_working_lights_in_an_active_window_keep_animating() {
        for (working, active, reduced, top, animating) in [
            (true, true, false, 0.0, true),
            (false, true, false, 0.0, false),
            (true, false, false, 0.0, false),
            (true, true, true, 0.0, false),
            (true, true, false, 120.0, false),
        ] {
            let mut rt = Runtime::new(
                (working, active, top),
                |&(working, active, top), cx: &mut Cx<_>| {
                    el().size(80.0, 80.0).child(
                        status_light(
                            Indicator { state: IndicatorState::On, is_working: working },
                            active && !cx.is_reduced_motion(),
                            &Palette::new(true),
                        )
                        .absolute(0.0, top),
                    )
                },
                (80.0, 80.0),
                Env::new(true, 1.0),
            );
            rt.set_system_reduced_motion(reduced);
            assert_eq!(rt.frame(0.0), animating, "working={working}, active={active}, reduced={reduced}, top={top}");
        }
    }

    #[test]
    fn working_arcs_keep_turning_while_the_window_is_on_screen_focused_or_not() {
        const STEP: f64 = 1.0 / 60.0;
        let mut rt = Runtime::new(
            State::new(Vec::new(), Prefs::default()),
            |s: &State, cx: &mut Cx<State>| {
                let ink = Palette::new(true);
                let indicator = Indicator { state: IndicatorState::On, is_working: true };
                let animate = s.animates_lights(cx.is_reduced_motion());
                row()
                    .child(el().key("box-row-a").child(status_light(indicator, animate, &ink).mark(1)))
                    .child(el().key("box-row-b").child(status_light(indicator, animate, &ink).mark(2)))
                    .child(text(s.now.to_string()))
            },
            (400.0, 80.0),
            Env::new(true, 1.0),
        );
        rt.track_marks = true;
        rt.update(|s, tx| crate::on_focus(s, true, tx));
        rt.frame(0.0);

        let angle = |rt: &Runtime<State>, mark| {
            rt.instances
                .iter()
                .zip(&rt.marks)
                .find(|(instance, id)| **id == mark && instance.params[1] == rune::render::KIND_GLYPH)
                .expect("working arc glyph")
                .0
                .params[0]
        };
        let check_rebuilds = |rt: &mut Runtime<State>, phase| {
            for _ in 0..12 {
                let before = [angle(rt, 1), angle(rt, 2)];
                rt.update(|s, _| s.now += STEP);
                rt.frame(STEP);
                for (index, before) in before.into_iter().enumerate() {
                    let delta = (angle(rt, index as u32 + 1) - before).rem_euclid(std::f32::consts::TAU);
                    let expected = std::f32::consts::TAU * (STEP / 1.35) as f32;
                    assert!((delta - expected).abs() < 0.001, "{phase}: arc {index} advanced {delta} radians");
                }
            }
        };
        check_rebuilds(&mut rt, "before occlusion");

        // The macOS host can suspend and resume drawing without a change of key window.
        rt.set_live_visible(false);
        rt.update(|s, tx| crate::on_visibility(s, false, tx));
        rt.frame(STEP);
        rt.set_live_visible(true);
        rt.update(|s, tx| crate::on_visibility(s, true, tx));
        rt.frame(STEP);
        check_rebuilds(&mut rt, "after uncovering the key window");

        rt.set_live_visible(false);
        rt.update(|s, tx| {
            crate::on_visibility(s, false, tx);
            crate::on_focus(s, false, tx);
        });
        rt.frame(STEP);
        rt.set_live_visible(true);
        rt.update(|s, tx| crate::on_visibility(s, true, tx));
        rt.frame(STEP);
        assert_eq!(rt.state.presence, Presence::Visible);
        check_rebuilds(&mut rt, "on screen but not the key window");

        // Minimised or hidden, the arcs stop.
        rt.set_live_visible(false);
        rt.update(|s, tx| crate::on_visibility(s, false, tx));
        rt.frame(STEP);
        assert_eq!(rt.state.presence, Presence::Hidden);
        assert_eq!([angle(&rt, 1), angle(&rt, 2)], [0.0, 0.0]);
    }
}
