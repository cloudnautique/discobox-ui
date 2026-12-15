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

use super::icons;
use super::widgets::spinner;
use crate::app::State;
use crate::theme::{Palette, font};
use rune::{Color, El, Icon, TextStyle, Tx};
use rune_psychoscript::{Data, HostNode, JsFn, LogLevel, Script, ScriptOptions, Sources, Val};
use serde::Serialize;
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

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
        PsychoUi::start_as("ui")
    }

    /// The Settings window's own copy of the scripts, so its views run against `Settings`.
    pub fn start_settings() -> PsychoUi {
        PsychoUi::start_as("settings")
    }

    fn start_as(name: &str) -> PsychoUi {
        let actions: Rc<RefCell<Vec<Action>>> = Rc::default();
        let views: Rc<RefCell<[Option<JsFn>; VIEWS.len()]>> = Rc::default();
        let script = Script::with_options(name, sources(), options(actions.clone(), views.clone()));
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

/// Runs one action from a script against `State`.
pub fn apply(s: &mut State, action: Action, tx: Option<&mut Tx>) {
    match action {
        Action::SetSection { .. }
        | Action::CloseInspector {}
        | Action::RefreshServices {}
        | Action::ReconnectPorts {}
        | Action::OpenDesktop {}
        | Action::OpenPort { .. }
        | Action::PortMenu { .. }
        | Action::CopyAddress { .. } => inspector::apply(s, action, tx),
        Action::TaskServices { pane, action } => {
            if s.task_services_key().as_deref() == Some(pane.as_str()) {
                inspector::apply_services(s, s.task_service_slot(), *action, tx);
            }
        }
        Action::ToggleUsage {} | Action::UsageDetails {} => usage::apply(s, action),
        Action::SelectBox { .. }
        | Action::Boxes { action: BoxesAction::Confirm { .. } }
        | Action::ToggleGroup { .. }
        | Action::Boxes { action: BoxesAction::ToggleArchived {} }
        | Action::Boxes { action: BoxesAction::PickArchived { .. } }
        | Action::Boxes { action: BoxesAction::PickAllArchived {} }
        | Action::Boxes { action: BoxesAction::PurgePicked {} }
        | Action::SetFilter { .. }
        | Action::ClearFilters {} => boxes::apply(s, action, tx),
        Action::SetScope { .. } => connections::apply(s, action),
        Action::OpenLead { .. } | Action::ToggleInboxSection { .. } | Action::SetInboxFilter { .. } => {
            work::apply(s, action)
        }
        Action::OpenTask { .. } | Action::ToggleTaskServices {} | Action::OpenTaskLink { .. } => {
            tasks::apply(s, action, tx)
        }
        Action::Shell { action: ShellAction::WorkerTab { .. } } | Action::ShowEarlierSteps {} => {
            activity::apply(s, action)
        }
        Action::Shell { action: ShellAction::ManagerTab { .. } }
        | Action::ManagerReport { .. }
        | Action::ManagerReportInFiles {}
        | Action::OpenWorker { .. } => managers::apply(s, action),
        Action::Approvals { action } => s.act_approvals(action),
        Action::Shell { action: ShellAction::OpenPanel { .. } }
        | Action::Shell { action: ShellAction::TogglePanel {} }
        | Action::Shell { action: ShellAction::DockPanel { .. } } => panel::apply(s, action),
        Action::Shell { action: ShellAction::PanelBoxMenu {} } => {
            if let Some(tx) = tx {
                panel::box_menu(s, tx);
            }
        }
        Action::Boxes { action: BoxesAction::Start { .. } }
        | Action::ToggleFiles {}
        | Action::ToggleDetails {}
        | Action::OpenDesktopWindow {}
        | Action::OpenEditor { .. }
        | Action::EditorMenu {}
        | Action::ToolsMenu {}
        | Action::BoxMenu { .. } => workspace::apply(s, action, tx),
        // The Settings window's (`settings::apply`).
        Action::SetSettingsTab { .. }
        | Action::CatalogComputerMenu {}
        | Action::MakeDefaultHarness { .. }
        | Action::ManageHarness { .. }
        | Action::OpenCredential { .. }
        | Action::RefreshCatalog {}
        | Action::KindMenu {}
        | Action::ToggleEnrollment {}
        | Action::ToggleAdvanced {}
        | Action::SetDirectOnly { .. }
        | Action::ShowPeerId {}
        | Action::CopyPeerId {}
        | Action::CopyDiagnostics {}
        | Action::RevealDiagnosticsLog {}
        | Action::CopyEnrollment {}
        | Action::EditCredentialRoutes {}
        | Action::ToggleCredentialExpiry {}
        | Action::ToggleHarnessSection { .. }
        | Action::ToggleHarnessManagerDefault {}
        | Action::MakeHarnessDefault {}
        | Action::HarnessSourceMenu {}
        | Action::OpenHarnessSource {}
        | Action::ReviewHarness {}
        | Action::NewBoxForHarness {}
        | Action::ToggleHarnessReviewed {}
        | Action::SetTheme { .. }
        | Action::SetPref { .. }
        | Action::TestNotification {}
        | Action::RestoreNormalRefresh {}
        | Action::CompactRailMenu {}
        | Action::SaveKeybindings {}
        | Action::RestoreKeybindings {}
        | Action::LeaderMenu {}
        | Action::SelectConnection { .. }
        | Action::AddConnection {}
        | Action::EditConnection {}
        | Action::RemoveConnection {}
        | Action::ConnectComputer { .. }
        | Action::DisconnectComputer { .. }
        | Action::IdentityConnect { .. }
        | Action::IdentityOpenDevice {}
        | Action::IdentityApprove {}
        | Action::IdentityCancel {}
        | Action::IdentityAddToken {}
        | Action::IdentitySaveToken {}
        | Action::IdentityBreak {}
        | Action::IdentityAppStep {}
        | Action::IdentityAddApp {}
        | Action::IdentityCloseCard {}
        | Action::IdentityTogglePublic {}
        | Action::IdentityToggleAdmin {}
        | Action::IdentityContinueApp { .. }
        | Action::IdentityRemoveApp { .. }
        | Action::IdentitySetUpAgain { .. }
        | Action::IdentityCheckAgain { .. }
        | Action::IdentityConnectWith { .. }
        | Action::IdentityAppReset {}
        | Action::IdentityOpenSettings {}
        | Action::IdentityOpenInstall {}
        | Action::IdentityReconnect { .. }
        | Action::IdentityRemove { .. } => {}
        Action::Shell { action: ShellAction::Home {} }
        | Action::Shell { action: ShellAction::NewManager {} }
        | Action::Shell { action: ShellAction::Review { .. } }
        | Action::Shell { action: ShellAction::Menu {} }
        | Action::ToggleSidebar { .. }
        | Action::OpenPoolResources { .. }
        | Action::Shell { action: ShellAction::ComputerMenu {} }
        | Action::Shell { action: ShellAction::Setup { .. } } => shell::apply(s, action, tx),
        Action::HomeReview { .. } | Action::HomeRecognise { .. } => home::apply(s, action),
        Action::OnboardingCancel {} | Action::Onboarding { .. } | Action::Github { .. } => onboarding::apply(s, action),
        Action::Shell { action: ShellAction::HarnessesTab { .. } }
        | Action::HarnessMakeDefault { .. }
        | Action::Harness { .. }
        | Action::HarnessManage {}
        | Action::HarnessSettings { .. } => harnesses::apply(s, action),
        Action::RunCommand { .. } => commands::apply(s, action, tx),
        Action::ClosePool {}
        | Action::RefreshPool {}
        | Action::PoolMenu {}
        | Action::PoolSortMenu {}
        | Action::PoolNetwork {}
        | Action::TogglePoolBox { .. }
        | Action::ReviewPoolStop {}
        | Action::ReviewPoolClear {}
        | Action::CommitPool {} => pool::apply(s, action, tx),
        Action::CloseNewBox {}
        | Action::NewBoxMenu { .. }
        | Action::ToggleNewBoxSecrets {}
        | Action::AddNewBoxSecret {}
        | Action::RemoveNewBoxSecret { .. }
        | Action::ToggleNewBoxResources {}
        | Action::ManageNewBoxResources {} => new_box::apply(s, action, tx),
    }
}

/// The built-in copy of `psycho/`, starting from `init.tsx`.
pub(crate) fn embedded() -> Sources {
    EMBEDDED.iter().fold(Sources::new(), |all, (path, text)| all.with(path, *text)).entry("init.tsx")
}

fn sources() -> Sources {
    #[cfg(feature = "psycho-dev")]
    if let Some(dir) = dev::dir() {
        match Sources::from_dir(&dir) {
            Ok(sources) => return sources.entry("init.tsx"),
            Err(e) => eprintln!("psycho: can’t read {}: {e}; using the built-in scripts", dir.display()),
        }
    }
    embedded()
}

/// What a Discobox Dev build says when the scripts folder's `model.ts` (written by `cargo test`
/// from the Rust types) isn't the one built in: the scripts may use fields this build doesn't
/// send, or miss ones it does.
#[cfg(any(test, feature = "psycho-dev"))]
pub(crate) fn model_mismatch(built: &str, disk: Option<&str>) -> Option<String> {
    use sha2::{Digest, Sha256};
    let short = |text: &str| format!("{:x}", Sha256::digest(text))[..8].to_owned();
    match disk {
        Some(disk) if disk == built => None,
        Some(disk) => Some(format!(
            "This build doesn’t match your scripts: psycho/model.ts is {} in your folder and {} in the build. \
             Get the Discobox Dev build for your commit.",
            short(disk),
            short(built)
        )),
        None => Some("Your scripts folder has no model.ts, so this build can’t check that it matches.".into()),
    }
}

#[cfg(feature = "psycho-dev")]
mod dev {
    use std::cell::Cell;
    use std::path::PathBuf;

    /// `--psycho-dir`, then `DISCOBOX_PSYCHO_DIR`, then (debug builds) the source tree's `psycho/`.
    fn requested() -> Option<PathBuf> {
        crate::flag("psycho-dir")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("DISCOBOX_PSYCHO_DIR").map(PathBuf::from))
            .or_else(source_tree)
    }

    #[cfg(debug_assertions)]
    fn source_tree() -> Option<PathBuf> {
        Some(concat!(env!("CARGO_MANIFEST_DIR"), "/psycho").into())
    }

    #[cfg(not(debug_assertions))]
    fn source_tree() -> Option<PathBuf> {
        None
    }

    /// The scripts folder to load and watch, when it has an `init.tsx`.
    pub fn dir() -> Option<PathBuf> {
        requested().filter(|dir| dir.join("init.tsx").is_file())
    }

    thread_local! {
        static REPORTED: Cell<u64> = const { Cell::new(0) };
        static CHECKED: Cell<Option<u64>> = const { Cell::new(None) };
    }

    /// At start and after each reload: what to say about the scripts folder, if anything, and
    /// whether it is a problem.
    pub fn check(script: &rune_psychoscript::Script) -> Option<(String, bool)> {
        let reloads = script.metrics().reloads;
        if CHECKED.replace(Some(reloads)) == Some(reloads) {
            return None;
        }
        let Some(dir) = requested() else {
            return cfg!(feature = "dev-app").then(|| {
                let text = "Discobox Dev is running its built-in scripts. Start it with --psycho-dir path/to/psycho to edit them.";
                (text.to_owned(), false)
            });
        };
        if !dir.join("init.tsx").is_file() {
            return Some((format!("{} has no init.tsx, so the built-in scripts are running.", dir.display()), true));
        }
        let built = super::EMBEDDED.iter().find(|(path, _)| *path == "model.ts").map_or("", |(_, text)| text);
        let disk = std::fs::read_to_string(dir.join("model.ts")).ok();
        super::model_mismatch(built, disk.as_deref()).map(|text| (text, true))
    }

    /// Logs the first render after each hot reload, with its compile and swap times.
    pub fn note_reload_rendered(script: &rune_psychoscript::Script) {
        let m = script.metrics();
        if m.reloads > REPORTED.replace(m.reloads) {
            let r = m.last_reload.unwrap_or_default();
            eprintln!(
                "psycho: reloaded (compile {:.2} ms, swap {:.2} ms)",
                r.compile.as_secs_f64() * 1e3,
                r.swap.as_secs_f64() * 1e3
            );
        }
    }
}

