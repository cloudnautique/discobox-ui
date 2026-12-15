//! The agent and companion shell panes, tab menus, and shell dialogs.

use super::icons;
use super::widgets::{button, confirmation, field, icon_button, sheet, spinner};
use crate::app::{Details, State};
use crate::features::shells::ShellDialog;
use crate::features::terminals::Slot;
use crate::model::{Exec, Sandbox, Screen};
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SplitAxis, SplitPane};

pub fn toolbar(s: &State, p: &Palette) -> El {
    if s.selection.selected().is_none() {
        return el();
    }
    let count = s
        .details
        .current()
        .filter(|d| Some(d.target()) == s.selection.selected())
        .map_or(0, |d| d.execs().iter().filter(|e| e.is_shell()).count());
    let title = if count == 0 { "New shell".into() } else { format!("Shells · {count}") };
    let enabled = count > 0 || s.can_new_shell();
    let mut control = button("toggle-shells", &title, false, p);
    if !enabled && s.selected_box().is_some_and(|(_, b)| !b.has_running_runtime()) {
        control = control.help("Start this box to open a new shell.");
    }
    control.disabled(!enabled).opacity(if enabled { 1.0 } else { 0.5 }).on_press(|s: &mut State| s.toggle_shells())
}

pub fn panes(s: &State, b: &Sandbox, p: &Palette) -> El {
    let details = s.details.current().filter(|d| Some(d.target()) == s.selection.selected());
    let agent = agent_pane(s, b, details, p);
    if s.agent_maximized() {
        return agent;
    }
    let Some(d) = details else { return agent };
    let Some(layout) = s.shell_layout() else { return agent };
    let Some(selected) = layout.selected() else { return agent };
    let Some(current) = d.execs().iter().find(|e| e.id == selected) else { return agent };
    let shells: Vec<_> = d.execs().iter().filter(|e| e.is_shell()).collect();
    let visible = layout.visible();
    let active = d.exec().as_deref();
    let prefix = format!("workspace.{}.{}", d.target().host, d.target().id);
    let mut tabs = row().h(28.0).gap(4.0).center_y();
    for shell in &shells {
        tabs = tabs.child(shell_tab(s, shell, visible.contains(&shell.id.as_str()), p));
    }
    let new_shell_hint = if b.has_running_runtime() { "New shell" } else { "Start this box to open a new shell." };
    let bar = row()
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(4.0)
        .center_y()
        .child(row().grow(1.0).min_w(0.0).scroll_x().child(tabs))
        .child(
            icon_button("new-shell", &icons::PLUS, new_shell_hint, p)
                .disabled(!s.can_new_shell())
                .on_press(|s: &mut State| s.new_shell(false)),
        )
        .child(
            icon_button("shell-split-menu", &icons::LAYERS, "Split or merge shells", p)
                .on_press(|s: &mut State, tx: &mut Tx| split_menu(s, tx)),
        )
        .child(
            icon_button("hide-shells", &icons::CHEVRON_RIGHT, "Hide shells", p)
                .on_press(|s: &mut State| s.hide_shells()),
        );
    let pane = |e: &Exec| {
        let id = e.id.clone();
        let preview = read_preview(d, e);
        let title = s.shell_title(e);
        col()
            .key(format!("shell-pane-{id}"))
            .w_full()
            .h_full()
            .min_h(0.0)
            .child(
                row()
                    .h(24.0)
                    .px(8.0)
                    .gap(4.0)
                    .center_y()
                    .on_press(move |s: &mut State| s.bring_pane_forward(&id))
                    .child(
                        text(title).font(font::CAPTION_SEMIBOLD).truncate().color(if active == Some(e.id.as_str()) {
                            p.accent
                        } else {
                            p.text_secondary
                        }),
                    )
                    .child(el().grow(1.0))
                    .child(read_caption(s, e, preview.0, p)),
            )
            .child(terminal(s, b, Some(d), Some(e), preview, p))
    };
    let body = if let [a, b] = visible.as_slice()
        && let (Some(first), Some(second)) = (shells.iter().find(|e| &e.id == a), shells.iter().find(|e| &e.id == b))
    {
        let (axis, part) = if layout.side_by_side() {
            (SplitAxis::Horizontal, "horizontal")
        } else {
            (SplitAxis::Vertical, "vertical")
        };
        split(
            s,
            format!("{prefix}.{part}"),
            axis,
            [if layout.side_by_side() { 360.0 } else { 180.0 }; 2],
            pane(first),
            pane(second),
            p,
        )
        .grow(1.0)
        .min_h(0.0)
    } else {
        pane(current).grow(1.0).min_h(0.0)
    };
    let companion = col().key("shell-companion").w_full().h_full().min_h(0.0).child(bar).child(body);
    split(
        s,
        prefix,
        SplitAxis::Horizontal,
        [360.0, if layout.side_by_side() && visible.len() == 2 { 720.0 } else { 360.0 }],
        agent,
        companion,
        p,
    )
    .grow(1.0)
    .min_w(0.0)
}

