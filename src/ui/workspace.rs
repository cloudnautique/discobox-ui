//! The right side: the page the window shows (Home, a box's header over its terminal or files and the panel, Harnesses, onboarding, sign-in).

use super::icons;
use super::widgets::{hairline_v, icon_button};
use crate::app::State;
use crate::features::shell::PANEL_MARGIN;
use crate::model::Sandbox;
use crate::theme::{Palette, font};
use rune::{El, col, el, icon, row, text};

pub fn workspace(s: &State, width: f32, animate_lights: bool, p: &Palette) -> El {
    if let Some(tab) = super::psycho::harnesses::shown(s) {
        let model = super::psycho::harnesses::model(s, tab, animate_lights, width);
        return page(s, s.psycho.render("harnessesPage", &model, p), p);
    }
    if super::psycho::signin::shown(s) {
        let model = super::psycho::signin::model(s, animate_lights);
        let view = match s.selected_box() {
            Some((_, b)) if s.on_signin() => {
                let panes = super::audit_tools::companion(s, super::shells::panes(s, b, p), p);
                super::psycho::with_slots(vec![("signin-terminal".to_owned(), panes)], || {
                    s.psycho.render("signIn", &model, p)
                })
            }
            _ => super::psycho::with_slots(vec![("signin-terminal".to_owned(), el())], || {
                s.psycho.render("signIn", &model, p)
            }),
        };
        return page(s, view, p);
    }
    if let Some(step) = super::psycho::onboarding::shown(s) {
        let view = match step {
            crate::features::onboarding::Step::Harness => {
                s.psycho.render("onboardingHarness", &super::psycho::onboarding::harness_step(s, animate_lights), p)
            }
            crate::features::onboarding::Step::Agent => match super::psycho::onboarding::agent_box(s) {
                Some((h, b)) => {
                    let model = super::psycho::onboarding::agent_step(s, h, b, animate_lights);
                    let panes = super::audit_tools::companion(s, super::shells::panes(s, b, p), p);
                    let token =
                        super::widgets::field("onboarding-github-token", s.github.token(), "GitHub token", true, p)
                            .secure()
                            .on_edit(|s: &mut State| s.github.token_mut());
                    let slots =
                        vec![("onboarding-terminal".to_owned(), panes), ("onboarding-github-token".to_owned(), token)];
                    super::psycho::with_slots(slots, || s.psycho.render("onboardingAgent", &model, p))
                }
                // The box isn't there yet or any more: the next tick adopts it or goes back to step 1.
                // Meanwhile show step 1, never an error for a state that mends itself.
                None => {
                    s.psycho.render("onboardingHarness", &super::psycho::onboarding::harness_step(s, animate_lights), p)
                }
            },
        };
        return page(s, view, p);
    }
    if super::psycho::taskboard::shown(s) {
        return page(s, super::taskboard::page(s, animate_lights, p), p);
    }
    if super::psycho::asks_page::shown(s) {
        let mut slots = super::psycho::asks_page::reviewing(s).map(|r| super::review::slots(r, p)).unwrap_or_default();
        if s.github_setup.open().is_some() {
            slots.extend(super::review::setup_slots(s, p));
        }
        let model = super::psycho::asks_page::model(s);
        return page(s, super::psycho::with_slots(slots, || s.psycho.render("asksPage", &model, p)), p);
    }
    if super::psycho::work::shown(s) {
        return page(s, s.psycho.render("workInbox", &super::psycho::work::model(s, animate_lights), p), p);
    }
    let Some((h, b)) = s.selected_box() else {
        // No box open: Home (§5), whether it was chosen or is what is left.
        return page(s, s.psycho.render("home", &super::psycho::home::model(s, width, animate_lights), p), p);
    };
    let revision = s.inventory_view_revision();
    let manager_page = s.selected_manager().is_some() && s.manager_tab().is_page();
    let worker_page = s.worker_page();
    // The room a split has: the services rail's column is beside it.
    let services_rail = if s.services_rail_showing() { super::psycho::rail::WIDTH + 1.0 } else { 0.0 };
    let content = if worker_page {
        // Activity replaces the box's panes; the terminal remounts on return.
        rune::memo(
            "worker-activity",
            (
                revision,
                &s.selection.selected(),
                animate_lights,
                p.dark,
                s.psycho.version(),
                s.approvals.revision(),
                // The credential a request names is read after the tab first draws.
                s.home.credentials_revision(),
                s.approvals.inline_error().as_ref().map(|(_, m)| m.clone()),
                s.home.feed().len(),
                &s.shell.steps_open(),
                &s.approvals.inline(),
                // Its times are relative to now: redrawn when a minute passes.
                crate::features::usage::unix_now() / 60,
            ),
            || s.psycho.render("workerActivity", &super::psycho::activity::model(s, h, b, animate_lights), p),
        )
    } else if manager_page && s.manager_tab() == crate::features::shell::ManagerTab::Chat {
        // The chat replaces the box's panes; the terminal remounts on return.
        let target = crate::app::BoxRef::new(h.id(), &b.id);
        rune::memo(
            "manager-chat",
            (
                revision,
                &s.selection.selected(),
                animate_lights,
                p.dark,
                s.psycho.version(),
                s.chat_conversation(&target).map(|c| c.revision()),
                s.manager_files(&target).map(|f| f.revision),
                // Its times are relative to now: redrawn when a minute passes.
                crate::features::usage::unix_now() / 60,
            ),
            || chat_page(s, h, b, animate_lights, p),
        )
    } else if manager_page {
        // Overview, Reports and Jobs replace the box's panes; the terminal remounts on return.
        rune::memo(
            "manager-page",
            (
                revision,
                &s.selection.selected(),
                s.manager_tab(),
                animate_lights,
                p.dark,
                s.psycho.version(),
                s.manager_files(&crate::app::BoxRef::new(h.id(), &b.id)).map(|f| f.revision),
                // Its times are relative to now: redrawn when a minute passes.
                crate::features::usage::unix_now() / 60,
            ),
            || {
                let model = super::psycho::managers::page(s, h, b, animate_lights);
                // The report's Markdown is Rust's: the script leaves it a slot.
                let slots = model
                    .report
                    .iter()
                    .filter(|r| r.error.is_none())
                    .map(|r| ("manager-report".to_owned(), super::file_preview::markdown_body(&r.text, p)))
                    .collect();
                super::psycho::with_slots(slots, || s.psycho.render("managerPage", &model, p))
            },
        )
    } else if s.files.visible() {
        files_split(s, b, width - services_rail, p)
    } else {
        super::audit_tools::companion(s, super::shells::panes(s, b, p), p)
    };
    // One shape whether the panel is tucked, floating or docked, so the terminal keeps its place
    // in the tree: a different shape would remount it and drop its focus mid-typing (typing tucks
    // a floating panel). The floating panel is a later sibling of the content; a docked one is a
    // column beside it.
    let panel = s.panel_showing().then(|| {
        let model = super::psycho::panel::model(s, h, b, animate_lights);
        (model.docked, s.psycho.render("panel", &model, p))
    });
    let mut work = col()
        .key("panel-work")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .on_layout(|s: &mut State, [_, _, w, h]| s.shell.set_panel_area([w, h]))
        .child(content);
    let mut docked = None;
    if let Some((is_docked, panel)) = panel {
        if is_docked {
            docked = Some(panel);
        } else {
            // Where it was dropped; until it has been laid out once, at its corner.
            let [left, top] = s.panel_offset().unwrap_or([PANEL_MARGIN, PANEL_MARGIN]);
            let placed = s.panel_offset().is_some();
            work = work.child(
                col()
                    .key("panel-floating")
                    .w(super::psycho::panel::WIDTH)
                    .child(panel)
                    .on_layout(|s: &mut State, [_, _, w, h]| s.shell.set_panel_size([w, h]))
                    .pin(placed.then_some(left), Some(top), (!placed).then_some(PANEL_MARGIN), None),
            );
        }
    }
    // The task rail goes beside the terminal and what floats over it: the panel covers the lead's
    // terminal, never the open task's header.
    let docked_width = if docked.is_some() { super::psycho::panel::WIDTH } else { 0.0 };
    let work = super::task_rail::attach(s, work, width - docked_width - services_rail, animate_lights, p);
    let mut body = row().key("workspace-body").grow(1.0).min_h(0.0).w_full().child(work);
    if let Some(panel) = docked {
        body = body
            .child(hairline_v(p).key("panel-docked-line"))
            .child(col().key("panel-docked").w(super::psycho::panel::WIDTH).h_full().child(panel));
    }
    if s.services_rail_showing() {
        let rail = s.psycho.render("servicesRail", &super::psycho::rail::model(s, h, b), p);
        body = body
            .child(hairline_v(p).key("services-rail-line"))
            .child(col().key("services-rail").w(super::psycho::rail::WIDTH).h_full().child(rail));
    }
    let header = rune::memo(
        "js:ui:boxHeader",
        (
            revision,
            &s.selection.selected(),
            &s.boxes.pending(),
            (
                s.files.visible(),
                s.desktops.is_opening(),
                s.details_showing(),
                s.manager_tab(),
                s.panel_showing(),
                s.worker_tab(),
                super::psycho::workspace::box_state(s, h, b),
                (s.has_tasks(), s.task_rail_visible(), s.in_focus_mode()),
            ),
            (
                super::psycho::panel::usage(s, h, b).pill,
                s.services.workspace().revision(),
                width as u32,
                s.can_box_action(&crate::app::BoxRef::new(h.id(), &b.id), super::psycho::workspace::primary_action(b)),
                animate_lights,
                p.dark,
                s.psycho.version(),
            ),
            (
                s.editor.revision,
                s.editor.looking_for_editors(),
                &s.prefs.last_box_editor,
                s.can_open_editor(&crate::app::BoxRef::new(h.id(), &b.id)),
            ),
        ),
        || {
            let header = s.psycho.render(
                "boxHeader",
                &super::psycho::workspace::box_header_model(s, h, b, animate_lights, width),
                p,
            );
            if header_drags_window() { header.window_drag_only() } else { header }
        },
    );
    col().key("workspace").grow(1.0).h_full().min_w(0.0).fill(p.canvas).child(header).child(notice(s, p)).child(body)
}