fn options(actions: Rc<RefCell<Vec<Action>>>, views: Rc<RefCell<[Option<JsFn>; VIEWS.len()]>>) -> ScriptOptions {
    let themes = [Palette::new(false), Palette::new(true)];
    let queue = actions.clone();
    ScriptOptions::new()
        .palette(Rc::new(move |name, dark| color(&themes[usize::from(dark)], name)))
        .shadows(Rc::new(Palette::shadow))
        .node(
            HostNode::new("icon", |args| {
                let name = args.content().ok_or("icon needs an icon name")?;
                let glyph = icon(name).ok_or_else(|| format!("no icon {name:?}"))?;
                let size = args.number("size").unwrap_or(15.0) as f32;
                let tint = args.color("color").or_else(|| args.palette("text-secondary")).unwrap_or(Color::WHITE);
                Ok(rune::icon(glyph, size).color(tint))
            })
            .props(|name| matches!(name, "size" | "color")),
        )
        .node(
            HostNode::new("spinner", |args| {
                Ok(spinner(args.number("size").unwrap_or(14.0) as f32, &Palette::new(args.dark())))
            })
            .props(|name| name == "size"),
        )
        .node(
            // Text that may break inside a word, for addresses and error messages
            // (`El::wrap_anywhere`, which `@rune/ui` text has no prop for yet).
            HostNode::new("wrapAnywhere", |args| {
                let content = args.content().unwrap_or_default().to_owned();
                let style = args.string("font").map_or(Some(font::CALLOUT), text_style);
                let style = style.ok_or_else(|| format!("no font {:?}", args.string("font").unwrap_or_default()))?;
                let tint = args.color("color").or_else(|| args.palette("text")).unwrap_or(Color::WHITE);
                Ok(rune::text(content).wrap_anywhere().font(style).color(tint).selectable(args.flag("selectable")))
            })
            .props(|name| matches!(name, "font" | "color" | "selectable")),
        )
        .node(
            // One choice of a few: `widgets::segmented_with`, so the radio group and its `checked`
            // state are the Rust control's (`@rune/ui` has no `radiogroup` role or `checked`
            // prop yet). `onPick` receives `{ index }`.
            HostNode::new("segmented", |args| {
                let name = args.string("name").ok_or("segmented needs a name")?.to_owned();
                let titles: Vec<String> = match args.data("options") {
                    Some(Data::List(items)) => items
                        .into_iter()
                        .map(|item| match item {
                            Data::String(title) => Ok(title),
                            _ => Err("segmented options are strings".to_owned()),
                        })
                        .collect::<Result<_, _>>()?,
                    _ => return Err("segmented needs options".into()),
                };
                let titles: Vec<&str> = titles.iter().map(String::as_str).collect();
                let selected = args.number("selected").filter(|n| *n >= 0.0).map(|n| n as usize);
                let p = Palette::new(args.dark());
                let bar = super::widgets::segmented_with(&name, &titles, selected, &p, |seg, i| {
                    args.on_press_with(seg, "onPick", vec![("index", Data::Integer(i as i64))])
                });
                let bar = match args.number("grow") {
                    Some(grow) => bar.grow(grow as f32),
                    None => bar,
                };
                Ok(match args.number("w") {
                    Some(w) => bar.w(w as f32),
                    None => bar,
                })
            })
            .props(|name| matches!(name, "name" | "options" | "selected" | "grow" | "w" | "onPick")),
        )
        .node(
            // An on/off switch (`widgets::switch`), so its `switch` role and `checked` state are
            // the Rust control's. `onToggle` runs on a press while `enabled`. Without `onToggle`
            // it is only drawn, for a row that presses on its behalf (with `focusable={false}`).
            HostNode::new("switch", |args| {
                let name = args.string("name").ok_or("switch needs a name")?.to_owned();
                let label = args.string("label").ok_or("switch needs a label")?.to_owned();
                let enabled = args.get("enabled").is_none() || args.flag("enabled");
                let mut el =
                    super::widgets::switch(&name, args.flag("on"), enabled, &Palette::new(args.dark())).label(label);
                if args.get("focusable").is_some() {
                    el = el.focusable(args.flag("focusable"));
                }
                Ok(if args.get("onToggle").is_none() {
                    el
                } else if enabled {
                    args.on_press_with(el, "onToggle", Vec::new())
                } else {
                    el.disabled(true)
                })
            })
            .props(|name| matches!(name, "name" | "on" | "enabled" | "label" | "focusable" | "onToggle")),
        )
        .node(
            // An element Rust built for this render (`with_slots`), by `name`.
            HostNode::new("slot", |args| {
                let name = args.string("name").ok_or("slot needs a name")?;
                SLOTS.with(|cell| {
                    let mut slots = cell.borrow_mut();
                    let at = slots.iter().position(|(n, _)| n == name).ok_or_else(|| format!("no slot {name:?}"))?;
                    Ok(slots.swap_remove(at).1)
                })
            })
            .props(|name| name == "name"),
        )
        .node(
            // A box's status light (`widgets::status_light`): `light` is a `Light`, `working`
            // adds the spinning arc, which turns only while `animate` is set.
            HostNode::new("statusLight", |args| {
                use crate::model::{Indicator, IndicatorState};
                let state = match args.string("light").unwrap_or("off") {
                    "on" => IndicatorState::On,
                    "off" => IndicatorState::Off,
                    "attention" => IndicatorState::Attention,
                    "error" => IndicatorState::Error,
                    "unavailable" => IndicatorState::Unavailable,
                    other => return Err(format!("no light {other:?}")),
                };
                let indicator = Indicator { state, is_working: args.flag("working") };
                Ok(super::widgets::status_light(indicator, args.flag("animate"), &Palette::new(args.dark())))
            })
            .props(|name| matches!(name, "light" | "working" | "animate")),
        )
        .node(
            // Accessibility `@rune/ui` can't express yet, set on the one child: the `option`
            // role, `checked`, and `expanded` (docs/RUNE-REQUESTS.md).
            HostNode::new("semantics", |args| {
                let child = args.children.pop().filter(|_| args.children.is_empty());
                let mut el = child.ok_or("semantics wraps exactly one child")?;
                if let Some(role) = args.string("role") {
                    el = el.role(match role {
                        "option" => "option",
                        "treeitem" => "treeitem",
                        other => return Err(format!("semantics has no role {other:?}")),
                    });
                }
                if args.get("checked").is_some() {
                    el = el.checked(args.flag("checked"));
                }
                if args.get("expanded").is_some() {
                    el = el.expanded(args.flag("expanded"));
                }
                Ok(el)
            })
            .props(|name| matches!(name, "role" | "checked" | "expanded")),
        )
        .node(
            // A secondary press (right click) on the one child opens a Rust menu: `menu="box"`
            // with `host` and `box` is the box menu (`actions::menu`); `menu="lead"` is the same
            // menu on a work inbox row, which previews the box first. `@rune/ui` has no
            // `onSecondaryPress` yet, and popups stay in Rust.
            HostNode::new("contextMenu", |args| {
                let child = args.children.pop().filter(|_| args.children.is_empty());
                let el = child.ok_or("contextMenu wraps exactly one child")?;
                match args.string("menu") {
                    Some("box") => {
                        let host = args.string("host").ok_or("a box menu needs host")?;
                        let id = args.string("box").ok_or("a box menu needs box")?;
                        let target = crate::app::BoxRef::new(host, id);
                        Ok(el.on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
                            s.context_click_box_row(target.clone());
                            super::actions::menu(s, &target, press, tx);
                        }))
                    }
                    // A lead's row in the work inbox previews the box instead of selecting it.
                    Some("lead") => {
                        let host = args.string("host").ok_or("a lead menu needs host")?;
                        let id = args.string("box").ok_or("a lead menu needs box")?;
                        let target = crate::app::BoxRef::new(host, id);
                        Ok(el.on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
                            if s.selection.selected() != Some(&target) {
                                s.select_preview(target.clone());
                            }
                            super::actions::menu(s, &target, press, tx);
                        }))
                    }
                    // Settings ▸ Connections: a computer's menu, by id.
                    Some("connection") => {
                        let id = args.string("computer").ok_or("a connection menu needs computer")?.to_owned();
                        Ok(el.on_secondary_press(move |w: &mut crate::settings::Settings, press, tx: &mut Tx| {
                            w.selected = Some(id.clone());
                            super::settings::row_menu(w, &id, press, tx);
                        }))
                    }
                    other => Err(format!("no menu {other:?}")),
                }
            })
            .props(|name| matches!(name, "menu" | "host" | "box" | "computer")),
        )
        .node(
            // The usage shelf's resize handle: a drag, which stays in Rust.
            HostNode::new("usageResize", |args| Ok(super::usage::resize_handle(&Palette::new(args.dark()))))
                .props(|_| false),
        )
        .node(
            // The floating panel's grip: a drag, which stays in Rust.
            HostNode::new("panelGrip", |args| Ok(panel::grip(&Palette::new(args.dark())))).props(|_| false),
        )
        .setup(move |host| {
            let queue = queue.clone();
            let ctx = host.ctx();
            let dispatch = ctx.new_local_fn("dispatch", move |ctx, args| {
                let data = Data::from_val(ctx, args.get(0));
                match Action::decode(&data) {
                    Ok(action) => {
                        queue.borrow_mut().push(action);
                        Ok(Val::UNDEFINED)
                    }
                    Err(message) => Err(ctx.type_error(&message)),
                }
            });
            let app = ctx.new_object(1);
            ctx.obj_set_str(app, "dispatch", dispatch);
            host.register_module("@app", app);
            Ok(())
        })
        .start(move |ctx, exports, _vm| {
            let mut pinned = views.borrow_mut();
            for (slot, name) in pinned.iter_mut().zip(VIEWS) {
                *slot = ctx.obj_get_str(exports, name).and_then(|v| JsFn::pin(ctx, v));
            }
            Ok(())
        })
        .around(move |s, mut tx, run| {
            run(tx.as_deref_mut());
            let pending: Vec<Action> = actions.borrow_mut().drain(..).collect();
            if let Some(s) = s.downcast_mut::<State>() {
                for action in pending {
                    apply(s, action, tx.as_deref_mut());
                }
            } else if let Some(w) = s.downcast_mut::<crate::settings::Settings>() {
                for action in pending {
                    settings::apply(w, action, tx.as_deref_mut());
                }
            }
        })
        .on_log(|level, line| {
            if level != LogLevel::Info || cfg!(feature = "psycho-dev") {
                eprintln!("psycho {level:?}: {line}");
            }
        })
}

