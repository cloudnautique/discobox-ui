//! Discobox: the native client for Discobox boxes, on Rune.

// The port is being built toward parity with discobox-ui (docs/PARITY.md): wire models, routes
// and config readers land ahead of the screens that use them. Drop this once parity is reached.
#![allow(dead_code)]

mod activity;
mod api;
mod app;
mod app_icon;
mod client;
mod credentials;
mod cx;
mod data;
mod desktop;
mod diag;
mod editor;
mod event_inventory;
mod features;
mod harness_diff;
mod harness_management;
mod hosts;
mod input;
mod jobs;
mod keys;
mod ledger;
mod menus;
mod model;
mod net;
mod port_forward;
mod prefs;
mod read_counts;
mod resources;
#[cfg(test)]
mod scale_bench;
mod scenes;
mod settings;
mod settings_catalog;
#[cfg(test)]
mod source_scan;
mod startup;
mod terminal;
mod theme;
mod ui;

mod window_fit;
mod work;

use app::{Host, State};
use client::{Client, DemoClient, Request};
pub(crate) use input::*;
use keys::{AppAction, Command, LeaderOutcome};
pub(crate) use menus::app_menu;
use menus::menu_bar;
use prefs::Prefs;
use rune::{App, AppSpec, KeyEvent, MenuItem, PowerEvent, Tx, Waker};
use startup::*;
use std::sync::Arc;

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--desktop-window") {
        let title = args.next().unwrap_or_else(|| "Discobox".into());
        let port = match args.next().as_deref() {
            Some("demo") => None,
            Some(port) => match port.parse::<u16>() {
                Ok(port) if port != 0 => Some(port),
                _ => std::process::exit(2),
            },
            None => std::process::exit(2),
        };
        if let Err(error) = desktop::run(&title, port) {
            eprintln!("Couldn’t open Desktop: {error}");
            std::process::exit(1);
        }
        return;
    }
    // Launch is time zero for `--demo-boxes` measurements.
    client::timed::CallLog::global();
    init_logging();
    if std::env::args().any(|a| a == "--probe") {
        std::process::exit(probe());
    }
    rune::url_schemes(editor::SCHEMES);
    if !demo_requested() && flag("snap").is_none() && flag("scene").is_none() && !rune::single_instance(editor::APP_ID)
    {
        return;
    }
    let (sans, mono) = theme::families();
    let spec = AppSpec::<State> {
        min_size: Some((1000.0, 650.0)),
        families: (sans, mono),
        setup: Some(setup),
        poll: Some(poll),
        on_key: Some(on_key),
        scenes: scenes::main(),
        ..AppSpec::new("Discobox", (1320.0, 850.0), init, ui::view)
    };
    rune::text::add_font(theme::JETBRAINS_MONO);
    let mut app = menu_bar(
        App::new(spec)
            .app_id(editor::APP_ID)
            // Keep Linux trackpad scrolling 1:1, as before Rune added synthetic momentum.
            .trackpad_momentum(false)
            .on_open_url(|s, raw, _| s.receive_box_link(raw))
            .on_focus(on_focus)
            .on_visibility(on_visibility)
            .on_power(on_power)
            .on_close(flush_prefs_on_exit)
            .on_quit(flush_prefs_on_exit)
            .on_popup_menu(|s: &mut State, req, _| s.popup = Some(req)),
    );
    let main_handle = app.handle();
    editor::install(main_handle.clone());
    let mut window = rune::WindowSpec::new(
        "settings",
        AppSpec::<settings::Settings> {
            min_size: Some((560.0, 480.0)),
            families: (sans, mono),
            setup: Some(settings::setup),
            poll: Some(settings::poll),
            on_key: Some(settings::on_key),
            scenes: scenes::settings(),
            ..AppSpec::new("Settings", (640.0, 680.0), settings::init, ui::settings::view)
        },
    )
    .trackpad_momentum(false)
    .on_popup_menu(|w: &mut settings::Settings, req, _| w.popup = Some(req));
    window.options.visible = false;
    let (settings_handle, _) = app.window(window);
    settings::install(main_handle, settings_handle);
    let mut harness_window = rune::WindowSpec::new(
        "harness",
        AppSpec::<settings::Settings> {
            min_size: Some((560.0, 480.0)),
            families: (sans, mono),
            setup: Some(settings::setup),
            poll: Some(settings::poll),
            on_key: Some(settings::on_key),
            scenes: scenes::harness(),
            ..AppSpec::new(
                "Harness",
                (760.0, 700.0),
                || {
                    let mut w = settings::init();
                    w.is_harness_window = true;
                    w
                },
                ui::settings::harness::window,
            )
        },
    )
    .trackpad_momentum(false)
    .on_popup_menu(|w: &mut settings::Settings, req, _| w.popup = Some(req));
    harness_window.options.visible = false;
    let (harness_handle, _) = app.window(harness_window);
    settings::install_harness_window(harness_handle);
    if let Err(error) = app_icon::install() {
        eprintln!("Couldn’t set the Discobox icon: {error}");
    }
    app.run();
}
