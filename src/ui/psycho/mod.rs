//! Views written in TSX (`psycho/`), run by rune-psychoscript.
//!
//! - Rust keeps the state and everything that changes it. A scripted view gets a typed snapshot
//!   of what it shows (a model such as [`inspector::InspectorModel`]) and lays it out.
//! - A press in a script calls `dispatch({ type, … })` from `@app`. It must decode (serde) into
//!   [`Action`], and the view's `apply` runs it against `State` in the same transaction,
//!   re-checking what the Rust view would have disabled. A script never holds a reference into
//!   `State`.
//! - In tests `ts-rs` writes the models and [`Action`] to `psycho/model.ts`, and CI runs
//!   `tsc -p psycho` against it, so a field renamed on either side fails the build.
//! - Release builds run the copies of `psycho/` built into the binary (see `build.rs`); there is
//!   no disk path, environment variable or watcher in them. Only the `psycho-dev` feature reads
//!   `psycho/` from disk and reloads it on save. An optimised build refuses it unless it is the
//!   separate Discobox Dev app (`dev-app`), and CI checks the release binary has no reloader.
//!
//! Terminal, file tables, editors and text input, drag and drop, popups and key routing stay
//! in Rust. A scripted view that needs one places it as a host node.

#[cfg(all(feature = "psycho-dev", not(debug_assertions), not(feature = "dev-app")))]
compile_error!(
    "the psycho-dev feature loads UI scripts from disk: use it in debug builds, or build the separate \
     Discobox Dev app with --features dev-app"
);

pub mod activity;
pub mod boxes;
pub mod commands;
pub mod connections;
pub mod github;
pub mod harness;
pub mod harnesses;
pub mod home;
pub mod inspector;
pub mod managers;
mod model;
pub mod new_box;
pub mod onboarding;
pub mod panel;
pub mod pool;
pub mod settings;
pub mod shell;
pub mod signin;
pub mod tasks;
pub mod usage;
pub mod work;
pub mod workspace;

pub use model::{Action, BoxesAction, ShellAction};

use crate::app::State;
use crate::theme::{Palette, font};
use rune::{El, Tx};
use rune_psychoscript::{Data, JsFn, Script};
use serde::Serialize;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

mod apply;
mod host;
mod sources;
pub use apply::apply;
#[cfg(test)]
use host::icon;
use host::options;
#[cfg(feature = "psycho-dev")]
use sources::dev;
use sources::sources;
#[cfg(test)]
use sources::{embedded, model_mismatch};

/// `psycho/` as built into the binary: `(path, source)` for every `.ts`/`.tsx` file, written by
/// `build.rs`. Type-only files (`model.ts`) are erased at load.
const EMBEDDED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/psycho_sources.rs"));

/// The views `psycho/init.tsx` exports, each `name(view, model)`. Pinned on every VM start, so
/// a hot reload that drops one shows an error in its place instead of a stale view.
const VIEWS: [&str; 25] = [
    "inspector",
    "usageShelf",
    "boxList",
    "taskServices",
    "inbox",
    "workspaceHeader",
    "stoppedBar",
    "settingsPage",
    "commands",
    "poolResources",
    "settingsTabs",
    "settingsSheet",
    "harnessBody",
    "taskList",
    "newBox",
    "shellSidebar",
    "boxHeader",
    "managerPage",
    "workerActivity",
    "panel",
    "harnessesPage",
    "home",
    "onboardingHarness",
    "onboardingAgent",
    "signIn",
];

/// What a view that couldn't draw shows in its place: a visible panel naming the view and why, never
/// a blank page.
pub fn failure(name: &str, why: &str, p: &Palette) -> El {
    rune::col()
        .key(format!("view-failed-{name}"))
        .w_full()
        .gap(6.0)
        .padding(14.0)
        .child(rune::text(format!("The {name} view couldn’t be drawn")).font(font::HEADLINE).color(p.danger))
        .child(rune::text(why.to_owned()).wrap().font(font::CALLOUT).color(p.text_secondary).selectable(true))
}

/// The running script and what it asked for.
pub struct PsychoUi {
    script: Script,
    actions: Rc<RefCell<Vec<Action>>>,
    views: Rc<RefCell<[Option<JsFn>; VIEWS.len()]>>,
}

impl PsychoUi {
    /// Starts the scripts: from `psycho/` with hot reload under `psycho-dev`, otherwise from the
    /// copy built into the binary.
    pub fn start() -> PsychoUi {
        PsychoUi::start_as::<State>("ui")
    }

    /// The Settings window's own copy of the scripts, so its views run against `Settings`.
    pub fn start_settings() -> PsychoUi {
        PsychoUi::start_as::<crate::settings::Settings>("settings")
    }

