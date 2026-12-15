//! The work inbox's task cards and task workspace.

use super::icons;
use super::widgets::{button, hairline_v, icon_button, segmented, spinner};
use crate::app::State;
use crate::features::boxes::Action;
use crate::features::task_rail::{Changes, Pane, Surface, Tab, TerminalPreview};
use crate::features::terminals::Slot;
use crate::theme::{Palette, font};
use crate::work::Family;
use rune::{El, ScrollSpec, col, el, icon, row, text};

pub fn attach(s: &State, agent: El, width: f32, animate_lights: bool, p: &Palette) -> El {
    if !s.task_rail_visible() {
        return agent;
    }
    let Some(family) = s.selected_family() else { return agent };
    if !family.has_tasks() && matches!(s.task_rail.surface(), Surface::Tasks) {
        return agent;
    }
    let rail = match &s.task_rail.surface() {
        Surface::Tasks => scripted_list(s, &family, animate_lights, p),
        Surface::Task(pane) => task_pane(s, pane, p),
        Surface::Network(pane) => network_pane(s, pane, p),
    };
    if stack(width) {
        col()
            .key("workspace-with-tasks")
            .grow(1.0)
            .min_h(0.0)
            .min_w(0.0)
            .h_full()
            .child(agent.h(0.0).grow(1.0).min_h(0.0))
            .child(el().h(1.0).w_full().fill(p.border))
            .child(rail.h(230.0).w_full())
    } else {
        row()
            .key("workspace-with-tasks")
            .grow(1.0)
            .min_w(0.0)
            .h_full()
            .child(agent.min_w(0.0))
            .child(hairline_v(p))
            .child(rail.w((width * 0.39).clamp(266.0, 460.0)).h_full())
    }
}

pub fn stack(pane_width: f32) -> bool {
    pane_width < 760.0
}

fn card_body(children: El, p: &Palette) -> El {
    col().key("task-rail").min_w(0.0).min_h(0.0).fill(p.surface).child(children)
}

fn caption(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CAPTION).color(p.text_secondary).wrap()
}

fn title(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::HEADLINE).color(p.text).max_lines(2)
}

fn line(p: &Palette) -> El {
    el().h(1.0).w_full().fill(p.border)
}

/// The task cards, drawn by `psycho/tasks/list.tsx`.
fn scripted_list(s: &State, family: &Family, animate_lights: bool, p: &Palette) -> El {
    s.psycho.render("taskList", &super::psycho::tasks::model(s, family, animate_lights), p)
}

fn task_pane(s: &State, pane: &Pane, p: &Palette) -> El {
    let tabs = segmented("task-view", &Tab::ALL, pane.tab(), p, |s: &mut State, tab| s.pick_task_tab(tab)).w_full();
    let count = s.approvals.count_for_box(&pane.target().host, &pane.target().id);
    let approvals = (count > 0).then(|| {
        let target = pane.target().clone();
        row().child(
            button("task-review-approvals", &format!("Review approvals ({count})"), false, p)
                .on_press(move |s: &mut State| s.open_box_approvals(target.host.clone(), target.id.clone())),
        )
    });
    let start = s.find_box(pane.target()).filter(|b| Action::Start.available(b)).map(|_| {
        let target = pane.target().clone();
        button("start-task", "Start Box", false, p)
            .disabled(!s.can_box_action(&target, Action::Start))
            .on_press(move |s: &mut State| s.box_action(&target, "start", None))
    });
    let header = col()
        .w_full()
        .px(10.0)
        .py(7.0)
        .gap(6.0)
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(button("task-back", "Tasks", false, p).on_press(|s: &mut State| s.close_task_pane()))
                .child(title(&s.box_title(pane.target()), p).min_w(0.0).grow(1.0))
                .children(start)
                .child(
                    icon_button("reload-task", &icons::REFRESH, "Reload task", p)
                        .on_press(|s: &mut State| s.read_task_pane()),
                ),
        )
        .children(approvals)
        .child(tabs);
    card_body(col().h_full().min_h(0.0).child(header).child(line(p)).child(content(s, pane, p)), p)
}

