//! Views. Each takes the state and the palette and returns elements; handlers change `State`.

pub mod icons;
mod sidebar;
mod widgets;
mod workspace;

use crate::app::State;
use crate::theme::{Palette, font};
use rune::{Cx, El, col, el, row, text};
use widgets::{hairline_v, icon_button};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = Palette::new(s.appearance.is_dark(cx.system_dark()));
    col().key("root").w_full().h_full().fill(p.canvas)
        .child(toolbar(s, &p))
        .child(row().grow(1.0).min_h(0.0).w_full()
            .child(sidebar::sidebar(s, &p))
            .child(hairline_v(&p))
            .child(workspace::workspace(s, &p)))
}

/// The window's toolbar. On macOS it sits in the transparent titlebar beside the traffic lights.
fn toolbar(s: &State, p: &Palette) -> El {
    let title = if s.is_demo() { format!("{} · Demo", s.computer.name) } else { s.computer.name.clone() };
    row().key("toolbar")
        .w_full()
        .h(38.0)
        .pl(if cfg!(target_os = "macos") { 80.0 } else { 10.0 })
        .pr(10.0)
        .gap(4.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .window_drag()
        .child(icon_button("toggle-sidebar", &icons::SIDEBAR, "Toggle sidebar", p))
        .child(text("Discobox").font(font::HEADLINE).color(p.text).pl(6.0))
        .child(text(title).font(font::CALLOUT).color(p.text_tertiary).pl(8.0))
        .child(el().grow(1.0))
        .child(icon_button("new-box", &icons::PLUS, "New box", p))
        .child(icon_button("refresh", &icons::REFRESH, "Refresh workspace", p).on_press(|s: &mut State| s.refresh()))
        .child(icon_button("toggle-inspector", &icons::INSPECTOR, "Toggle inspector", p)
            .on_press(|s: &mut State| s.inspector_open = !s.inspector_open))
}
