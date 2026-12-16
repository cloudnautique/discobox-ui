//! What a script can ask of the host: elements, colours, text styles and icons.

use super::super::icons;
use super::super::widgets::spinner;
use super::*;
use crate::app::State;
use crate::theme::{Palette, font};
pub use model::Action;
use rune::{Color, Icon, TextStyle, Tx};
use rune_psychoscript::{Data, HostNode, JsFn, LogLevel, ScriptOptions, Val};
use std::cell::RefCell;
use std::rc::Rc;

pub(super) fn options(
    actions: Rc<RefCell<Vec<Action>>>,
    views: Rc<RefCell<[Option<JsFn>; VIEWS.len()]>>,
) -> ScriptOptions {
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
            // state are the Rust control's (`@rune/ui` has the `radiogroup` role but no
            // `checked` prop yet). `onPick` receives `{ index }`.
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
                let bar = super::super::widgets::segmented_with(&name, &titles, selected, &p, |seg, i| {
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
                let mut el = super::super::widgets::switch(&name, args.flag("on"), enabled, &Palette::new(args.dark()))
                    .label(label);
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
                Ok(super::super::widgets::status_light(indicator, args.flag("animate"), &Palette::new(args.dark())))
            })
            .props(|name| matches!(name, "light" | "working" | "animate")),
        )
        .node(
            // Accessibility set on the one child: the `option` role, and `checked` and `expanded`,
            // which `@rune/ui` can't express yet (docs/RUNE-REQUESTS.md).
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
            // with `host` and `box` is a sidebar row's box menu (`actions::menu`, over the picks the
            // row is one of); `menu="lead"` is the same menu, for its own box, on a work inbox row,
            // which leaves the page as it is. `@rune/ui` has no `onSecondaryPress` yet, and popups
            // stay in Rust.
            HostNode::new("contextMenu", |args| {
                let child = args.children.pop().filter(|_| args.children.is_empty());
                let el = child.ok_or("contextMenu wraps exactly one child")?;
                match args.string("menu") {
                    Some("box") => {
                        let host = args.string("host").ok_or("a task menu needs host")?;
                        let id = args.string("box").ok_or("a task menu needs task")?;
                        let target = crate::app::BoxRef::new(host, id);
                        Ok(el.on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
                            s.context_click_box_row(target.clone());
                            let ids = super::super::actions::menu_targets(s, &target);
                            super::super::actions::menu(s, &target, ids, press, tx);
                        }))
                    }
                    // A lead's row on the Work page: selecting the box would leave the page.
                    Some("lead") => {
                        let host = args.string("host").ok_or("a lead menu needs host")?;
                        let id = args.string("box").ok_or("a lead menu needs task")?;
                        let target = crate::app::BoxRef::new(host, id);
                        Ok(el.on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
                            super::super::actions::menu(s, &target, vec![target.clone()], press, tx);
                        }))
                    }
                    // Settings ▸ Connections: a computer's menu, by id.
                    Some("connection") => {
                        let id = args.string("computer").ok_or("a connection menu needs computer")?.to_owned();
                        Ok(el.on_secondary_press(move |w: &mut crate::settings::Settings, press, tx: &mut Tx| {
                            w.selected = Some(id.clone());
                            super::super::settings::row_menu(w, &id, press, tx);
                        }))
                    }
                    // A port of the services rail.
                    Some("port") => {
                        let port = args.number("port").ok_or("a port menu needs port")? as u16;
                        let key = (port, args.flag("udp"));
                        Ok(el
                            .on_secondary_press(move |s: &mut State, press, tx: &mut Tx| rail::menu(s, key, press, tx)))
                    }
                    other => Err(format!("no menu {other:?}")),
                }
            })
            .props(|name| matches!(name, "menu" | "host" | "box" | "computer" | "port" | "udp")),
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
pub(super) fn color(p: &Palette, name: &str) -> Option<Color> {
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
pub(super) fn text_style(name: &str) -> Option<TextStyle> {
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
pub(super) fn icon(name: &str) -> Option<&'static Icon> {
    Some(match name {
        "x" => &icons::X,
        "copy" => &icons::COPY,
        "maximize" => &icons::MAXIMIZE,
        "minimize" => &icons::MINIMIZE,
        "refresh" => &icons::REFRESH,
        "monitor" => &icons::MONITOR,
        "network" => &icons::NETWORK,
        "globe" => &icons::GLOBE,
        "chevron-down" => &icons::CHEVRON_DOWN,
        "chevron-right" => &icons::CHEVRON_RIGHT,
        "alert" => &icons::ALERT,
        "terminal" => &icons::TERMINAL,
        "tag" => &icons::TAG,
        "filter" => &icons::FILTER,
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
        "sidebar" => &icons::SIDEBAR,
        "code" => &icons::line::CODE,
        // The Act 5 agent glyphs.
        "agent-claude" => &icons::agent::CLAUDE,
        "agent-codex" => &icons::agent::CODEX,
        "agent-opencode" => &icons::agent::OPENCODE,
        "agent-copilot" => &icons::agent::COPILOT,
        "agent-gemini" => &icons::agent::GEMINI,
        _ => return None,
    })
}
