//! Pixel parity between a Rust view and its PsychoScript port. It gates only the PR that moves a
//! view: that PR deletes the Rust view and its `parity_*` tests once they pass, so between ports
//! nothing calls [`with_rust_views`].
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
use rune::{Cx, El, Env, Runtime};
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
    /// The accessibility tree (`Runtime::a11y_json`): roles, names, states and actions, which
    /// pixels can't show.
    pub a11y: String,
}

/// A headless GPU, or `None` (after one skip line) when there is no adapter and
/// `RUNE_ALLOW_NO_GPU=1` is set. Without that variable a missing adapter fails the test, so CI
/// can't pass by skipping parity.
pub fn gpu() -> Option<GpuLease> {
    // With no graphics library at all, wgpu's GL backend panics inside a destructor, which aborts
    // the whole test run. Look first, and skip (or fail, as without a GPU) in the ordinary way.
    if !graphics_stack_present(&LIBRARIES) {
        if std::env::var_os("RUNE_ALLOW_NO_GPU").is_some_and(|v| v == "1") {
            eprintln!("skipping: no graphics library (EGL or Vulkan) on this computer");
            return None;
        }
        panic!("no graphics library (EGL or Vulkan) on this computer; set RUNE_ALLOW_NO_GPU=1 to skip parity");
    }
    // Two headless devices at once fail on some drivers (EGL `BadAccess`), and the tests run in
    // parallel: one lease at a time, held until the test lets go of it.
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let lock = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    Gpu::test_headless().map(|gpu| GpuLease { gpu, _lock: lock })
}

/// A headless GPU and the lock that keeps every other test off one until this lease drops
/// (cc2:M9).
pub struct GpuLease {
    // Field order: the device goes before the lock is released.
    gpu: Gpu,
    _lock: std::sync::MutexGuard<'static, ()>,
}

impl std::ops::Deref for GpuLease {
    type Target = Gpu;
    fn deref(&self) -> &Gpu {
        &self.gpu
    }
}

/// The libraries a headless GPU can come from on this platform: any one of them is enough.
#[cfg(target_os = "linux")]
const LIBRARIES: [&str; 3] = ["libEGL.so.1", "libvulkan.so.1", "libGL.so.1"];
#[cfg(not(target_os = "linux"))]
const LIBRARIES: [&str; 0] = [];

/// Whether one of `names` loads (always true where the platform brings its own, as macOS and
/// Windows do: `names` is empty there).
fn graphics_stack_present(names: &[&str]) -> bool {
    names.is_empty()
        // SAFETY: only loads the library to see that it can be; no symbol is called.
        || names.iter().any(|n| unsafe { libloading::Library::new(n) }.is_ok())
}

/// Renders `s` in a `size` window in dark or light mode. Frames advance a fixed clock, so
/// spinners and fades land on the same phase in every render.
pub fn render(gpu: &Gpu, s: State, size: (u32, u32), dark: bool) -> Frame {
    render_view(gpu, s, crate::ui::view, size, dark)
}

/// [`render`] for any window: its state and its view (the Settings window's).
pub fn render_view<S: 'static>(gpu: &Gpu, s: S, view: fn(&S, &mut Cx<S>) -> El, size: (u32, u32), dark: bool) -> Frame {
    let mut rt = Runtime::new(s, view, (size.0 as f32, size.1 as f32), Env::new(dark, 1.0));
    // Enough frames for layout, image decode and the script's first build to settle.
    for i in 0..6 {
        rt.frame(i as f64 * 0.25);
    }
    let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
    let target = Offscreen::new(&gpu.device, size.0, size.1);
    renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
    Frame { width: size.0, height: size.1, rgba: target.read(&gpu.device), a11y: rt.a11y_json() }
}

/// Writes `frame` to `target/snapshots/parity/<name>-frame.png`, for a reviewer to look at.
pub fn keep(name: &str, frame: &Frame) {
    let _ = write_png(&snapshot_path(name, "frame"), frame.width, frame.height, &frame.rgba);
}

