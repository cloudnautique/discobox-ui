//! Views written in TSX (`psycho/`), run by rune-psychoscript.
//!
//! - Rust keeps the state and everything that changes it. A scripted view gets a typed snapshot
//!   of what it shows (a model such as [`inspector::InspectorModel`]) and lays it out.
//! - A press in a script calls its area's sender (`psycho/send.ts`). It must decode (serde) into
//!   the window's root action ([`Action`] or [`SettingsAction`]), and the area's `apply` runs it
//!   against the window's state in the same transaction, re-checking what the Rust view would
//!   have disabled. A script never holds a reference into that state.
//! - In tests `ts-rs` writes the models and actions to `psycho/model/<area>.ts`, and CI runs
//!   `tsc -p psycho` against them, so a field renamed on either side fails the build.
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

mod action;
pub mod activity;
pub mod archived;
pub mod asks;
pub mod asks_page;
pub mod boxes;
pub mod bulk;
pub mod chat;
pub mod commands;
pub mod composer;
pub mod github;
pub mod harness;
pub mod harnesses;
pub mod home;
pub mod inspector;
pub mod managers;
pub mod new_box;
pub mod onboarding;
pub mod pane;
pub mod panel;
pub mod pool;
pub mod rail;
pub mod review;
pub mod review_credentials;
pub mod review_setup;
pub mod settings;
pub mod shell;
pub mod signin;
pub mod statusbar;
pub mod taskboard;
pub mod tasks;
pub mod usage;
pub mod usage_card;
pub mod work;
pub mod workspace;

pub use action::{Action, RootAction, SettingsAction};
#[cfg(test)]
pub use action::{apply, apply_settings};

use crate::theme::{Palette, font};
use rune::{El, Tx};
use rune_psychoscript::{Data, JsFn, Script};
use serde::Serialize;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

mod host;
mod sources;
#[cfg(test)]
use host::icon;
use host::options;
#[cfg(feature = "psycho-dev")]
use sources::dev;
use sources::sources;
#[cfg(test)]
use sources::{built_model, disk_model, embedded, model_mismatch};

/// `psycho/` as built into the binary: `(path, source)` for every `.ts`/`.tsx` file, written by
/// `build.rs`. Type-only files (`model.ts`) are erased at load.
const EMBEDDED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/psycho_sources.rs"));