fn network_pane(s: &State, pane: &Pane, p: &Palette) -> El {
    let header = row()
        .padding(12.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::NETWORK, 16.0).color(p.accent))
        .child(
            col()
                .gap(4.0)
                .grow(1.0)
                .min_w(0.0)
                .child(title("Network services", p))
                .child(caption(&s.box_title(pane.target()), p)),
        )
        .child(
            icon_button("close-task-services", &icons::X, "Close network services", p)
                .on_press(|s: &mut State| s.close_task_pane()),
        );
    card_body(
        col().h_full().min_h(0.0).child(header).child(line(p)).child(super::psycho::inspector::task_services(s, p)),
        p,
    )
}

fn content(s: &State, pane: &Pane, p: &Palette) -> El {
    match pane.tab() {
        Tab::Terminal => terminal(s, pane, p),
        Tab::Files => el().w_full().grow(1.0).min_h(0.0).child(super::files::task_pane(s, p)),
        Tab::Services => super::psycho::inspector::task_services(s, p),
        Tab::Changes => match &pane.changes {
            Changes::Session(session) => {
                el().w_full().grow(1.0).min_h(0.0).child(super::audit_tools::session_pane(session, true, p))
            }
            Changes::Empty | Changes::Loading => loading("Opening changes…", p),
            Changes::NoSaved => {
                col().grow(1.0).w_full().center().padding(10.0).child(caption("Start this box to open its changes.", p))
            }
            Changes::Error(error) => retry("Changes unavailable", &error.message, "Try again", p),
        },
    }
}

fn loading(label: &str, p: &Palette) -> El {
    col().grow(1.0).min_h(0.0).w_full().center().gap(8.0).padding(10.0).child(spinner(16.0, p)).child(caption(label, p))
}

fn retry(heading: &str, message: &str, label: &str, p: &Palette) -> El {
    col()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .center()
        .gap(8.0)
        .padding(10.0)
        .child(title(heading, p))
        .child(caption(message, p).selectable(true))
        .child(button("retry-task", label, false, p).on_press(|s: &mut State| s.read_task_pane()))
}

fn terminal(s: &State, pane: &Pane, p: &Palette) -> El {
    if let Some(term) = s.terminal_in(Slot::Task) {
        return col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(super::terminal::view(term, Slot::Task, p))
            .child(super::terminal_status::strip(s, Slot::Task, p));
    }
    let stopped = s.find_box(pane.target()).is_some_and(|b| !b.has_running_runtime());
    let has_screen = matches!(&pane.terminal(), Some(Ok(TerminalPreview { screen: Some(Ok(_)), .. })));
    if stopped && !has_screen {
        return col()
            .grow(1.0)
            .w_full()
            .center()
            .padding(10.0)
            .child(caption("This box is stopped. Start this box to open its terminal.", p));
    }
    match &pane.terminal() {
        None | Some(Ok(TerminalPreview { screen: None, .. })) => loading("Loading task…", p),
        Some(Err(e)) | Some(Ok(TerminalPreview { screen: Some(Err(e)), .. })) => {
            retry("Task terminal unavailable", &e.message, "Reload terminal", p)
        }
        Some(Ok(TerminalPreview { screen: Some(Ok(screen)), .. })) => {
            let mut lines: Vec<_> = screen.scrollback.iter().chain(&screen.lines).map(String::as_str).collect();
            while lines.last().is_some_and(|line| line.trim().is_empty()) {
                lines.pop();
            }
            let label = if stopped || screen.exited || screen.observed_at.is_some() {
                "Saved terminal state · Read only"
            } else {
                "Preview · read-only"
            };
            col().w_full().grow(1.0).min_h(0.0).padding(8.0).gap(5.0).child(caption(label, p)).child(
                el().w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .padding(9.0)
                    .radius(7.0)
                    .fill(p.terminal_bg)
                    .border(1.0, p.border)
                    .scroll(ScrollSpec::stick_bottom())
                    .scroll_xy()
                    .child(text(lines.join("\n")).font(font::MONO).color(p.terminal_fg).selectable(true)),
            )
        }
    }
}
