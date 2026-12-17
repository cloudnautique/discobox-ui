//! The task rail beside the lead's terminal: the list of tasks, or one task's terminal, files,
//! changes or services. The list and the pane's header are scripted (`psycho/work/rail.tsx`).

use super::widgets::{button, spinner};
use crate::app::State;
use crate::features::task_rail::{Changes, Pane, TaskTab, TerminalPreview};
use crate::features::terminals::Slot;
use crate::theme::{Palette, font};
use rune::{El, ScrollSpec, col, el, text};
use rune_kit::SplitAxis;

/// The narrowest content the rail sits beside (the two minimum widths); below it, the rail goes
/// under the terminal.
const BESIDE: f32 = 760.0;

/// `terminal` (and the panel floating over it) with the rail beside it, or under it in a narrow window, behind a draggable divider
/// whose ratio is remembered, like Files. `width` is what the two have together.
pub fn attach(s: &State, terminal: El, width: f32, animate_lights: bool, p: &Palette) -> El {
    // A manager's open task is in the pane beside its chat (`manager_page.rs`).
    if !s.task_rail_visible() || s.selected_manager().is_some() {
        return terminal;
    }
    let rail = col().key("task-rail").w_full().h_full().min_w(0.0).min_h(0.0).fill(p.surface);
    let rail = match s.active_task() {
        Some(pane) => rail
            .child(s.psycho.render("taskHeader", &super::psycho::tasks::header(s, pane), p))
            .child(content(s, pane, animate_lights, p)),
        None => match s.selected_family() {
            Some(family) => {
                rail.child(s.psycho.render("taskList", &super::psycho::tasks::model(s, &family, animate_lights), p))
            }
            None => rail,
        },
    };
    let (key, axis, minimums) = if width < BESIDE {
        ("tasks-split-v", SplitAxis::Vertical, [180.0, 180.0])
    } else {
        ("tasks-split-h", SplitAxis::Horizontal, [400.0, 360.0])
    };
    super::shells::split(s, key.to_owned(), axis, minimums, terminal, rail, p).grow(1.0).h_full().min_w(0.0).min_h(0.0)
}

fn caption(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CAPTION).color(p.text_secondary).wrap()
}

fn title(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::HEADLINE).color(p.text).max_lines(2)
}

pub(super) fn content(s: &State, pane: &Pane, animate: bool, p: &Palette) -> El {
    match pane.tab() {
        TaskTab::Activity => super::manager_page::task_activity(s, pane, animate, p),
        TaskTab::Terminal => terminal(s, pane, p),
        TaskTab::Files => el().w_full().grow(1.0).min_h(0.0).child(super::files::task_pane(s, p)),
        TaskTab::Services => super::psycho::inspector::task_services(s, p),
        TaskTab::Changes => match &pane.changes {
            Changes::Session(session) => {
                el().w_full().grow(1.0).min_h(0.0).child(super::audit_tools::session_pane(session, true, p))
            }
            Changes::Empty | Changes::Loading => loading("Opening changes…", p),
            Changes::NoSaved => col()
                .grow(1.0)
                .w_full()
                .center()
                .padding(10.0)
                .child(caption("Start this task to open its changes.", p)),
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
        // Framed as the lead's own terminal is.
        return col().w_full().grow(1.0).min_h(0.0).padding(8.0).child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(9.0)
                .radius(7.0)
                .fill(p.terminal_bg)
                .border(1.0, p.border)
                .child(super::terminal::view(term, Slot::Task, p))
                .child(super::terminal_status::strip(s, Slot::Task, p)),
        );
    }
    let stopped = s.find_box(pane.target()).is_some_and(|b| !b.has_running_runtime());
    let has_screen = matches!(pane.terminal(), Some(Ok(TerminalPreview { screen: Some(Ok(_)), .. })));
    if stopped && !has_screen {
        return col()
            .grow(1.0)
            .w_full()
            .center()
            .padding(10.0)
            .child(caption("This task is stopped. Start this task to open its terminal.", p));
    }
    match pane.terminal() {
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
