//! Views. Each takes the state and the palette and returns elements; handlers change `State`.

pub mod actions;
mod approvals;
pub mod audit_tools;
pub mod bound;
mod chooser;
mod commands;
pub mod editor;
pub(crate) mod file_preview;
mod files;
pub mod icons;
mod inbox;
mod kit;
mod maintenance;
pub mod new_box;
#[cfg(test)]
pub(crate) mod parity;
mod pool_network;
mod proposal_sheet;
pub(crate) mod psycho;
mod services;
pub mod settings;
mod shell_sidebar;
mod shells;
pub mod sidebar;
mod task_rail;
pub(crate) mod terminal;
mod terminal_status;
mod usage;
mod widgets;
mod workspace;

use crate::app::{Connection, State};
use crate::theme::{Palette, font};
use rune::{Cx, El, col, el, icon, row, text};
use widgets::{button, hairline_v, icon_button};

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let p = Palette::new(s.prefs.app_appearance.is_dark(cx.system_dark()));
    let animate_lights = s.animates_lights(cx.is_reduced_motion());
    if s.snap_kit {
        return kit::view(&p, animate_lights);
    }
    let mut body = row().key("body").grow(1.0).min_h(0.0).w_full();
    let sidebar = s.prefs.sidebar_visible && !s.in_focus_mode();
    let window = cx.window_size().0;
    let sidebar_width =
        if s.managers_shell() { shell_sidebar::width(s.prefs.shell_sidebar_width, window) } else { s.sidebar.width() };
    let width = window - if sidebar { sidebar_width } else { 0.0 };
    if sidebar {
        body = if s.managers_shell() {
            body.child(shell_sidebar::sidebar(s, animate_lights, window, &p))
                .child(hairline_v(&p).child(shell_sidebar::handle(s, window)))
        } else {
            body.child(sidebar::sidebar(s, animate_lights, &p)).child(hairline_v(&p))
        };
    }
    // The new shell has one header row, header B, and no status bar: its toolbar's jobs moved
    // (the menu to the brand row, refresh and the sidebar to chords) and approvals are Needs you.
    let new_shell = s.managers_shell();
    let mut root = col().key("root").w_full().h_full().fill(p.canvas);
    root = if new_shell { root.child(titlebar_inset(&p)) } else { root.child(toolbar(s, &p)) };
    root = root.child(recovery_banners(s, &p)).child(body.child(workspace::workspace(s, width, animate_lights, &p)));
    if !new_shell || status_bar_has_news(s) {
        root = root.child(status_bar(s, &p));
    }
    if s.chooser.is_open() {
        root = root.child(chooser::chooser(s, animate_lights, &p));
    }
    if s.commands_open {
        root = root.child(commands::commands(s, &p));
    }
    if s.terminals.previous_open().is_some() {
        root = root.child(terminal_status::previous_output(s, &p));
    }
    if let Some(draft) = &s.new_box {
        root = root.child(new_box::view(s, draft, cx.window_size().1, &p));
    }
    if let Some(action) = s.action_sheet() {
        root = root.child(actions::view(s, action, &p));
    }
    if let Some(intent) = &s.editor.intent {
        root = root.child(editor::launch_dialog(intent, &p));
    }
    if s.editor.link_input.is_some() || s.editor.link_error.is_some() {
        root = root.child(editor::link_dialog(s, &p));
    }
    if let Some(tools) = &s.extras.tools {
        root = root.child(audit_tools::tools_sheet(s, tools, cx.window_size().1, &p));
    }
    if let Some(error) = s.services.workspace().link_missing() {
        let dismiss = |s: &mut State| s.dismiss_missing_link();
        root = root.child(widgets::sheet(
            "port-unavailable",
            440.0,
            widgets::confirmation(
                "This box port isn’t forwarded",
                &icons::ALERT,
                None,
                text(error).wrap_anywhere().font(font::CALLOUT).color(p.text),
                row().child(el().grow(1.0)).child(button("port-unavailable-ok", "OK", true, &p).on_press(dismiss)),
                &p,
            ),
            &p,
            dismiss,
        ));
    }
    if let Some(dialog) = s.shells.dialog() {
        root = root.child(shells::dialog(dialog, &p));
    }
    if s.onboarding.sheet() && s.managers_shell() {
        root = root.child(proposal_sheet::view(s, &p));
    }
    if s.approvals.open() {
        root = root.child(approvals::sheet(s, &p));
    }
    if let Some(preview) = &s.files.preview {
        root = root.child(file_preview::view(s, preview, cx.window_size(), &p));
    }
    if let Some(conflict) = &s.files.conflict() {
        root = root.child(files::conflict(conflict, &p));
    }
    if s.usage.show_details() {
        root = root.child(usage::details(s, &p));
    }
    if let Some(r) = &s.pool_resources {
        root = root.child(if r.network.is_some() {
            pool_network::view(s, &p)
        } else {
            pool_sheet(s, cx.window_size().1, &p)
        });
    }
    widgets::with_popup(root, &s.popup, p.dark, |s: &mut State| &mut s.popup)
}