pub(super) fn split(
    s: &State,
    key: String,
    axis: SplitAxis,
    minimums: [f32; 2],
    first: El,
    second: El,
    p: &Palette,
) -> El {
    let reset = key.clone();
    let preferred = if key.ends_with(".horizontal") || key.ends_with(".vertical") { 0.5 } else { 0.55 };
    let fraction =
        s.prefs.pane_fractions.get(&key).copied().filter(|f| (0.05..=0.95).contains(f)).map_or(preferred, |f| f as f32);
    SplitPane::new(axis, fraction, first, second)
        .key(key.clone())
        .min_sizes(minimums[0], minimums[1])
        .divider_color(p.border)
        .active_color(p.accent)
        .tab_stop(true)
        .on_change(move |s: &mut State, ratio| s.set_pane_fraction(&key, ratio))
        .on_double_press(move |s: &mut State| s.set_pane_fraction(&reset, preferred))
        .build(&Kit::neutral(p.dark))
}

fn shell_tab(s: &State, e: &Exec, shown: bool, p: &Palette) -> El {
    let id = e.id.clone();
    let context_id = id.clone();
    let menu_id = id.clone();
    let close_id = id.clone();
    let title = s.shell_title(e);
    let key = format!("shell-tab-{id}");
    row()
        .h(26.0)
        .radius(5.0)
        .center_y()
        .fill(if shown { p.surface } else { rune::Color::TRANSPARENT })
        .border(if shown { 1.0 } else { 0.0 }, p.border)
        .on_secondary_press(move |s: &mut State, press, tx: &mut Tx| {
            let id = context_id.clone();
            tx.popup_menu(shell_menu(s, &id), press, move |s: &mut State, selected, _| {
                if let Some(action) = selected {
                    shell_menu_action(s, &id, action);
                }
            });
        })
        .child(
            row()
                .key(key)
                .h_full()
                .px(8.0)
                .center_y()
                .gap(5.0)
                .focusable(true)
                .role("tab")
                .checked(shown)
                .label(title.clone())
                .on_press(move |s: &mut State| s.bring_pane_forward(&id))
                .child(icon(&icons::TERMINAL, 12.0).color(p.text_secondary))
                .child(text(title).font(font::CALLOUT).color(p.text)),
        )
        .child(icon_button(&format!("shell-options-{menu_id}"), &icons::ELLIPSIS, "Shell tab actions", p).on_press(
            move |s: &mut State, tx: &mut Tx| {
                let id = menu_id.clone();
                tx.popup_menu(shell_menu(s, &id), format!("shell-options-{id}"), move |s: &mut State, selected, _| {
                    if let Some(action) = selected {
                        shell_menu_action(s, &id, action);
                    }
                });
            },
        ))
        .child(if shown && s.can_close_shell(&close_id) {
            icon_button(&format!("shell-close-{close_id}"), &icons::X, "Close", p)
                .on_press(move |s: &mut State| s.request_shell_close(&close_id))
        } else {
            el()
        })
}

fn shell_menu(s: &State, id: &str) -> PopupMenu {
    let mut menu =
        PopupMenu::new().item(PopupItem::new("select", "Select Tab")).item(PopupItem::new("rename", "Rename Tab…"));
    if s.shell_layout().is_some_and(|l| l.visible().len() > 1) {
        menu = menu.item(PopupItem::new("merge", "Merge into Tabs"));
    } else if let Some(d) = s.details.current() {
        for e in d.execs().iter().filter(|e| e.is_shell() && e.id != id) {
            menu = menu.item(PopupItem::new(format!("split:{}", e.id), format!("Split with {}", s.shell_title(e))));
        }
    }
    let close_title = s
        .details
        .current()
        .and_then(|d| d.execs().iter().find(|e| e.id == id))
        .map_or("Close".into(), |e| format!("Close {}", s.shell_title(e)));
    menu.item(PopupItem::new("close", close_title).enabled(s.can_close_shell(id)))
}

