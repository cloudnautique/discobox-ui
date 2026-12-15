//! The new shell's sidebar (nav B): Rust's frame around `psycho/shell/sidebar.tsx`.

use super::psycho::shell;
use crate::app::State;
use crate::theme::Palette;
use rune::El;

/// Nav B's width.
pub const WIDTH: f32 = 232.0;

pub fn sidebar(s: &State, animate_lights: bool, p: &Palette) -> El {
    rune::memo(
        "js:ui:shellSidebar",
        (
            s.inventory_view_revision(),
            &s.prefs.scope,
            &s.selection.selected(),
            &s.selection.picks(),
            &s.boxes.pending(),
            s.shell.page(),
            s.harness_health(),
            animate_lights,
            p.dark,
            // A hot-reloaded script shows without anything else changing.
            s.psycho.version(),
        ),
        || s.psycho.render("shellSidebar", &shell::model(s, animate_lights), p),
    )
}