    fn start_as<S: 'static>(name: &str) -> PsychoUi {
        let actions: Rc<RefCell<Vec<Action>>> = Rc::default();
        let views: Rc<RefCell<[Option<JsFn>; VIEWS.len()]>> = Rc::default();
        let script = Script::with_options(name, sources(), options::<S>(actions.clone(), views.clone()));
        #[cfg(feature = "psycho-dev")]
        if let Some(dir) = dev::dir()
            && let Err(e) = script.watch(&dir)
        {
            eprintln!("psycho: not watching {}: {e}", dir.display());
        }
        PsychoUi { script, actions, views }
    }

    pub fn set_waker(&self, waker: rune::Waker) {
        self.script.set_waker(waker);
    }

    /// Moves whenever script code runs or is reloaded. Rust memos around a scripted view include
    /// it, so a hot reload shows without anything else changing.
    pub fn version(&self) -> u64 {
        self.script.version()
    }

    /// Renders the exported view `name` with `model`, rebuilt only when the model, the script
    /// or the appearance changed. The model becomes a JS value only on a miss.
    pub fn render<M: Serialize + Hash>(&self, name: &'static str, model: &M, p: &Palette) -> El {
        self.render_in::<State, M>(name, model, p)
    }

    /// [`render`](Self::render) in a window whose state is `S`: the Settings window's views.
    pub fn render_in<S: 'static, M: Serialize + Hash>(&self, name: &'static str, model: &M, p: &Palette) -> El {
        let index = VIEWS.iter().position(|v| *v == name).expect("a view listed in VIEWS");
        let Some(f) = self.views.borrow()[index].clone() else {
            let why = self.script.error().map_or_else(|| format!("psycho/init.tsx exports no {name}"), |e| e.message);
            return rune::text(format!("The {name} view isn’t running: {why}"))
                .wrap()
                .font(font::CALLOUT)
                .color(p.danger)
                .padding(14.0);
        };
        // A model that can't become JSON would reach the script as null and throw there; say so
        // here, in words, instead of drawing nothing.
        let json = match serde_json::to_value(model) {
            Ok(json) => json,
            Err(e) => return failure(name, &format!("its data can’t be read: {e}"), p),
        };
        let mut hasher = std::hash::DefaultHasher::new();
        model.hash(&mut hasher);
        let result = self
            .script
            .render_fn_with::<S>(name, hasher.finish(), p.dark, &f, |ctx| vec![Data::from_json(&json).to_val(ctx)]);
        #[cfg(feature = "psycho-dev")]
        dev::note_reload_rendered(&self.script);
        match result {
            Ok(Some(el)) => el,
            // A view that returns nothing leaves a blank page, which says nothing. Say so.
            Ok(None) => failure(name, "it drew nothing", p),
            Err(err) => self.script.error_card::<S>(&err, p.dark),
        }
    }

    /// Runs due script tasks and the actions they asked for. True when anything ran.
    pub fn poll(s: &mut State, now: f64, tx: &mut Tx) -> bool {
        let ran = s.psycho.script.poll(now, tx);
        #[cfg(feature = "psycho-dev")]
        if let Some(notice) = dev::check(&s.psycho.script) {
            s.notice = Some(notice);
        }
        let pending: Vec<Action> = s.psycho.actions.borrow_mut().drain(..).collect();
        let acted = !pending.is_empty();
        for action in pending {
            apply(s, action, Some(tx));
        }
        ran || acted
    }

    /// [`poll`](Self::poll) for the Settings window.
    pub fn poll_settings(w: &mut crate::settings::Settings, now: f64, tx: &mut Tx) -> bool {
        let ran = w.psycho.script.poll(now, tx);
        let pending: Vec<Action> = w.psycho.actions.borrow_mut().drain(..).collect();
        let acted = !pending.is_empty();
        for action in pending {
            settings::apply(w, action, Some(tx));
        }
        ran || acted
    }

    #[cfg(test)]
    pub(crate) fn script(&self) -> &Script {
        &self.script
    }
}

thread_local! {
    /// Elements Rust built for the render in progress, by name (`with_slots`).
    static SLOTS: RefCell<Vec<(String, El)>> = const { RefCell::new(Vec::new()) };
}

/// Runs `f` (a render) with `slots` available to the script's `slot` host node: elements that
/// need the window's state to build, such as a text field bound to a `TextEdit`, which a host
/// node can't reach (docs/RUNE-REQUESTS.md). The model must hash whatever the slots show, so
/// the script renders again when it changes.
pub fn with_slots<R>(slots: Vec<(String, El)>, f: impl FnOnce() -> R) -> R {
    SLOTS.with(|cell| *cell.borrow_mut() = slots);
    let r = f();
    SLOTS.with(|cell| cell.borrow_mut().clear());
    r
}

#[cfg(test)]
mod tests;