/// The views `psycho/init.tsx` exports, each `name(view, model)`. Pinned on every VM start, so
/// a hot reload that drops one shows an error in its place instead of a stale view.
const VIEWS: [&str; 29] = [
    "settingsPage",
    "commands",
    "poolResources",
    "settingsTabs",
    "settingsSheet",
    "harnessBody",
    "newBox",
    "shellSidebar",
    "statusBar",
    "boxHeader",
    "managerPage",
    "workerActivity",
    "panel",
    "servicesRail",
    "harnessesPage",
    "home",
    "onboardingHarness",
    "onboardingAgent",
    "signIn",
    "workInbox",
    "taskList",
    "taskHeader",
    "taskServices",
    // Act 6's lanes, empty until each fills its own.
    "chat",
    "chatComposer",
    "managerPane",
    "paneActivity",
    "asksPage",
    "taskboard",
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

/// One window's running script and what it asked for, `A` being everything it may ask.
pub struct PsychoUi<A = Action> {
    script: Script,
    actions: Rc<RefCell<Vec<A>>>,
    views: Rc<RefCell<[Option<JsFn>; VIEWS.len()]>>,
    /// For each view, the hash of the last model that couldn't become JSON, and why.
    unreadable: RefCell<[Option<(u64, String)>; VIEWS.len()]>,
}

impl PsychoUi {
    /// Starts the scripts: from `psycho/` with hot reload under `psycho-dev`, otherwise from the
    /// copy built into the binary.
    pub fn start() -> PsychoUi {
        PsychoUi::start_as("ui")
    }
}

impl PsychoUi<SettingsAction> {
    /// The Settings window's own copy of the scripts, so its views run against `Settings`.
    pub fn start_settings() -> Self {
        PsychoUi::start_as("settings")
    }
}

impl<A: RootAction> PsychoUi<A> {
    fn start_as(name: &str) -> Self {
        let actions: Rc<RefCell<Vec<A>>> = Rc::default();
        let views: Rc<RefCell<[Option<JsFn>; VIEWS.len()]>> = Rc::default();
        let script = Script::with_options(name, sources(), options(actions.clone(), views.clone()));
        #[cfg(feature = "psycho-dev")]
        if let Some(dir) = dev::dir()
            && let Err(e) = script.watch(&dir)
        {
            eprintln!("psycho: not watching {}: {e}", dir.display());
        }
        PsychoUi { script, actions, views, unreadable: RefCell::new(std::array::from_fn(|_| None)) }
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
    /// or the appearance changed (or, with slots, every time). The model becomes a JS value only
    /// on a miss.
    pub fn render<M: Serialize + Hash>(&self, name: &'static str, model: &M, p: &Palette) -> El {
        let index = VIEWS.iter().position(|v| *v == name).expect("a view listed in VIEWS");
        let Some(f) = self.views.borrow()[index].clone() else {
            let why = self.script.error().map_or_else(|| format!("psycho/init.tsx exports no {name}"), |e| e.message);
            return rune::text(format!("The {name} view isn’t running: {why}"))
                .wrap()
                .font(font::CALLOUT)
                .color(p.danger)
                .padding(14.0);
        };
        let mut hasher = std::hash::DefaultHasher::new();
        model.hash(&mut hasher);
        let hash = hasher.finish();
        // A model that can't become JSON would reach the script as null and throw there; say so
        // here, in words, instead of drawing nothing. It is found on a miss, and an equal model
        // (the same hash) can't become JSON either, so it is said again without asking the script.
        if let Some((failed, why)) = &self.unreadable.borrow()[index]
            && *failed == hash
        {
            return failure(name, why, p);
        }
        let unreadable: RefCell<Option<String>> = RefCell::default();
        let args = |ctx: &mut rune_psychoscript::HostCtx<'_>| {
            #[cfg(test)]
            tests::SERIALISED.set(tests::SERIALISED.get() + 1);
            match serde_json::to_value(model) {
                Ok(json) => vec![Data::from_json(&json).to_val(ctx)],
                Err(e) => {
                    *unreadable.borrow_mut() = Some(format!("its data can’t be read: {e}"));
                    vec![Data::Nil.to_val(ctx)]
                }
            }
        };
        // A render with slots holds elements Rust built from the window's state (a text field's
        // text, a live terminal), which the model's hash doesn't cover: a cached tree would keep
        // the first ones it drew, so a composer showed one character and a terminal never moved.
        // It misses the cache every time; the caller's memo decides how often that is.
        let version = if SLOTS.with(|cell| cell.borrow().is_empty()) {
            hash
        } else {
            let fresh = SLOT_RENDERS.with(|n| {
                n.set(n.get().wrapping_add(1));
                n.get()
            });
            let mut hasher = std::hash::DefaultHasher::new();
            (hash, fresh).hash(&mut hasher);
            hasher.finish()
        };
        let result = self.script.render_fn_with::<A::Window>(name, version, p.dark, &f, args);
        if let Some(why) = unreadable.into_inner() {
            let card = failure(name, &why, p);
            self.unreadable.borrow_mut()[index] = Some((hash, why));
            return card;
        }
        #[cfg(feature = "psycho-dev")]
        dev::note_reload_rendered(&self.script);
        match result {
            Ok(Some(el)) => el,
            // A view that returns nothing leaves a blank page, which says nothing. Say so.
            Ok(None) => failure(name, "it drew nothing", p),
            Err(err) => self.script.error_card::<A::Window>(&err, p.dark),
        }
    }

    /// Runs due script tasks and the actions they asked for. True when anything ran.
    pub fn poll(w: &mut A::Window, now: f64, tx: &mut Tx) -> bool {
        let ran = A::psycho(w).script.poll(now, tx);
        A::polled(w);
        let pending: Vec<A> = A::psycho(w).actions.borrow_mut().drain(..).collect();
        let acted = !pending.is_empty();
        for action in pending {
            action.apply(w, Some(tx));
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
    /// Renders with slots so far: each one's version, so none is answered from the cache.
    static SLOT_RENDERS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Runs `f` (a render) with `slots` available to the script's `slot` host node: elements that
/// need the window's state to build, such as a text field bound to a `TextEdit`, which a host
/// node can't reach (docs/RUNE-REQUESTS.md). A render with slots isn't cached (`render`).
pub fn with_slots<R>(slots: Vec<(String, El)>, f: impl FnOnce() -> R) -> R {
    SLOTS.with(|cell| *cell.borrow_mut() = slots);
    let r = f();
    SLOTS.with(|cell| cell.borrow_mut().clear());
    r
}

#[cfg(test)]
mod tests;