/// The darkest pixel's luminance (0–255) inside the text box labelled `name`, by its
/// accessibility rect: whether its text has ink on a light background. Only text boxes match, so
/// a visible label with the same words (a scripted sheet draws one) can't stand in for the field.
/// `None` when no text box has that label.
pub fn darkest_in(frame: &Frame, name: &str) -> Option<u8> {
    let items: Vec<serde_json::Value> = serde_json::from_str(&frame.a11y).ok()?;
    let rect = items.iter().find(|item| item["o"] == "textbox" && item["t"] == name)?["r"].as_array()?.clone();
    let [x, y, w, h] = [0, 1, 2, 3].map(|i| rect[i].as_f64().unwrap_or_default());
    // Inside the border and the corner radius, where only the fill and the text are.
    let (x0, y0) = ((x + 3.0).max(0.0) as u32, (y + 3.0).max(0.0) as u32);
    let (x1, y1) = (((x + w - 3.0) as u32).min(frame.width), ((y + h - 3.0) as u32).min(frame.height));
    let mut darkest = 255u8;
    for py in y0..y1 {
        for px in x0..x1 {
            let [r, g, b, _] = pixels(&frame.rgba)[(py * frame.width + px) as usize];
            let luminance = (0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)) as u8;
            darkest = darkest.min(luminance);
        }
    }
    Some(darkest)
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

/// What an accessibility item may differ in between the two renders: only `p`, the node's
/// internal path, because a scripted view's subtree sits under the script's own root
/// (`…/js:ui:inspector/…` where the Rust view has `…/inspector/…`). Everything a screen reader or
/// automation sees is compared: kind, role, label and text, key (`i`), rect, font, description,
/// checked/selected/disabled state, actions and the rest.
const A11Y_IGNORED: &[&str] = &["p"];

fn a11y_items(json: &str) -> Vec<serde_json::Value> {
    let mut items: Vec<serde_json::Value> = serde_json::from_str(json).expect("a11y_json is a JSON array");
    for item in &mut items {
        if let Some(fields) = item.as_object_mut() {
            fields.retain(|field, _| !A11Y_IGNORED.contains(&field.as_str()));
        }
    }
    items
}

/// Fails unless `rust` and `script` have the same accessibility tree and identical pixels. On a
/// pixel mismatch both frames and a diff (differing pixels in magenta over a dimmed copy of the
/// Rust frame) are written for inspection; on a tree mismatch, both trees.
pub fn assert_same(name: &str, rust: &Frame, script: &Frame) {
    let (rust_items, script_items) = (a11y_items(&rust.a11y), a11y_items(&script.a11y));
    if rust_items != script_items {
        let dir = snapshot_path(name, "x").with_file_name("");
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join(format!("{name}-rust.a11y.json")), &rust.a11y);
        let _ = std::fs::write(dir.join(format!("{name}-script.a11y.json")), &script.a11y);
        let at = rust_items
            .iter()
            .zip(&script_items)
            .position(|(a, b)| a != b)
            .unwrap_or(rust_items.len().min(script_items.len()));
        panic!(
            "{name}: the accessibility trees differ at item {at} ({} vs {} items)\n rust:   {:?}\n script: {:?}\nsee {}",
            rust_items.len(),
            script_items.len(),
            rust_items.get(at),
            script_items.get(at),
            dir.join(format!("{name}-script.a11y.json")).display()
        );
    }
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
    #[test]
    fn a_missing_graphics_library_is_found_out_before_wgpu_is_asked() {
        assert!(!super::graphics_stack_present(&["libdefinitely-not-a-graphics-library.so.9"]));
        assert!(super::graphics_stack_present(&[]), "platforms that bring their own are never skipped");
    }

    /// cc2:M9. Headless devices are leased one at a time, whatever order the tests run in.
    #[test]
    fn two_gpu_leases_are_never_held_at_once() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        static HELD: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        let workers: Vec<_> = (0..4)
            .map(|_| {
                std::thread::spawn(|| {
                    let Some(_lease) = super::gpu() else { return };
                    let now = HELD.fetch_add(1, SeqCst) + 1;
                    MOST.fetch_max(now, SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    HELD.fetch_sub(1, SeqCst);
                })
            })
            .collect();
        for w in workers {
            w.join().unwrap();
        }
        assert!(MOST.load(SeqCst) <= 1, "{} leases at once", MOST.load(SeqCst));
    }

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
