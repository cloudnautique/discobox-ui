//! Small controls shared by every screen, drawn in the Studio palette.

use crate::model::{Indicator, IndicatorState};
use crate::theme::{Palette, font};
use rune::{Cursor, Cycle, El, Icon, LoopSpec, el, icon, row, text};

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

/// How the working light's halos fade. Its own 12 Hz timer is the point: a display-rate loop redraws
/// the whole window every frame for as long as any working box shows. An opacity cycle keeps to its
/// rate; `LoopSpec::scale(..).fps(12.0)` was measured and does not.
const WORKING_FADE: Cycle =
    Cycle { period: 2.4, phase: 0.0, stops: &[(0.0, 1.0), (0.5, 0.25), (1.0, 1.0)], still: 1.0, fps: 12.0 };

// 64% of a 14 pt circle, centered in the 18 pt icon to leave space for the stroke.
/// A status light (Act 4, `docs/design/act4/DESIGN.md` §Status lights). Stopped is a ring, running
/// a solid dot, working a dot with two halos that fade in brightness ([`WORKING_FADE`]; still when
/// `animate` is off, which is when the window is hidden, and under reduced motion), and needs-you a
/// still dot with a glow: the disco gradient's solid stand-in, since Rune can't draw the gradient.
pub fn status_light(indicator: Indicator, animate: bool, p: &Palette) -> El {
    const DOT: f32 = 7.0;
    let color = match indicator.state {
        IndicatorState::On => p.success,
        IndicatorState::Off | IndicatorState::Unavailable => p.text_tertiary,
        IndicatorState::Attention => p.activity_attention,
        IndicatorState::Error => p.activity_failure,
    };
    let ring = matches!(indicator.state, IndicatorState::Off | IndicatorState::Unavailable);
    let mut dot = el().size(DOT, DOT).radius(DOT / 2.0);
    dot = if ring { dot.border(1.5, color) } else { dot.fill(color) };
    if indicator.state == IndicatorState::Attention {
        // Still, so it reads as waiting: the disco gradient and a glow, no motion.
        dot = dot.linear_gradient(135.0_f32.to_radians(), Palette::disco_stops()).shadow(0.0, 10.0, color.alpha(0.55));
    }
    let mut light = el().size(18.0, 18.0).min_w(18.0).min_h(18.0).center().a11y_hidden();
    if indicator.is_working {
        // Two halos, 3 px at 12% and 6 px at 7% outside the dot, fading together.
        let halo = |size: f32, alpha: f32| el().size(size, size).radius(size / 2.0).fill(color.alpha(alpha));
        let outer = DOT + 12.0;
        let halos = el()
            .key("working-halo")
            .size(outer, outer)
            .center()
            .absolute((18.0 - outer) / 2.0, (18.0 - outer) / 2.0)
            .child(halo(outer, 0.07).absolute(0.0, 0.0))
            .child(halo(DOT + 6.0, 0.12));
        light = light.child(if animate { halos.looping(LoopSpec::cycle(WORKING_FADE)) } else { halos });
    }
    light.child(dot)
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
            let case = format!("working={working}, active={active}, reduced={reduced}, top={top}");
            assert!(!rt.frame(0.0), "{case}: the light must not ask for every display frame");
            assert_eq!(rt.next_wake().is_some(), animating, "{case}");
        }
    }

    /// Frames a 60 Hz display draws over one second: those the last frame asked for outright, and
    /// those whose timer came due.
    fn frames_in_a_second(reduced: bool) -> usize {
        const STEP: f64 = 1.0 / 60.0;
        let mut rt = Runtime::new(
            (),
            |_: &(), cx: &mut Cx<()>| {
                let indicator = Indicator { state: IndicatorState::On, is_working: true };
                el().size(80.0, 80.0).child(status_light(indicator, !cx.is_reduced_motion(), &Palette::new(true)))
            },
            (80.0, 80.0),
            Env::new(true, 1.0),
        );
        rt.set_system_reduced_motion(reduced);
        let mut every_frame = rt.frame(0.0);
        let (mut frames, mut since) = (0, 0.0);
        for _ in 0..60 {
            since += STEP;
            if every_frame || rt.next_wake().is_some_and(|wake| wake.as_secs_f64() <= since) {
                every_frame = rt.frame(since);
                frames += 1;
                since = 0.0;
            }
        }
        frames
    }

    #[test]
    fn a_working_light_draws_about_twelve_frames_a_second_and_none_under_reduced_motion() {
        let frames = frames_in_a_second(false);
        assert!((10..=13).contains(&frames), "{frames} frames in a second");
        assert_eq!(frames_in_a_second(true), 0, "reduced motion");
    }

    #[test]
    fn working_halos_keep_breathing_while_the_window_is_on_screen_focused_or_not() {
        const STEP: f64 = 1.0 / 60.0;
        let mut rt = Runtime::new(
            State::new(Vec::new(), Prefs::default()),
            |s: &State, cx: &mut Cx<State>| {
                let ink = Palette::new(true);
                let indicator = Indicator { state: IndicatorState::On, is_working: true };
                let animate = s.animates_lights(cx.is_reduced_motion());
                row()
                    .child(el().key("box-row-a").child(status_light(indicator, animate, &ink)))
                    .child(el().key("box-row-b").child(status_light(indicator, animate, &ink)))
                    .child(text(s.now.to_string()))
            },
            (400.0, 80.0),
            Env::new(true, 1.0),
        );
        rt.update(|s, tx| crate::on_focus(s, true, tx));
        rt.frame(0.0);
        assert!(rt.next_wake().is_some(), "breathing while focused");
        let breathing = |rt: &mut Runtime<State>, phase: &str| {
            for _ in 0..12 {
                rt.update(|s, _| s.now += STEP);
                rt.frame(STEP);
                assert!(rt.next_wake().is_some(), "{phase}: the halos stopped");
            }
        };
        breathing(&mut rt, "before occlusion");

        // The macOS host can suspend and resume drawing without a change of key window.
        rt.set_live_visible(false);
        rt.update(|s, tx| crate::on_visibility(s, false, tx));
        rt.frame(STEP);
        rt.set_live_visible(true);
        rt.update(|s, tx| crate::on_visibility(s, true, tx));
        rt.frame(STEP);
        breathing(&mut rt, "after uncovering the key window");

        rt.set_live_visible(false);
        rt.update(|s, tx| {
            crate::on_visibility(s, false, tx);
            crate::on_focus(s, false, tx);
        });
        rt.frame(STEP);
        rt.set_live_visible(true);
        rt.update(|s, tx| crate::on_visibility(s, true, tx));
        rt.frame(STEP);
        assert_eq!(rt.state.window.presence(), Presence::Visible);
        breathing(&mut rt, "on screen but not the key window");

        // Minimised or hidden, they stop.
        rt.set_live_visible(false);
        rt.update(|s, tx| crate::on_visibility(s, false, tx));
        rt.frame(STEP);
        assert_eq!(rt.state.window.presence(), Presence::Hidden);
        // It settles within a few frames (the lights cool to still), then nothing animates.
        let settled = (0..120).any(|_| !rt.frame(STEP) && rt.next_wake().is_none());
        assert!(settled, "hidden: nothing animates");
    }
}
