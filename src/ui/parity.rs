//! Pixel parity between a Rust view and its PsychoScript port.
//!
//! [`render`] draws the whole window for a `State` into an offscreen target on a headless GPU,
//! the way the app's window would, and returns the RGBA bytes. A parity test renders the same
//! demo state twice, once with the Rust view and once with the script, and [`assert_same`]
//! demands identical bytes. Both frames come from one process with the same fonts, so the check
//! needs no stored golden images and holds on any machine with a GPU adapter (lavapipe in CI).
//!
//! On a mismatch the two frames and a diff are written to `target/snapshots/parity/` and the
//! test fails with the bounding box of the pixels that differ.

use crate::app::State;
use rune::render::{Gpu, OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
use rune::{Env, Runtime};
use std::path::PathBuf;

thread_local! {
    static RUST_ORACLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// True while [`with_rust_views`] renders: views that moved to a script draw their Rust
/// original instead. Thread-local, so parallel tests don't see each other's switch.
pub fn rust_oracle() -> bool {
    RUST_ORACLE.get()
}

/// Runs `f` with the Rust originals of scripted views drawing in their place.
pub fn with_rust_views<R>(f: impl FnOnce() -> R) -> R {
    RUST_ORACLE.set(true);
    let r = f();
    RUST_ORACLE.set(false);
    r
}

/// The main window's size in the parity scenes; the same as the `--snap` default.
pub const SIZE: (u32, u32) = (1320, 850);

pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A headless GPU, or `None` (after one skip line) when there is no adapter and
/// `RUNE_ALLOW_NO_GPU=1` is set. Without that variable a missing adapter fails the test, so CI
/// can't pass by skipping parity.
pub fn gpu() -> Option<Gpu> {
    Gpu::test_headless()
}

/// Renders `s` in a `size` window in dark or light mode. Frames advance a fixed clock, so
/// spinners and fades land on the same phase in every render.
pub fn render(gpu: &Gpu, s: State, size: (u32, u32), dark: bool) -> Frame {
    let mut rt = Runtime::new(s, crate::ui::view, (size.0 as f32, size.1 as f32), Env::new(dark, 1.0));
    // Enough frames for layout, image decode and the script's first build to settle.
    for i in 0..6 {
        rt.frame(i as f64 * 0.25);
    }
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let target = Offscreen::new(&gpu.device, size.0, size.1);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
    Frame { width: size.0, height: size.1, rgba: target.read(&gpu.device) }
}

/// The smallest rectangle `(x0, y0, x1, y1)` (exclusive end) holding every differing pixel, and
/// how many differ; `None` when the frames are identical.
pub fn difference(a: &Frame, b: &Frame) -> Option<((u32, u32, u32, u32), usize)> {
    assert_eq!((a.width, a.height), (b.width, b.height), "frames of different sizes");
    let (mut x0, mut y0, mut x1, mut y1, mut n) = (u32::MAX, u32::MAX, 0, 0, 0);
    for (i, (pa, pb)) in pixels(&a.rgba).iter().zip(pixels(&b.rgba)).enumerate() {
        if pa != pb {
            let (x, y) = (i as u32 % a.width, i as u32 / a.width);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
            n += 1;
        }
    }
    (n > 0).then_some(((x0, y0, x1, y1), n))
}

/// RGBA bytes as pixels.
fn pixels(rgba: &[u8]) -> &[[u8; 4]] {
    rgba.as_chunks::<4>().0
}

/// `target/snapshots/parity/<name>-<suffix>.png`.
fn snapshot_path(name: &str, suffix: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("target/snapshots/parity/{name}-{suffix}.png"))
}

/// Fails unless `rust` and `script` are identical, after writing both and a diff (differing
/// pixels in magenta over a dimmed copy of the Rust frame) for inspection.
pub fn assert_same(name: &str, rust: &Frame, script: &Frame) {
    let Some(((x0, y0, x1, y1), n)) = difference(rust, script) else {
        // Keep the script frame for reviewers: it is what the app now shows.
        let _ = write_png(&snapshot_path(name, "script"), script.width, script.height, &script.rgba);
        return;
    };
    let mut diff = rust.rgba.clone();
    for (d, (pa, pb)) in diff.as_chunks_mut::<4>().0.iter_mut().zip(pixels(&rust.rgba).iter().zip(pixels(&script.rgba)))
    {
        if pa == pb {
            for c in &mut d[..3] {
                *c /= 3;
            }
        } else {
            *d = [255, 0, 255, 255];
        }
    }
    for (suffix, frame) in [("rust", &rust.rgba), ("script", &script.rgba), ("diff", &diff)] {
        let _ = write_png(&snapshot_path(name, suffix), rust.width, rust.height, frame);
    }
    panic!("{name}: {n} pixels differ in x {x0}..{x1}, y {y0}..{y1}; see {}", snapshot_path(name, "diff").display());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::BoxRef;
    use crate::prefs::Prefs;

    fn inspector_demo() -> State {
        let mut s = State::new(vec![crate::hosts::demo()], Prefs::default());
        s.jobs.set_inline(true);
        s.connect_all();
        for _ in 0..4 {
            s.tick(0.0);
        }
        s.select(BoxRef::new("demo", "demo-ui"));
        s.prefs.inspector_open = true;
        for _ in 0..4 {
            s.tick(0.0);
        }
        s
    }

    /// The harness itself: two renders of one state match, and a one-field change is caught.
    #[test]
    fn parity_harness_is_deterministic_and_sensitive() {
        let Some(gpu) = gpu() else { return };
        let a = render(&gpu, inspector_demo(), SIZE, true);
        let b = render(&gpu, inspector_demo(), SIZE, true);
        assert_same("harness-self", &a, &b);
        let mut changed = inspector_demo();
        changed.prefs.inspector_section = "box".into();
        let c = render(&gpu, changed, SIZE, true);
        assert!(difference(&a, &c).is_some(), "switching the inspector section changed no pixels");
    }
}