/// A manager's chat: the thread, kept to its newest line, over where the message box will go.
fn chat_page(s: &State, h: &crate::app::Host, b: &Sandbox, animate: bool, p: &Palette) -> El {
    let model = super::psycho::chat::model(s, h, b, animate);
    let slots = super::psycho::chat::reply_slots(&model, p);
    let thread = super::psycho::with_slots(slots, || s.psycho.render("chat", &model, p));
    let target = crate::app::BoxRef::new(h.id(), &b.id);
    let opened = s.chat_conversation(&target).and_then(|c| c.opened());
    col()
        .key("chat-page")
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .child(
            col()
                .key("chat-scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::stick_bottom())
                // Opening a fold or showing more of it grows the thread while it follows its
                // newest line: stop following before the fold's own line goes above.
                .stick_bottom_stop_at(opened.map(|k| format!("chat-toggle-{k}")).unwrap_or_default(), 0.0)
                .child(thread),
        )
        .child(s.psycho.render("chatFooter", &model, p))
}

/// A page with no box header. Reached while the agent is maximized it has no sidebar either, so it
/// carries *Restore agent layout* itself.
fn page(s: &State, view: El, p: &Palette) -> El {
    let restore = if s.in_focus_mode() {
        row()
            .key("page-restore")
            .w_full()
            .px(14.0)
            .py(8.0)
            .fill(p.chrome)
            .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
            .child(
                super::widgets::button("page-restore-layout", "Restore agent layout", false, p)
                    .on_press(State::toggle_focus_mode),
            )
    } else {
        el()
    };
    col().key("workspace").grow(1.0).h_full().min_w(0.0).fill(p.canvas).child(restore).child(notice(s, p)).child(view)
}

/// Files: split beside the terminal (stacked in a narrow window), with a draggable
/// divider whose ratio is remembered, or maximized over it. Either way a header carries *Maximize*
/// (or *Restore*) and *Close*, and Esc outside the terminal closes.
fn files_split(s: &State, b: &Sandbox, width: f32, p: &Palette) -> El {
    let max = s.shell.files_max();
    let header = row()
        .key("files-header")
        .w_full()
        .gap(8.0)
        .padding(8.0)
        .center_y()
        .fill(p.surface)
        .child(text("Files").font(font::HEADLINE).color(p.text).role("heading").label("Files"))
        .child(el().grow(1.0))
        .child(
            super::widgets::button("files-maximize", if max { "Restore split" } else { "Maximize" }, false, p)
                .on_press(|s: &mut State| s.toggle_files_max()),
        )
        .child(super::widgets::button("files-close", "Close", false, p).on_press(|s: &mut State| s.close_files()));
    let files = col().key("files-side").grow(1.0).min_w(0.0).min_h(0.0).child(header).child(super::files::pane(s, p));
    if max {
        return files;
    }
    let terminal = super::audit_tools::companion(s, super::shells::panes(s, b, p), p);
    // Side by side while the terminal keeps room for a prompt; stacked in a narrow window.
    let stacked = width < 1100.0;
    let (key, axis, minimums) = if stacked {
        ("files-split-v", rune_kit::SplitAxis::Vertical, [180.0, 180.0])
    } else {
        ("files-split-h", rune_kit::SplitAxis::Horizontal, [420.0, 340.0])
    };
    super::shells::split(s, key.to_owned(), axis, minimums, terminal, files, p).grow(1.0).min_w(0.0).min_h(0.0)
}

/// On macOS the window has no titlebar of its own below the traffic-light strip, so the box header
/// moves it: a press on its bare parts drags the window, and its controls keep their presses.
/// `window_drag_only`, not `window_drag`: a double press on the header must not zoom the window.
/// Elsewhere the window manager draws the titlebar, so the header stays still. (Tests run it too.)
fn header_drags_window() -> bool {
    cfg!(target_os = "macos") || cfg!(test)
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
    let mut facts: Vec<(&str, String)> = vec![("Box ID", b.id.clone()), ("Status", b.lifecycle().title().to_string())];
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
    for (range, url) in crate::features::services::terminal_links(&content) {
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