fn shell_menu_action(s: &mut State, id: &str, action: &str) {
    match action {
        "select" => s.open_shell_tab(id),
        "rename" => s.request_shell_rename(id),
        "close" => s.request_shell_close(id),
        "merge" => s.merge_shells(),
        _ => {
            if let Some(other) = action.strip_prefix("split:") {
                s.shell_split(id, other);
            }
        }
    }
}

fn split_menu(s: &State, tx: &mut Tx) {
    let Some(layout) = s.shell_layout() else { return };
    let Some(id) = layout.selected().map(str::to_owned) else { return };
    let mut menu = PopupMenu::new();
    if layout.visible().len() > 1 {
        menu = menu
            .item(PopupItem::new("merge", "Merge into Tabs"))
            .item(PopupItem::new("stack", "Stack Shells").checked(!layout.side_by_side()))
            .item(PopupItem::new("side", "Shells Side by Side").checked(layout.side_by_side()));
    } else {
        if let Some(d) = s.details.current() {
            for other in d.execs().iter().filter(|e| e.is_shell() && e.id != id) {
                menu = menu.item(PopupItem::new(
                    format!("split:{}", other.id),
                    format!("Split with {}", s.shell_title(other)),
                ));
            }
        }
        menu = menu.item(PopupItem::new("new", "New Shell and Split").enabled(s.can_new_shell()));
    }
    tx.popup_menu(menu, "shell-split-menu", move |s: &mut State, choice, _| match choice {
        Some("merge") => s.merge_shells(),
        Some("stack") => s.shell_orientation(false),
        Some("side") => s.shell_orientation(true),
        Some("new") => s.new_shell(true),
        Some(action) => shell_menu_action(s, &id, action),
        None => {}
    });
}

fn agent_pane(s: &State, b: &Sandbox, d: Option<&Details>, p: &Palette) -> El {
    let exec = d.and_then(|details| details.agent().or_else(|| details.shown()));
    let preview = d.zip(exec).map_or((None, None), |(d, e)| read_preview(d, e));
    let active = d.and_then(Details::shown).is_some_and(Exec::is_harness);
    let body = col()
        .key("pane-agent")
        .focusable(true)
        .role("region")
        .label("Agent terminal")
        .grow(1.0)
        .min_h(0.0)
        // The margin around the terminal belongs to the pane: a click there gives the terminal
        // the keyboard too, rather than parking it on this wrapper where typing goes nowhere.
        .on_drag(|s: &mut State, drag, tx| {
            if drag.phase == rune::Phase::Down && s.terminal().is_some() {
                tx.focus(super::terminal::FOCUS_KEY, false);
            }
        })
        .child(terminal(s, b, d, exec, preview, p));
    if s.managers_shell() {
        // Header B's Terminal tab is the agent's terminal: no row of its own above it.
        return col().key("agent-pane").grow(1.0).h_full().min_w(0.0).child(body);
    }
    let bar = row()
        .w_full()
        .px(12.0)
        .py(6.0)
        .gap(6.0)
        .center_y()
        .child(
            row()
                .key("focus-agent")
                .h(28.0)
                .px(8.0)
                .gap(6.0)
                .center_y()
                .radius(5.0)
                .fill(if active { p.surface } else { rune::Color::TRANSPARENT })
                .focusable(true)
                .role("button")
                .label("Agent")
                .on_press(|s: &mut State| s.focus_agent_pane())
                .child(icon(&icons::TERMINAL, 12.0).color(p.text_secondary))
                .child(text("Agent").font(font::CALLOUT_MEDIUM).color(p.text)),
        )
        .child(el().grow(1.0))
        .child(
            icon_button(
                "maximize-agent",
                if s.agent_maximized() { &icons::MINIMIZE } else { &icons::MAXIMIZE },
                if s.agent_maximized() { "Restore agent layout" } else { "Maximize agent" },
                p,
            )
            .on_press(|s: &mut State| s.toggle_agent_maximized()),
        )
        .child(exec.map_or_else(el, |e| read_caption(s, e, preview.0, p)))
        .child(if s.shell_busy() { spinner(14.0, p) } else { el() })
        .child(
            icon_button("reload-screen", &icons::REFRESH, "Reload terminals", p)
                .on_press(|s: &mut State| s.reload_screen()),
        );
    col().key("agent-pane").grow(1.0).h_full().min_w(0.0).child(bar).child(body)
}

