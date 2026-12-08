//! Throwaway design scenes: TSX wireframes under `design/<set>/`, rendered to PNG with real Rune
//! layout on the same headless GPU path the parity tests use (`ui::parity`).
//!
//! Each set has a `scenes.json` listing `{ "export": "<function>", "file": "<png name>",
//! "size": [w, h] }`, and an entry `scenes.tsx` exporting those functions as `name(view)`. The
//! scripts run with this app's palette, host nodes and `@app` module (`options`), so a wireframe
//! can later seed a real view. Nothing here is reachable from the app: it is test-only and
//! ignored by default.
//!
//! ```sh
//! cargo test design_onboarding -- --ignored     # writes docs/design/onboarding/*.png
//! ```

use super::{Script, Sources, options};
use crate::app::State;
use crate::prefs::Prefs;
use crate::ui::parity;
use rune::render::{OFFSCREEN_FORMAT, Offscreen, Renderer, write_png};
use rune::{Cx, El, Env, Runtime};
use serde::Deserialize;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

/// The PNGs are drawn at this device scale, so text stays legible when GitHub scales them down.
const SCALE: f32 = 2.0;

#[derive(Deserialize)]
struct Scene {
    export: String,
    file: String,
    size: (u32, u32),
}

thread_local! {
    /// The design script and the export the next frame draws.
    static CURRENT: RefCell<Option<(Rc<Script>, String)>> = const { RefCell::new(None) };
}

/// A whole-window view that draws the current design export instead of the app.
fn view(_: &State, _: &mut Cx<State>) -> El {
    CURRENT.with(|c| {
        let c = c.borrow();
        let (script, name) = c.as_ref().expect("a design scene is set");
        script.render_uncached::<State>(name, false)
    })
}

fn render_set(set: &str, out: &Path) {
    let Some(gpu) = parity::gpu() else { return };
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let dir = root.join("design").join(set);
    let scenes: Vec<Scene> =
        serde_json::from_slice(&std::fs::read(dir.join("scenes.json")).expect("scenes.json")).expect("scene list");
    let sources = Sources::from_dir(&dir).expect("design sources").entry("scenes.tsx");
    let script = Rc::new(Script::with_options("design", sources, options(Rc::default(), Rc::default())));
    if let Some(e) = script.error() {
        panic!("design/{set}: {}", e.message);
    }
    std::fs::create_dir_all(out).unwrap();
    for scene in scenes {
        CURRENT.with(|c| *c.borrow_mut() = Some((script.clone(), scene.export.clone())));
        let (w, h) = scene.size;
        let s = State::new(vec![crate::hosts::demo()], Prefs::default());
        let mut rt = Runtime::new(s, view, (w as f32, h as f32), Env::new(false, SCALE));
        for i in 0..4 {
            rt.frame(i as f64 * 0.25);
        }
        let (pw, ph) = ((w as f32 * SCALE) as u32, (h as f32 * SCALE) as u32);
        let mut renderer = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let target = Offscreen::new(&gpu.device, pw, ph);
        renderer.render_runtime_to_offscreen(&gpu.device, &gpu.queue, &target, &mut rt);
        write_png(&out.join(&scene.file), pw, ph, &target.read(&gpu.device)).unwrap();
        if let Some(e) = script.error() {
            panic!("design/{set} {}: {}", scene.export, e.message);
        }
    }
}

#[test]
#[ignore = "renders design wireframes into docs/; run with --ignored"]
fn design_onboarding() {
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("docs/design/onboarding");
    render_set("onboarding", &out);
}
