//! The new shell's sidebar (nav B): Rust's frame around `psycho/shell/sidebar.tsx`.

use super::psycho::shell;
use crate::app::State;
use crate::theme::Palette;
use rune::El;

/// Nav B's width.
pub const WIDTH: f32 = 232.0;

/// What the sidebar shows is its whole model, so the model is the memo's key: a collapsed section,
/// the archived disclosure, usage, a filter or any other input that changes a row changes the key
/// (cx:t38, cc:t56). A key of chosen parts missed some of them and left a warm sidebar stale.
pub fn sidebar(s: &State, animate_lights: bool, p: &Palette) -> El {
    let model = shell::model(s, animate_lights);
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