type ReadPreview<'a> = (Option<&'a Screen>, Option<&'a str>);

fn read_preview<'a>(d: &'a Details, exec: &Exec) -> ReadPreview<'a> {
    if d.exec().as_deref() == Some(&exec.id) && (d.screen.is_some() || d.screen_error.is_some()) {
        return (d.screen.as_ref(), d.screen_error.as_deref());
    }
    d.previews().get(&exec.id).map_or((None, None), |p| (p.screen.as_ref(), p.error.as_deref()))
}

fn read_caption(s: &State, e: &Exec, screen: Option<&Screen>, p: &Palette) -> El {
    if s.terminal().is_some() && s.details.current().and_then(Details::shown).is_some_and(|shown| shown.id == e.id) {
        return el();
    }
    let Some(screen) = screen else { return el() };
    if s.selected_box().is_some_and(|(_, b)| !b.has_running_runtime()) || Details::is_saved_screen(screen, Some(e)) {
        return el();
    }
    let label = if s.details_interval(true).is_none() {
        "Preview · read-only (refresh paused)"
    } else {
        "Live preview · read-only"
    };
    text(label).font(font::CAPTION).color(p.text_tertiary).truncate()
}

pub fn terminal(
    s: &State,
    b: &Sandbox,
    d: Option<&Details>,
    e: Option<&Exec>,
    (screen, error): ReadPreview<'_>,
    p: &Palette,
) -> El {
    let fg = p.terminal_fg;
    let message = |m: &str| text(m.to_string()).font(font::MONO).color(fg.alpha(0.7)).max_lines(6);
    let mut show_saved_strip = false;
    let body = if let Some(terminal) = s
        .terminal()
        .filter(|_| d.and_then(Details::shown).zip(e).is_some_and(|(shown, current)| shown.id == current.id))
    {
        col()
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .child(super::terminal::view(terminal, Slot::Workspace, p))
            .child(super::terminal_status::strip(s, Slot::Workspace, p))
    } else if let Some(screen) = screen {
        show_saved_strip = !b.has_running_runtime() || Details::is_saved_screen(screen, e);
        let mut lines: Vec<_> = screen.scrollback.iter().chain(&screen.lines).map(String::as_str).collect();
        while lines.last().is_some_and(|line| line.trim().is_empty()) {
            lines.pop();
        }
        let id = e.map(|e| e.id.clone());
        col()
            .w_full()
            .min_h(0.0)
            .grow(1.0)
            // A snapshot of a pane that is not live: a click makes it the live one.
            .on_press(move |s: &mut State| {
                if let Some(id) = &id {
                    s.bring_pane_forward(id);
                }
            })
            .scroll(ScrollSpec::stick_bottom())
            .scroll_xy()
            .child(super::workspace::terminal_text(lines.join("\n"), p))
    } else if b.is_archived() {
        message("This box is archived. Restore it to work in it again.")
    } else if !b.has_running_runtime() {
        message("This box is stopped. Start this box to open its terminal.")
    } else if e.is_some_and(|e| e.is_shell() && !e.is_running()) {
        col()
            .gap(8.0)
            .child(message("Shell ended"))
            .child(message("This shell is no longer running. Close its tab or use + to open a new shell."))
    } else if let Some(d) = d.filter(|d| d.error_refused && d.error().is_some()) {
        refused_terminal(s, d, p)
    } else if let Some(error) = error.or_else(|| d.and_then(|d| d.error().as_deref())) {
        col().gap(8.0).child(message(error)).children(d.map(|_| {
            button("terminal-retry", "Retry", false, p)
                .key("terminal-retry")
                .on_press(|s: &mut State| s.retry_details())
        }))
    } else if e.is_none() && d.is_some_and(|d| d.loaded()) {
        message("This box has no agent terminal yet.")
    } else {
        crate::diag::log_changed(
            "terminal.loading",
            "attach",
            format!(
                "showing 'Loading the terminal': pane={} details={} loaded={} error={:?} shown={:?} exec={:?} screen={}",
                s.terminal().is_some(),
                d.is_some(),
                d.is_some_and(|d| d.loaded()),
                d.and_then(|d| d.error().clone()),
                d.and_then(Details::shown).map(|x| x.id.clone()),
                e.map(|x| x.id.clone()),
                screen.is_some()
            ),
        );
        message("Loading the terminal…")
    };
    col()
        .px(8.0)
        .pb(8.0)
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .gap(6.0)
        .children(show_saved_strip.then(|| super::terminal::saved_strip(p)))
        .child(
            col()
                .radius(7.0)
                .grow(1.0)
                .w_full()
                .min_h(0.0)
                .fill(p.terminal_bg)
                .border(1.0, p.border)
                .padding(14.0)
                .child(body),
        )
}

