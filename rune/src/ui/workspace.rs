//! The right side: the selected box's header and actions, its panes, and the inspector.

use super::icons;
use super::widgets::{button, chip, hairline_v, icon_button, spinner, status_light};
use crate::app::{BoxRef, Host, State, actions::Action};
use crate::model::{Indicator, Lifecycle, Sandbox};
use crate::theme::{Palette, font};
use rune::{El, ScrollSpec, col, el, icon, row, text};

pub fn workspace(s: &State, width: f32, p: &Palette) -> El {
    let Some((h, b)) = s.selected_box() else {
        return col()
            .key("workspace")
            .grow(1.0)
            .h_full()
            .min_w(0.0)
            .center()
            .fill(p.canvas)
            .gap(8.0)
            .child(icon(&icons::LAYERS, 28.0).color(p.text_tertiary))
            .child(
                text(if s.loaded() { "Select a box" } else { "Connecting to Discobox…" })
                    .font(font::TITLE2)
                    .color(p.text_secondary),
            )
            .child(text("Boxes on your computers appear in the sidebar.").font(font::CALLOUT).color(p.text_tertiary));
    };
    let body = row()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .child(super::audit_tools::companion(s, super::task_rail::attach(s, panes(s, b, p), width, p), p))
        .child(if s.in_focus_mode() || s.agent_maximized() {
            el()
        } else if s.prefs.inspector_open {
            row().h_full().child(hairline_v(p)).child(super::services::inspector(s, h, b, box_facts(b, p), p))
        } else {
            super::services::rail(s, h, b, p)
        });
    col()
        .key("workspace")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .fill(p.canvas)
        .child(header(s, h, b, p))
        .child(notice(s, p))
        .child(stopped_bar(s, h, b, p))
        .child(body)
}

