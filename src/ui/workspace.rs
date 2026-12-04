//! The right side: the selected box's header and actions, its panes, and the inspector.

use super::icons;
use super::widgets::{button, chip, hairline_v, icon_button, spinner, status_light};
use crate::app::{BoxRef, Host, State, actions::Action};
use crate::model::{Lifecycle, Sandbox};
use crate::theme::{Palette, font};
use rune::{El, col, el, icon, row, text};

pub fn workspace(s: &State, width: f32, animate_lights: bool, p: &Palette) -> El {
    let Some((h, b)) = s.selected_box() else {
        return col().key("workspace").grow(1.0).h_full().min_w(0.0).fill(p.canvas).child(notice(s, p)).child(
            col()
                .grow(1.0)
                .center()
                .gap(8.0)
                .child(icon(&icons::LAYERS, 28.0).color(p.text_tertiary))
                .child(
                    text(if s.loaded() { "Select a box" } else { "Connecting to Discobox…" })
                        .font(font::TITLE2)
                        .color(p.text_secondary),
                )
                .child(
                    text("Boxes on your computers appear in the sidebar.").font(font::CALLOUT).color(p.text_tertiary),
                ),
        );
    };
    let panes = if s.files.visible {
        super::files::pane(s, p)
    } else {
        super::task_rail::attach(s, super::shells::panes(s, b, p), width, animate_lights, p)
    };
    let revision = s.inventory_view_revision();
    let desktop_opening = s.desktops.is_opening();
    let inspector = if s.in_focus_mode() || s.agent_maximized() {
        el()
    } else {
        rune::memo(
            "workspace-inspector",
            (
                revision,
                &s.selected,
                s.services.revision,
                desktop_opening,
                s.prefs.inspector_open,
                &s.prefs.inspector_section,
                s.prefs.inspector_compact_rail,
                p.dark,
                // A hot-reloaded script shows without anything else changing.
                s.psycho.version(),
            ),
            || {
                if s.prefs.inspector_open {
                    row().h_full().child(hairline_v(p)).child(inspector(s, h, b, p))
                } else {
                    super::services::rail(s, h, b, p)
                }
            },
        )
    };
    let body = row().grow(1.0).min_h(0.0).w_full().child(super::audit_tools::companion(s, panes, p)).child(inspector);
    let header = rune::memo(
        "workspace-header",
        (
            revision,
            &s.selected,
            &s.pending_actions,
            s.files.visible,
            desktop_opening,
            s.editor.revision,
            &s.prefs.last_box_editor,
            (
                s.can_open_editor(),
                s.selected.as_ref().is_some_and(|target| s.can_box_action(target, primary_action(b))),
            ),
            animate_lights,
            p.dark,
        ),
        || header(s, h, b, animate_lights, p),
    );
    col()
        .key("workspace")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .fill(p.canvas)
        .child(header)
        .child(notice(s, p))
        .child(stopped_bar(s, h, b, p))
        .child(body)
}

/// The inspector, drawn by `psycho/inspector/view.tsx`. In parity tests the Rust view it
/// replaced draws instead, to compare the two pixel for pixel.
fn inspector(s: &State, h: &Host, b: &Sandbox, p: &Palette) -> El {
    #[cfg(test)]
    if super::parity::rust_oracle() {
        return super::services::inspector(s, h, b, box_facts(b, p), p);
    }
    s.psycho.render("inspector", &super::psycho::inspector::model(s, h, b), p)
}

fn primary_action(b: &Sandbox) -> Action {
    if b.is_archived() {
        Action::Restore
    } else if b.has_running_runtime() {
        Action::Stop
    } else {
        Action::Start
    }
}

fn header(s: &State, h: &Host, b: &Sandbox, animate_lights: bool, p: &Palette) -> El {
    let indicator = s.box_indicator(h, b);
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
                .child(status_light(indicator, animate_lights, p))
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
    let primary = primary_action(b);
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
            button("workspace-files", if s.files.visible { "Terminal" } else { "Files" }, false, p)
                .on_press(State::toggle_files),
        )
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
    if b.has_running_runtime() {
        return el();
    }
    let target = BoxRef::new(&h.id, &b.id);
    let starting = life == Lifecycle::Starting || s.pending_actions.iter().any(|(t, a)| *t == target && a == "start");
    let title = if starting {
        "Starting box…".to_string()
    } else if matches!(life, Lifecycle::Stopped | Lifecycle::Running) {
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
        .child(text(message.clone()).font(font::CALLOUT).color(color).grow(1.0).truncate().help(message.clone()))
        .child(icon_button("notice-dismiss", &icons::X, "Dismiss", p).on_press(|s: &mut State| s.notice = None))
}

/// The Box section's label and value pairs, in order.
pub(crate) fn box_fact_list(b: &Sandbox) -> Vec<(&'static str, String)> {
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
    facts
}

/// The Rust Box section, kept as the parity oracle for `psycho/inspector` (`ui::parity`).
#[cfg(test)]
pub(super) fn box_facts(b: &Sandbox, p: &Palette) -> El {
    let mut list = col().gap(10.0);
    for (label, value) in box_fact_list(b) {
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

pub(super) fn terminal_text(content: String, p: &Palette) -> El {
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