/// The palette roles scripts name, in kebab case (`rune.d.ts`, `Color`).
fn color(p: &Palette, name: &str) -> Option<Color> {
    Some(match name {
        "accent" => p.accent,
        "canvas" => p.canvas,
        "chrome" => p.chrome,
        "sidebar" => p.sidebar,
        "surface" => p.surface,
        "border" => p.border,
        "selection" => p.selection,
        "hover" => p.hover,
        "text" => p.text,
        "text-secondary" => p.text_secondary,
        "text-tertiary" => p.text_tertiary,
        "success" => p.success,
        "warning" => p.warning,
        "danger" => p.danger,
        "activity-attention" => p.activity_attention,
        "activity-failure" => p.activity_failure,
        "badge-solid" => p.badge_solid,
        "terminal-bg" => p.terminal_bg,
        "terminal-fg" => p.terminal_fg,
        // A prominent button's fill on hover, and its title.
        "accent-hover" => p.accent.alpha(0.88),
        "on-accent" => p.on_accent,
        _ => return None,
    })
}

/// The app's text styles by name (`theme::font`), for host nodes that take a `font` prop.
fn text_style(name: &str) -> Option<TextStyle> {
    Some(match name {
        "caption" => font::CAPTION,
        "callout" => font::CALLOUT,
        "callout-medium" => font::CALLOUT_MEDIUM,
        "body" => font::BODY,
        "headline" => font::HEADLINE,
        "mono-caption" => font::MONO_CAPTION,
        _ => return None,
    })
}