fn header(s: &State, h: &Host, b: &Sandbox, p: &Palette) -> El {
    let indicator = Indicator::of(b, h.connection.is_connected() || h.loaded);
    let target = BoxRef::new(&h.id, &b.id);
    let mut chips = row().gap(6.0).center_y();
    if let Some(repo) = b.repository() {
        chips = chips.child(chip(&repo, p));
    }
    if let Some(branch) = b.branch() {
        chips = chips.child(chip(&branch, p));
    }
    let title = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(3.0)
        .child(
            row()
                .gap(4.0)
                .center_y()
                .child(status_light(indicator, p))
                .child(text(b.title().to_string()).font(font::TITLE2).color(p.text).truncate()),
        )
        .child(
            row()
                .gap(8.0)
                .center_y()
                .pl(22.0)
                .child(text(b.lifecycle().title()).font(font::CALLOUT).color(p.text_secondary))
                .child(chips),
        );
    let pending = s.is_pending(&target);
    let id = target.clone();
    let primary = match b.lifecycle() {
        Lifecycle::Archived => Action::Restore,
        Lifecycle::Running => Action::Stop,
        _ => Action::Start,
    };
    let available = s.can_box_action(&target, primary);
    let primary = if !primary.available(b) {
        el()
    } else {
        button(primary.id(), primary.title(), primary != Action::Stop, p).disabled(!available).on_press(
            move |s: &mut State| {
                if primary == Action::Start {
                    s.start_selected();
                } else {
                    s.open_box_action(primary, vec![id.clone()]);
                }
            },
        )
    };
    let more_id = target.clone();
    row()
        .key("workspace-header")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(10.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(title)
        .child(super::editor::picker(s, p))
        .child(super::audit_tools::menu(p))
        .child(
            button("open-desktop", if s.desktops.is_opening() { "Opening…" } else { "Desktop" }, false, p)
                .disabled(s.desktops.is_opening() || pending || !b.is_running() || !h.connection.is_connected())
                .help("Open this box’s desktop in its own window")
                .on_press(State::open_desktop),
        )
        .child(primary.opacity(if pending { 0.5 } else { 1.0 }))
        .child(
            icon_button("box-more", &icons::ELLIPSIS, "Box actions", p)
                .on_press_tx(move |s: &mut State, tx| super::sidebar::box_menu(s, &more_id, "box-more", tx)),
        )
}

/// `StoppedBoxBar` (§1.3): a box that isn't running stays actionable even when filters hide its row.
fn stopped_bar(s: &State, h: &Host, b: &Sandbox, p: &Palette) -> El {
    let life = b.lifecycle();
    if life == Lifecycle::Running {
        return el();
    }
    let target = BoxRef::new(&h.id, &b.id);
    let starting = life == Lifecycle::Starting || s.pending_actions.iter().any(|(t, a)| *t == target && a == "start");
    let title = if starting {
        "Starting box…".to_string()
    } else if life == Lifecycle::Stopped {
        "Box stopped".to_string()
    } else {
        format!("Box · {}", life.title())
    };
    let detail = if starting {
        b.preparation_status
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Waiting for Discobox to finish preparing this box.".to_string())
    } else if b.is_archived() {
        "Restore the box to continue working. Saved terminal output is read-only.".to_string()
    } else {
        "Saved terminal output is read-only. Start the box to continue working.".to_string()
    };
    let mut bar = row()
        .key("stopped-bar")
        .w_full()
        .px(16.0)
        .py(12.0)
        .gap(10.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(if starting { spinner(14.0, p) } else { icon(&icons::PAUSE_CIRCLE, 16.0).color(p.text_secondary) })
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(3.0)
                .child(text(title).font(font::CALLOUT_SEMIBOLD).color(p.text))
                .child(text(detail).font(font::CAPTION).color(p.text_secondary).wrap()),
        );
    let can_start = Action::Start.available(b);
    if can_start || starting {
        let enabled = !starting && s.can_box_action(&target, Action::Start);
        bar = bar.child(
            row()
                .key("start-selected")
                .h(24.0)
                .px(10.0)
                .gap(6.0)
                .center_y()
                .radius(6.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .hover_fill(p.hover)
                .cursor(rune::Cursor::Pointer)
                .focusable(true)
                .role("button")
                .label("Start Box")
                .disabled(!enabled)
                .opacity(if enabled { 1.0 } else { 0.5 })
                .on_press(move |s: &mut State| {
                    if enabled {
                        s.start_selected()
                    }
                })
                .child(icon(&icons::PLAY, 11.0).color(p.accent))
                .child(text("Start Box").font(font::CALLOUT_MEDIUM).color(p.text)),
        );
    }
    bar
}

fn notice(s: &State, p: &Palette) -> El {
    let Some((message, error)) = &s.notice else { return el() };
    let color = if *error { p.danger } else { p.text_secondary };
    row()
        .key("notice")
        .w_full()
        .px(16.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .fill(if *error { p.danger.alpha(0.08) } else { p.surface })
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(icon(if *error { &icons::ALERT } else { &icons::CHECK }, 12.0).color(color))
        .child(text(message.clone()).font(font::CALLOUT).color(color).grow(1.0).truncate())
        .child(icon_button("notice-dismiss", &icons::X, "Dismiss", p).on_press(|s: &mut State| s.notice = None))
}

/// The box's terminals: a tab per terminal (the agent, then shells) over the shown one's
/// screen. A running concrete TTY uses the live pane.
fn panes(s: &State, b: &Sandbox, p: &Palette) -> El {
    let mut tabs = row().key("tabs").w_full().px(12.0).py(6.0).gap(6.0).center_y();
    let details = s.details.as_ref().filter(|details| Some(&details.target) == s.selected.as_ref());
    if let Some(d) = details {
        for e in d.terminals().into_iter().filter(|e| !s.agent_maximized() || e.is_harness()) {
            let on = d.exec.as_deref() == Some(e.id.as_str());
            let id = e.id.clone();
            let glyph = &icons::TERMINAL;
            tabs = tabs.child(
                row()
                    .key(format!("tab-{}", e.id))
                    .h(28.0)
                    .px(12.0)
                    .gap(6.0)
                    .center_y()
                    .radius(6.0)
                    .fill(if on { p.surface } else { rune::Color::TRANSPARENT })
                    .border(if on { 1.0 } else { 0.0 }, p.border)
                    .hover_fill(if on { p.surface } else { p.hover })
                    .cursor(rune::Cursor::Pointer)
                    .role("tab")
                    .checked(on)
                    .label(e.title())
                    .on_press(move |s: &mut State| s.show_terminal(&id))
                    .child(icon(glyph, 12.0).color(if e.is_running() { p.text_secondary } else { p.text_tertiary }))
                    .child(text(e.title()).font(if on { font::CALLOUT_MEDIUM } else { font::CALLOUT }).color(if on {
                        p.text
                    } else {
                        p.text_secondary
                    })),
            );
        }
    }
    let caption = match details.filter(|details| details.screen.is_some()) {
        Some(details) if !details.screen_is_saved() && b.lifecycle() == Lifecycle::Running => {
            if s.details_interval(true).is_some() {
                "Live preview · read-only"
            } else {
                "Preview · read-only (refresh paused)"
            }
        }
        _ => "",
    };
    let maximize_title = if s.agent_maximized() { "Restore agent layout" } else { "Maximize agent" };
    tabs = tabs.child(el().grow(1.0)).child(
        icon_button(
            "maximize-agent",
            if s.agent_maximized() { &icons::MINIMIZE } else { &icons::MAXIMIZE },
            maximize_title,
            p,
        )
        .on_press(|s: &mut State| s.toggle_agent_maximized()),
    );
    if s.terminal().is_none() {
        tabs = tabs.child(text(caption).font(font::CAPTION).color(p.text_tertiary)).child(
            icon_button("reload-screen", &icons::REFRESH, "Reload this terminal", p)
                .on_press(|s: &mut State| s.reload_screen()),
        );
    }

    if s.can_open_terminal() {
        tabs = tabs.child(button("open-live-terminal", "Open Terminal", true, p).on_press_tx(|s: &mut State, tx| {
            if s.open_terminal() {
                tx.focus_when_shown(super::terminal::FOCUS_KEY, false);
            }
        }));
    }

    let fg = p.terminal_fg;
    let message = |m: String| {
        col().grow(1.0).min_h(0.0).w_full().child(text(m).font(font::MONO).color(fg.alpha(0.7)).max_lines(6))
    };
    let body = match details {
        _ if b.is_archived() => message("This box is archived. Restore it to work in it again.".into()),
        _ if s.terminal().is_some() => col()
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .child(super::terminal::view(s.terminal().unwrap(), p))
            .child(super::terminal_status::strip(s, p)),
        Some(d) if d.screen.is_some() => {
            let sc = d.screen.as_ref().unwrap();
            let mut lines: Vec<&str> = sc.scrollback.iter().map(String::as_str).collect();
            lines.extend(sc.lines.iter().map(String::as_str));
            while lines.last().is_some_and(|l| l.trim().is_empty()) {
                lines.pop();
            }
            col().grow(1.0).min_h(0.0).w_full().child(
                col()
                    .w_full()
                    .child(terminal_text(lines.join("\n"), p))
                    .scroll(ScrollSpec::stick_bottom())
                    .grow(1.0)
                    .min_h(0.0),
            )
        }
        Some(d) if d.screen_error.is_some() => message(d.screen_error.clone().unwrap()),
        Some(d) if d.error.is_some() => message(d.error.clone().unwrap()),
        Some(d) if d.loaded && d.terminals().is_empty() => message(match b.lifecycle() {
            Lifecycle::Running => "This box has no terminals yet.".into(),
            _ => "Start this box to open its terminal.".into(),
        }),
        _ => message("Loading the terminal…".into()),
    };
    let term = col()
        .key("pane-agent")
        .focusable(true)
        .role("region")
        .label("Agent terminal")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .radius(8.0)
        .fill(p.terminal_bg)
        .padding(14.0)
        .child(body);
    let show_saved_strip =
        s.terminal().is_none() && b.lifecycle() == Lifecycle::Running && details.is_some_and(|d| d.screen_is_saved());
    col().key("panes").grow(1.0).h_full().min_w(0.0).child(tabs).child(
        col()
            .grow(1.0)
            .min_h(0.0)
            .px(12.0)
            .pb(12.0)
            .gap(6.0)
            .children(show_saved_strip.then(|| super::terminal::saved_strip(p)))
            .child(term),
    )
}

fn box_facts(b: &Sandbox, p: &Palette) -> El {
    let mut facts: Vec<(&str, String)> = vec![("Box", b.id.clone()), ("Status", b.lifecycle().title().to_string())];
    if let Some(pool) = &b.pool_id {
        facts.push(("Pool", pool.clone()));
    }
    if let Some(platform) = &b.platform {
        facts.push(("Platform", platform.clone()));
    }
    if let Some(model) = &b.config.model {
        facts.push(("Model", model.clone()));
    }
    if let Some(harness) = b.harness_name().or_else(|| b.config.harness_config_id.clone()) {
        facts.push(("Harness", harness));
    }
    if let Some(parent) = &b.parent_sandbox_id {
        facts.push(("Parent", parent.clone()));
    }
    let mut list = col().gap(10.0);
    for (label, value) in facts {
        list = list.child(
            col()
                .gap(2.0)
                .child(text(label).font(font::CAPTION).color(p.text_tertiary))
                .child(text(value).font(font::CALLOUT).color(p.text).max_lines(2)),
        );
    }
    let mut body = col()
        .key("inspector-body")
        .w_full()
        .padding(14.0)
        .gap(14.0)
        .child(text("Details").font(font::HEADLINE).color(p.text));
    if let Some(d) = b.description() {
        body = body.child(text(d.to_string()).font(font::CALLOUT).color(p.text_secondary));
    }
    body.child(list)
}

fn terminal_text(content: String, p: &Palette) -> El {
    let mut links = Vec::new();
    let mut spans = Vec::new();
    for (range, url) in crate::services::terminal_links(&content) {
        spans.push(rune::Span::new(range.start, range.end).color(p.accent).underline(p.accent));
        links.push(rune::Link::new(range, url));
    }
    let mut el = rune::rich(content, spans)
        .font(font::MONO)
        .color(p.terminal_fg)
        .selectable(true)
        .link_menu(false)
        .on_link(State::open_terminal_url);
    for link in links {
        el = el.link(link);
    }
    el
}