/// What the Terminal tab says when the server won't let this sign-in open the box: a sentence, and
/// what to do about it, not a blank terminal with a line of text in it.
fn refused_terminal(s: &State, d: &Details, p: &Palette) -> El {
    let own = s.own_box.as_deref() == Some(d.target().id.as_str());
    let next = if own {
        "Open this box from Discobox on your own computer instead."
    } else {
        "To work in it from here, have this sign-in adopt it: run discobox adopt <box> from a box that should lead it, then approve the request in the inbox."
    };
    col()
        .key("terminal-refused")
        .gap(6.0)
        .child(text("Can\u{2019}t open this terminal").font(font::CALLOUT_MEDIUM).color(p.terminal_fg))
        .child(text(d.error().clone().unwrap_or_default()).font(font::MONO).color(p.terminal_fg.alpha(0.8)).wrap())
        .child(text(next).font(font::MONO).color(p.terminal_fg.alpha(0.6)).wrap())
}

pub fn dialog(dialog: &ShellDialog, p: &Palette) -> El {
    let cancel = button("shell-dialog-cancel", "Cancel", false, p).on_press(|s: &mut State| s.shells.close_dialog());
    let (title, body, key, action, submit): (_, _, _, _, fn(&mut State)) = match dialog {
        ShellDialog::Rename { name, .. } => (
            "Rename shell tab".into(),
            col()
                .gap(8.0)
                .child(
                    field("shell-rename-field", name, "Tab name", false, p)
                        .color(p.text)
                        .autofocus()
                        .on_edit(|s: &mut State| {
                            let Some(ShellDialog::Rename { name, .. }) = s.shells.dialog_mut() else { unreachable!() };
                            name
                        })
                        .on_submit(|s: &mut State, _| s.confirm_shell_rename()),
                )
                .child(
                    text("This label is remembered while this box is open in the app.")
                        .font(font::CAPTION)
                        .color(p.text_secondary)
                        .wrap(),
                ),
            "confirm-shell-rename",
            "Save",
            State::confirm_shell_rename,
        ),
        ShellDialog::Close { title, forget, .. } => (
            format!("Close {title}?"),
            col()
                .gap(12.0)
                .child(
                    text("This ends the terminal’s running process. Other terminals and the box stay running.")
                        .font(font::CALLOUT)
                        .color(p.text_secondary)
                        .wrap(),
                )
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .key("forget-shell-confirm")
                        .label("Don’t ask again when closing shells")
                        .role("checkbox")
                        .checked(*forget)
                        .focusable(true)
                        .on_press(|s: &mut State| {
                            if let Some(ShellDialog::Close { forget, .. }) = s.shells.dialog_mut() {
                                *forget = !*forget;
                            }
                        })
                        .child(el().size(16.0, 16.0).radius(4.0).center().border(1.0, p.border).child(if *forget {
                            icon(&icons::CHECK, 12.0).color(p.accent)
                        } else {
                            el()
                        }))
                        .child(text("Don’t ask again when closing shells").font(font::CALLOUT).color(p.text)),
                )
                .child(
                    text("Turn confirmation back on in Settings → Appearance → Terminals.")
                        .font(font::CAPTION)
                        .color(p.text_secondary)
                        .wrap(),
                ),
            "confirm-shell-close",
            "Close Terminal",
            State::confirm_shell_close,
        ),
    };
    let mut primary = button(key, action, true, p).default_button().on_press(submit);
    if matches!(dialog, ShellDialog::Close { .. }) {
        primary = primary.fill(p.danger).hover_fill(p.danger.alpha(0.85));
    }
    let footer = row().w_full().center_y().gap(10.0).child(cancel).child(el().grow(1.0)).child(primary);
    sheet("shell-dialog", 420.0, confirmation(&title, &icons::TERMINAL, None, body, footer, p), p, |s: &mut State| {
        s.shells.close_dialog()
    })
}
