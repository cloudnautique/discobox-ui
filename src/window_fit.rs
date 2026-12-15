//! Keep a window on the screen it opens on.
//!
//! A window's default size is in points; on a small or scaled screen it can be larger than the
//! screen, and what falls off the edge (a sheet's buttons) can't be reached. The first time a
//! window shows, it is cut down to the primary display's work area.

use rune::Tx;

/// What fraction of the work area a window may take, so its title bar and edges stay in view.
const WIDTH_SHARE: f64 = 0.96;
const HEIGHT_SHARE: f64 = 0.92;

/// `wanted` (points) cut down to fit `work_area` (device pixels) at `scale`.
pub fn fit(wanted: (f32, f32), work_area: (u32, u32), scale: f64) -> (f32, f32) {
    let scale = if scale >= 1.0 { scale } else { 1.0 };
    let max_w = (f64::from(work_area.0) / scale * WIDTH_SHARE) as f32;
    let max_h = (f64::from(work_area.1) / scale * HEIGHT_SHARE) as f32;
    (wanted.0.min(max_w), wanted.1.min(max_h))
}

/// Resize this window to fit the primary display, and let it shrink below `min` when the screen
/// is smaller than that. True when it changed the size.
pub fn apply(tx: &mut Tx, wanted: (f32, f32), min: (f32, f32)) -> bool {
    let displays = rune::displays();
    let Some(display) = displays.iter().find(|d| d.primary).or_else(|| displays.first()) else { return false };
    let (_, area) = display.work_area();
    if area.0 == 0 || area.1 == 0 {
        return false;
    }
    let size = fit(wanted, area, display.scale);
    crate::diag::log(
        "window",
        format!(
            "display {}x{} px at scale {}, work area {}x{}: window {}x{} pt -> {}x{} pt",
            display.size.0, display.size.1, display.scale, area.0, area.1, wanted.0, wanted.1, size.0, size.1
        ),
    );
    if size == wanted {
        return false;
    }
    tx.set_window_size_limits(Some((min.0.min(size.0), min.1.min(size.1))), None);
    tx.resize_window_instant(size);
    true
}

#[cfg(test)]
mod tests {
    use super::fit;

    #[test]
    fn a_window_bigger_than_the_screen_is_cut_down_and_one_that_fits_is_left() {
        // 1280x1024 pixels at 2x: 640x512 points of room.
        let (w, h) = fit((1320.0, 850.0), (1280, 1024), 2.0);
        assert!(w <= 640.0 * 0.96 + 0.01 && h <= 512.0 * 0.92 + 0.01, "{w}x{h}");
        // A big screen leaves the default alone.
        assert_eq!(fit((1320.0, 850.0), (3392, 1900), 2.0), (1320.0, 850.0));
        // A scale below 1 (or unknown) counts as 1.
        assert_eq!(fit((640.0, 680.0), (1000, 1000), 0.0), (640.0, 680.0));
    }
}