/// The Pool resources sheet: Rust's modal sheet around `psycho/pool/sheet.tsx`.
fn pool_sheet(s: &State, window_height: f32, p: &Palette) -> El {
    let content = s.psycho.render("poolResources", &psycho::pool::model(s, window_height), p);
    widgets::sheet("pool-resources", 760.0, content, p, State::close_pool_resources)
}

/// "Computer › Box", or just the computer.
pub fn window_title(s: &State) -> String {
    let host = s.active_host().map(|h| h.name().to_owned()).unwrap_or_else(|| "Discobox".into());
    let host = if s.is_demo() { format!("{host} · Demo") } else { host };
    match s.selected_box() {
        Some((_, b)) => format!("{host} › {}", b.title()),
        None => host,
    }
}

/// The window's toolbar. On macOS it sits in the transparent titlebar beside the traffic lights.
fn toolbar(s: &State, p: &Palette) -> El {
    row()
        .key("toolbar")
        .w_full()
        .h(38.0)
        .pl(if cfg!(target_os = "macos") { 80.0 } else { 10.0 })
        .pr(10.0)
        .gap(4.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .window_drag()
        .child(if cfg!(target_os = "macos") {
            el()
        } else {
            icon_button("app-menu", &icons::MENU, "Menu", p)
                .on_press(|s: &mut State, tx: &mut rune::Tx| crate::app_menu(s, tx))
        })
        .child(
            icon_button("toggle-sidebar", &icons::SIDEBAR, "Toggle sidebar", p)
                .on_press(|s: &mut State| s.toggle_sidebar()),
        )
        .child(text(window_title(s)).font(font::HEADLINE).color(p.text).pl(6.0).truncate())
        .child(el().grow(1.0))
        .child(shells::toolbar(s, p))
        .child(icon_button("new-box", &icons::PLUS, "New box", p).on_press(new_box::open))
        .child(icon_button("refresh", &icons::REFRESH, "Refresh workspace", p).on_press(|s: &mut State| s.refresh()))
        .child(
            icon_button("toggle-inspector", &icons::INSPECTOR, "Toggle inspector", p)
                .on_press(|s: &mut State| s.toggle_inspector()),
        )
}

/// On macOS the transparent titlebar still holds the traffic lights, so the new shell keeps a
/// strip there that drags the window. Elsewhere the window manager draws the titlebar.
fn titlebar_inset(p: &Palette) -> El {
    if cfg!(target_os = "macos") {
        row().key("titlebar").w_full().h(28.0).fill(p.canvas).window_drag()
    } else {
        el().key("titlebar")
    }
}

/// The new shell's window has no status bar unless a chord is waiting for its second key. The
/// classic bar's approvals count and refresh-policy badge belong to the classic window: Needs you
/// and Settings say those in the new shell.
fn status_bar_has_news(s: &State) -> bool {
    s.leader.hint(&s.bindings).is_some()
}

/// One banner per computer in scope that is reconnecting or needs attention (§2.17).
fn recovery_banners(s: &State, p: &Palette) -> El {
    let troubled = s.troubled_hosts();
    if troubled.is_empty() {
        return el().key("recovery");
    }
    let mut out = col().key("recovery").w_full();
    for h in troubled {
        let needs_action = matches!(h.connection(), Connection::NeedsAction(_));
        let title = if needs_action {
            format!("Connection to {} needs attention", h.name())
        } else {
            format!("Reconnecting to {}", h.name())
        };
        let body = match h.retry_in(s.now) {
            Some(n) => format!(
                "Trying again in {n} second{}. Your last-known boxes stay visible.",
                if n == 1 { "" } else { "s" }
            ),
            None if needs_action && h.failure().is_some() => {
                "Settings › Diagnostics has these details to copy and send back.".to_owned()
            }
            None if needs_action => h.connection().error().unwrap_or_default().to_string(),
            None => "Trying again now. Your last-known boxes stay visible.".into(),
        };
        let tint = if needs_action { p.danger } else { p.warning };
        let (retry, disconnect) = (h.id().to_owned(), h.id().to_owned());
        let mut detail = col()
            .grow(1.0)
            .min_w(0.0)
            .gap(2.0)
            .child(text(title).font(font::CALLOUT_SEMIBOLD).color(p.text))
            .child(text(body).font(font::CAPTION).color(p.text_secondary).max_lines(3));
        // Which step failed, the route tried and the error: what to read, and to send back.
        if let Some(report) = h.diagnosis() {
            detail =
                detail.child(text(report).font(font::CAPTION).color(p.text_tertiary).max_lines(5).selectable(true));
        } else if !needs_action && let Some(e) = h.connection().error() {
            detail = detail.child(text(e.to_string()).font(font::CAPTION).color(p.text_tertiary).truncate());
        }
        out = out.child(
            row()
                .key(format!("recovery-{}", h.id()))
                .w_full()
                .px(14.0)
                .py(8.0)
                .gap(10.0)
                .center_y()
                .fill(tint.alpha(0.10))
                .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
                .child(icon(&icons::ALERT, 14.0).color(tint))
                .child(detail)
                .child(
                    button(&format!("retry-{}", h.id()), "Retry now", false, p)
                        .on_press(move |s: &mut State| s.retry(&retry)),
                )
                .child(
                    button(&format!("disconnect-{}", h.id()), "Disconnect", false, p)
                        .on_press(move |s: &mut State| s.disconnect(&disconnect)),
                ),
        );
    }
    out
}

/// The status bar (§1.2): the leader hint, the refresh override, the connection badge.
fn status_bar(s: &State, p: &Palette) -> El {
    let mut bar = row()
        .key("status-bar")
        .w_full()
        .h(30.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border);
    if let Some(hint) = s.leader.hint(&s.bindings) {
        bar = bar.child(text(hint).font(font::MONO_CAPTION).color(p.text_secondary));
    }
    bar = bar.child(el().grow(1.0));
    let approval_count = s.approvals.count();
    bar = bar.child(
        button("approval-inbox", &format!("Approvals ({approval_count})"), false, p).on_press(State::open_approvals),
    );
    let policy = s.prefs.discobox_refresh_policy;
    if !policy.is_normal() {
        let label = if policy.manual {
            "Manual refresh"
        } else if policy.pause_details {
            "Details paused"
        } else {
            "Usage paused"
        };
        bar = bar.child(
            row()
                .h(18.0)
                .px(7.0)
                .center_y()
                .radius(9.0)
                .fill(p.warning.alpha(0.15))
                .help("Settings › Diagnostics changes how often Discobox reads")
                .child(text(label).font(font::CAPTION).color(p.text)),
        );
    }
    if let Some(h) = s.active_host() {
        let badge = h.connection().badge(h.is_demo());
        bar = bar
            .child(
                row()
                    .gap(5.0)
                    .center_y()
                    .label(badge)
                    .child(el().size(7.0, 7.0).radius(3.5).fill(sidebar::connection_color(h.connection(), p)))
                    .child(text(badge).font(font::CAPTION).color(p.text_secondary)),
            )
            .child(text(h.name().to_owned()).font(font::CAPTION).color(p.text_tertiary));
        if !h.connection().is_connected() {
            let id = h.id().to_owned();
            bar =
                bar.child(icon_button("reconnect", &icons::REFRESH, "Reconnect", p).on_press(move |s: &mut State| {
                    if matches!(s.host(&id).map(|h| h.connection()), Some(Connection::Disconnected)) {
                        s.connect(&id);
                    } else {
                        s.retry(&id);
                    }
                }));
        }
    }
    bar
}
