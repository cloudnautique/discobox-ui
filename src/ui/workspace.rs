//! The right side: the selected box's header and actions, its panes, and the inspector.

use super::icons;
use super::widgets::{hairline_v, icon_button};
use crate::app::{Host, State};
use crate::model::Sandbox;
use crate::theme::{Palette, font};
use rune::{El, col, el, icon, row, text};

pub fn workspace(s: &State, width: f32, animate_lights: bool, p: &Palette) -> El {
    workspace_with(s, width, animate_lights, p, true)
}

/// The workspace without its header, for the new shell, whose scripted header replaces it.
pub fn body(s: &State, width: f32, animate_lights: bool, p: &Palette) -> El {
    workspace_with(s, width, animate_lights, p, false)
}

fn workspace_with(s: &State, width: f32, animate_lights: bool, p: &Palette, with_header: bool) -> El {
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
    let header = if !with_header {
        el()
    } else {
        rune::memo(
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
                    s.selected
                        .as_ref()
                        .is_some_and(|target| s.can_box_action(target, super::psycho::workspace::primary_action(b))),
                ),
                animate_lights,
                p.dark,
                // A hot-reloaded script shows without anything else changing.
                s.psycho.version(),
            ),
            || scripted_header(s, h, b, animate_lights, p),
        )
    };
    col()
        .key("workspace")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .fill(p.canvas)
        .child(header)
        .child(notice(s, p))
        .child(scripted_stopped_bar(s, h, b, animate_lights, p))
        .child(body)
}

/// The header, drawn by `psycho/workspace/header.tsx`.
fn scripted_header(s: &State, h: &Host, b: &Sandbox, animate_lights: bool, p: &Palette) -> El {
    s.psycho.render("workspaceHeader", &super::psycho::workspace::model(s, h, b, animate_lights), p)
}

/// `StoppedBoxBar` (§1.3), drawn by `psycho/workspace/header.tsx`: a box that isn't running
/// stays actionable even when filters hide its row.
fn scripted_stopped_bar(s: &State, h: &Host, b: &Sandbox, animate_lights: bool, p: &Palette) -> El {
    if b.has_running_runtime() {
        return el();
    }
    s.psycho.render("stoppedBar", &super::psycho::workspace::model(s, h, b, animate_lights), p)
}

/// The inspector, drawn by `psycho/inspector/view.tsx`.
fn inspector(s: &State, h: &Host, b: &Sandbox, p: &Palette) -> El {
    s.psycho.render("inspector", &super::psycho::inspector::model(s, h, b), p)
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
