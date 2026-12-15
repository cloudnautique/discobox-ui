//! How wide the new shell's sidebar is: the person's choice, kept within what the window allows.

/// Nav B's default width.
pub const WIDTH: f32 = 232.0;
/// Narrower and the rows stop being readable.
pub const MIN: f32 = 200.0;
/// The handle's hit area, laid over the one-pixel line between the sidebar and the main area, so
/// the layout is the same with or without it.
pub const HANDLE: f32 = 6.0;
/// The main area is never squeezed under this by a wide sidebar.
const MAIN_MIN: f32 = 480.0;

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