/// The icons scripts may name (`rune.d.ts`, `IconName`).
fn icon(name: &str) -> Option<&'static Icon> {
    Some(match name {
        "x" => &icons::X,
        "copy" => &icons::COPY,
        "refresh" => &icons::REFRESH,
        "monitor" => &icons::MONITOR,
        "network" => &icons::NETWORK,
        "globe" => &icons::GLOBE,
        "chevron-down" => &icons::CHEVRON_DOWN,
        "chevron-right" => &icons::CHEVRON_RIGHT,
        "alert" => &icons::ALERT,
        "terminal" => &icons::TERMINAL,
        "tag" => &icons::TAG,
        "circle" => &icons::CIRCLE,
        "folder" => &icons::FOLDER,
        "repair" => &icons::REPAIR,
        "repair-filled" => &icons::REPAIR_FILLED,
        "upgrade" => &icons::UPGRADE,
        "branch" => &icons::BRANCH,
        "ellipsis" => &icons::ELLIPSIS,
        "layers" => &icons::LAYERS,
        "pause-circle" => &icons::PAUSE_CIRCLE,
        "play" => &icons::PLAY,
        "plus" => &icons::PLUS,
        "palette" => &icons::PALETTE,
        "bell" => &icons::BELL,
        "activity" => &icons::ACTIVITY,
        "keyboard" => &icons::KEYBOARD,
        "key" => &icons::KEY,
        "check-circle" => &icons::CHECK_CIRCLE,
        "check" => &icons::CHECK,
        "package" => &icons::PACKAGE,
        // The Act 4 line set.
        "home" => &icons::line::HOME,
        "inbox" => &icons::line::INBOX,
        "sparkles" => &icons::line::SPARKLES,
        "gear" => &icons::line::GEAR,
        "search" => &icons::line::SEARCH,
        "file" => &icons::line::FILE,
        "services" => &icons::line::SERVICES,
        "issue" => &icons::line::ISSUE,
        "doc" => &icons::line::DOC,
        "clock" => &icons::line::CLOCK,
        "computer" => &icons::line::COMPUTER,
        "panel" => &icons::line::PANEL,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
