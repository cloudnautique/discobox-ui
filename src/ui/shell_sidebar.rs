//! The new shell's sidebar (nav B): Rust's frame around `psycho/shell/sidebar.tsx`, and the handle
//! on its right edge that resizes it.

use super::psycho::shell;
use super::psycho::usage::Number;
use crate::app::State;
use crate::theme::Palette;
use rune::{Cursor, El, Key, Phase, el};

/// Nav B's default width.
pub const WIDTH: f32 = 232.0;
/// Narrower and the rows stop being readable.
pub const MIN: f32 = 200.0;
/// The handle's hit area, laid over the one-pixel line between the sidebar and the main area, so
/// the layout is the same with or without it.
pub const HANDLE: f32 = 6.0;
/// The main area is never squeezed under this by a wide sidebar.
const MAIN_MIN: f32 = 480.0;
/// An arrow key moves the edge this far.
const STEP: f32 = 8.0;

/// The widest the sidebar may be in a window this wide: 45% of it, leaving the main area its
/// minimum, and never under the default (a very small window keeps the sidebar it always had).
pub fn max_width(window: f32) -> f32 {
    (window * 0.45).min(window - MAIN_MIN - HANDLE).max(WIDTH)
}

/// The width to draw: what the person chose (or the default), kept between the bounds this window
/// allows, so a window made smaller squeezes it and made larger gives it back.
pub fn width(chosen: Option<f64>, window: f32) -> f32 {
    let wanted = chosen.map_or(WIDTH, |w| w as f32);
    wanted.clamp(MIN, max_width(window))
}

/// What the sidebar shows is its whole model, so the model is the memo's key: a collapsed section,
/// the archived disclosure, usage, a filter or any other input that changes a row changes the key
/// (cx:t38, cc:t56). A key of chosen parts missed some of them and left a warm sidebar stale. The
/// live width is part of the model.
pub fn sidebar(s: &State, animate_lights: bool, window: f32, p: &Palette) -> El {
    let mut model = shell::model(s, animate_lights);
    model.width = Number(f64::from(width(s.prefs.shell_sidebar_width, window)));
    rune::memo(
        "js:ui:shellSidebar",
        (
            &model,
            animate_lights,
            p.dark,
            // A hot-reloaded script shows without anything else changing.
            s.psycho.version(),
        ),
        || s.psycho.render("shellSidebar", &model, p),
    )
}

/// The drag handle on the sidebar's right edge, a child of the edge's line. Dragging sets the width, an arrow key moves it by
/// eight, a double press brings back the default. The drag is cumulative from the press, so the
/// width follows the pointer; each result is kept within this window's bounds.
pub fn handle(s: &State, window: f32) -> El {
    let now = width(s.prefs.shell_sidebar_width, window);
    el().key("sidebar-resize")
        .w(HANDLE)
        .h_full()
        .cursor(Cursor::ResizeEw)
        .role("separator")
        .label("Resize the sidebar")
        .help("Drag to resize the sidebar. Arrow keys nudge it, double-click resets it.")
        .focusable(true)
        .absolute(-(HANDLE - 1.0) / 2.0, 0.0)
        .on_drag(move |s: &mut State, drag, _| match drag.phase {
            Phase::Down => s.sidebar.set_resize_origin(Some(now)),
            Phase::Move => {
                if let Some(origin) = s.sidebar.resize_origin() {
                    s.set_shell_sidebar_width(Some(origin + drag.dx), window, false);
                }
            }
            Phase::Up => {
                s.sidebar.set_resize_origin(None);
                s.prefs_changed();
            }
        })
        .on_key(move |s: &mut State, ev, _| {
            let to = match ev.key {
                Key::Left => now - STEP,
                Key::Right => now + STEP,
                _ => return false,
            };
            s.set_shell_sidebar_width(Some(to), window, true);
            true
        })
        .on_double_press(|s: &mut State| s.set_shell_sidebar_width(None, 0.0, true))
}

impl State {
    /// Sets the sidebar's width (None is the default), within this window's bounds; `save` writes
    /// it to the preferences now, a drag does that when it ends.
    pub fn set_shell_sidebar_width(&mut self, to: Option<f32>, window: f32, save: bool) {
        self.prefs.shell_sidebar_width = to.map(|w| f64::from(width(Some(f64::from(w)), window).round()));
        if save {
            self.prefs_changed();
        }
    }
}
