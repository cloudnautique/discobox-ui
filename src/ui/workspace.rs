//! The right side: the selected box's header and actions, its panes, and the inspector.

use super::icons;
use super::widgets::{button, chip, hairline_v, icon_button, status_light};
use crate::app::{BoxRef, Host, State};
use crate::model::{Indicator, Lifecycle, Sandbox};
use crate::theme::{Palette, font};
use rune::{El, ScrollSpec, col, el, icon, row, text};

pub fn workspace(s: &State, p: &Palette) -> El {
    let Some((h, b)) = s.selected_box() else {
        return col().key("workspace").grow(1.0).h_full().min_w(0.0).center().fill(p.canvas).gap(8.0)
            .child(icon(&icons::LAYERS, 28.0).color(p.text_tertiary))
            .child(text(if s.loaded() { "Select a box" } else { "Connecting to Discobox…" }).font(font::TITLE2).color(p.text_secondary))
            .child(text("Boxes on your computers appear in the sidebar.").font(font::CALLOUT).color(p.text_tertiary));
    };
    let body = row().grow(1.0).min_h(0.0).w_full()
        .child(panes(s, b, p))
        .child(if s.prefs.inspector_open { row().h_full().child(hairline_v(p)).child(inspector(b, p)) } else { el() });
    col().key("workspace").grow(1.0).h_full().min_w(0.0).fill(p.canvas)
        .child(header(s, h, b, p))
        .child(notice(s, p))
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
    let title = col().grow(1.0).min_w(0.0).gap(3.0)
        .child(row().gap(4.0).center_y()
            .child(status_light(indicator, p))
            .child(text(b.title().to_string()).font(font::TITLE2).color(p.text).truncate()))
        .child(row().gap(8.0).center_y().pl(22.0)
            .child(text(b.lifecycle().title()).font(font::CALLOUT).color(p.text_secondary))
            .child(chips));
    let pending = s.is_pending(&target);
    let id = target.clone();
    let primary = match b.lifecycle() {
        Lifecycle::Archived => button("restore", "Restore", true, p).on_press(move |s: &mut State| s.box_action(&id, "unarchive", None)),
        Lifecycle::Running => button("stop", "Stop", false, p).on_press(move |s: &mut State| s.box_action(&id, "stop", None)),
        _ => button("start", "Start", true, p).on_press(move |s: &mut State| s.box_action(&id, "start", None)),
    };
    let more_id = target.clone();
    row().key("workspace-header")
        .w_full()
        .px(16.0)
        .py(10.0)
        .gap(10.0)
        .center_y()
        .fill(p.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(title)
        .child(primary.opacity(if pending { 0.5 } else { 1.0 }))
        .child(icon_button("box-more", &icons::ELLIPSIS, "Box actions", p)
            .on_press_tx(move |s: &mut State, tx| super::sidebar::box_menu(s, &more_id, "box-more", tx)))
}

fn notice(s: &State, p: &Palette) -> El {
    let Some((message, error)) = &s.notice else { return el() };
    let color = if *error { p.danger } else { p.text_secondary };
    row().key("notice").w_full().px(16.0).py(6.0).gap(8.0).center_y()
        .fill(if *error { p.danger.alpha(0.08) } else { p.surface })
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(icon(if *error { &icons::ALERT } else { &icons::CHECK }, 12.0).color(color))
        .child(text(message.clone()).font(font::CALLOUT).color(color).grow(1.0).truncate())
        .child(icon_button("notice-dismiss", &icons::X, "Dismiss", p).on_press(|s: &mut State| s.notice = None))
}

/// The box's panes. Terminals arrive in the terminal slice; until then each pane says what it
/// will hold and, for a stopped box, that its last screen stays readable.
fn panes(s: &State, b: &Sandbox, p: &Palette) -> El {
    let message = match b.lifecycle() {
        Lifecycle::Running => "The agent’s terminal opens here.",
        Lifecycle::Archived => "This box is archived. Restore it to work in it again.",
        Lifecycle::Failed => b.runtime.error_message.as_deref().unwrap_or("This box needs attention."),
        _ => "Start this box to open its terminal.",
    };
    let tab = row().key("tab-agent").h(28.0).px(12.0).gap(6.0).center_y()
        .radius(6.0).fill(p.surface).border(1.0, p.border)
        .child(icon(&icons::TERMINAL, 12.0).color(p.text_secondary))
        .child(text("Agent").font(font::CALLOUT_MEDIUM).color(p.text));
    let tabs = row().key("tabs").w_full().px(12.0).py(6.0).gap(6.0).center_y().child(tab);
    let term = col().key("pane-agent").grow(1.0).min_h(0.0).w_full().radius(8.0).fill(p.terminal_bg).padding(14.0).gap(6.0)
        .child(text(format!("{} — {}", b.config.name.as_deref().unwrap_or("box"), b.id)).font(font::MONO_CAPTION).color(p.terminal_fg.alpha(0.55)))
        .child(text(message.to_string()).font(font::MONO).color(p.terminal_fg));
    let _ = s;
    col().key("panes").grow(1.0).h_full().min_w(0.0)
        .child(tabs)
        .child(col().grow(1.0).min_h(0.0).px(12.0).pb(12.0).child(term))
}

fn inspector(b: &Sandbox, p: &Palette) -> El {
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
    if let Some(harness) = &b.config.harness_config_id {
        facts.push(("Harness", harness.clone()));
    }
    if let Some(parent) = &b.parent_sandbox_id {
        facts.push(("Parent", parent.clone()));
    }
    let mut list = col().gap(10.0);
    for (label, value) in facts {
        list = list.child(col().gap(2.0)
            .child(text(label).font(font::CAPTION).color(p.text_tertiary))
            .child(text(value).font(font::CALLOUT).color(p.text).max_lines(2)));
    }
    let mut body = col().key("inspector-body").w_full().padding(14.0).gap(14.0)
        .child(text("Details").font(font::HEADLINE).color(p.text));
    if let Some(d) = b.description() {
        body = body.child(text(d.to_string()).font(font::CALLOUT).color(p.text_secondary));
    }
    body = body.child(list);
    col().key("inspector").w(260.0).h_full().min_h(0.0).fill(p.surface)
        .child(body.scroll(ScrollSpec::default()).grow(1.0).min_h(0.0))
}
