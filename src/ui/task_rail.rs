//! The work inbox's task cards and task workspace.

use super::icons;
use super::widgets::{button, field, hairline_v, icon_button, segmented, spinner, status_light};
use crate::app::actions::Action;
use crate::app::task_rail::{Data, Pane, Surface, Tab};
use crate::app::terminal::Slot;
use crate::app::{BoxRef, State};
use crate::theme::{Palette, font};
use crate::work::{self, Family};
use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};

pub fn attach(s: &State, agent: El, width: f32, animate_lights: bool, p: &Palette) -> El {
    if !s.task_rail_visible() {
        return agent;
    }
    let Some(family) = s.selected_family() else { return agent };
    if !family.has_tasks() && matches!(s.task_rail.surface, Surface::Tasks) {
        return agent;
    }
    let rail = match &s.task_rail.surface {
        Surface::Tasks => task_list(s, &family, animate_lights, p),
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

fn link(label: String, url: String, p: &Palette) -> El {
    text(label.clone())
        .font(font::CAPTION_SEMIBOLD)
        .color(p.accent)
        .role("link")
        .label(label)
        .cursor(rune::Cursor::Pointer)
        .focusable(true)
        .on_press_tx(move |s: &mut State, tx: &mut Tx| {
            if let Err(e) = tx.open_url(&url) {
                s.notice = Some((e.to_string(), true));
            }
        })
}

fn task_list(s: &State, family: &Family, animate_lights: bool, p: &Palette) -> El {
    let header = row()
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .center_y()
        .child(
            col()
                .gap(4.0)
                .min_w(0.0)
                .grow(1.0)
                .child(title(&format!("Tasks · {}", family.task_count()), p))
                .child(caption(family.lead.title(), p)),
        )
        .child(button("task-services", "Services", false, p).on_press(|s: &mut State| s.toggle_task_services()));
    let mut list = col().w_full().padding(12.0).gap(10.0);
    for work in &family.work {
        if work.id.issue.is_some() || !work.pull_requests.is_empty() {
            let mut refs = row().gap(10.0).w_full().center_y();
            if let Some(issue) = work.id.issue
                && let Some(url) = work.github_url(issue, false)
            {
                refs = refs.child(link(format!("Issue #{issue}"), url, p));
            }
            for pr in &work.pull_requests {
                if let Some(url) = work.github_url(*pr, true) {
                    refs = refs.child(link(format!("PR #{pr}"), url, p));
                }
            }
            list = list.child(col().gap(4.0).child(caption(&work.title(), p)).child(refs));
        }
        for item in work.boxes.iter().filter(|item| item.key() != family.lead.key()) {
            let id = BoxRef::new(&item.host, &item.b.id);
            let current = s.selected.as_ref() == Some(&id);
            let state = work::status_label(item);
            let note =
                item.b.tag("job").filter(|job| !job.is_empty()).map_or(state.clone(), |job| format!("{job} · {state}"));
            let mut card = col()
                .key(format!("work.task.{}", item.b.id))
                .w_full()
                .padding(10.0)
                .gap(4.0)
                .radius(6.0)
                .fill(p.chrome)
                .hover_fill(p.hover)
                .label(item.title().to_string())
                .role("button")
                .focusable(!current)
                .disabled(current)
                .on_press(move |s: &mut State| s.open_task(id.clone()))
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(status_light(item.indicator(), animate_lights, p))
                        .child(
                            text(item.title().to_string())
                                .font(font::CALLOUT_SEMIBOLD)
                                .color(p.text)
                                .max_lines(2)
                                .grow(1.0),
                        )
                        .child(
                            icon(if current { &icons::CHECK } else { &icons::CHEVRON_RIGHT }, 12.0)
                                .color(p.text_secondary),
                        ),
                )
                .child(caption(&note, p));
            if let Some(activity) = &item.activity
                && !activity.message.is_empty()
            {
                card = card.child(text(activity.message.clone()).font(font::CAPTION).color(p.text).max_lines(3));
            }
            list = list.child(card);
        }
    }
    if family.task_count() == 0 {
        list = list.child(caption("No child boxes reported.", p));
    }
    card_body(
        col()
            .h_full()
            .min_h(0.0)
            .child(header)
            .child(line(p))
            .child(el().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(list)),
        p,
    )
}

fn task_pane(s: &State, pane: &Pane, p: &Palette) -> El {
    let tabs = segmented("task-view", &Tab::ALL, pane.tab, p, |s: &mut State, tab| s.pick_task_tab(tab)).w_full();
    let count = s.approvals.count_for_box(&pane.target.host, &pane.target.id);
    let approvals = (count > 0).then(|| {
        let target = pane.target.clone();
        row().child(
            button("task-review-approvals", &format!("Review approvals ({count})"), false, p)
                .on_press(move |s: &mut State| s.open_box_approvals(target.host.clone(), target.id.clone())),
        )
    });
    let start = s.find_box(&pane.target).filter(|b| Action::Start.available(b)).map(|_| {
        let target = pane.target.clone();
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
                .child(title(&s.box_title(&pane.target), p).min_w(0.0).grow(1.0))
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
                .child(caption(&s.box_title(&pane.target), p)),
        )
        .child(
            icon_button("close-task-services", &icons::X, "Close network services", p)
                .on_press(|s: &mut State| s.close_task_pane()),
        );
    card_body(col().h_full().min_h(0.0).child(header).child(line(p)).child(content(s, pane, p)), p)
}

fn content(s: &State, pane: &Pane, p: &Palette) -> El {
    if pane.tab == Tab::Terminal
        && let Some(term) = s.terminal_in(Slot::Task)
    {
        return col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(super::terminal::view(term, Slot::Task, p))
            .child(super::terminal_status::strip(s, Slot::Task, p));
    }
    let stopped = s.find_box(&pane.target).is_some_and(|b| !b.has_running_runtime());
    let has_screen = matches!(&pane.content, Some(Ok(Data::Terminal { screen: Some(Ok(_)), .. })));
    if stopped && (pane.tab != Tab::Terminal || !has_screen) {
        return col().grow(1.0).w_full().center().padding(10.0).child(caption(pane.tab.start_required(), p));
    }
    match &pane.content {
        None | Some(Ok(Data::Terminal { screen: None, .. })) => col()
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .center()
            .gap(8.0)
            .padding(10.0)
            .child(spinner(16.0, p))
            .child(caption(pane.tab.loading(), p)),
        Some(Err(e)) | Some(Ok(Data::Terminal { screen: Some(Err(e)), .. })) => col()
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .center()
            .gap(8.0)
            .padding(10.0)
            .child(title(pane.tab.unavailable(), p))
            .child(caption(&e.message, p).selectable(true))
            .child(
                button("retry-task", if pane.tab == Tab::Terminal { "Reload terminal" } else { "Try again" }, false, p)
                    .on_press(|s: &mut State| s.read_task_pane()),
            ),
        Some(Ok(Data::Changes(screen) | Data::Terminal { screen: Some(Ok(screen)), .. })) => {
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
        Some(Ok(Data::Services(list))) => {
            let mut cards = col().w_full().padding(10.0).gap(7.0);
            if list.services.is_empty() {
                cards = cards.child(caption("No network services", p));
            }
            for service in &list.services {
                let ports = service.ports.iter().flatten().map(u16::to_string).collect::<Vec<_>>().join(", ");
                let status =
                    if ports.is_empty() { service.status.clone() } else { format!("{} · {ports}", service.status) };
                let problem = service.problem.as_deref().or(service.error.as_deref());
                let mut card = col()
                    .key(format!("task-service-{}", service.id))
                    .w_full()
                    .padding(8.0)
                    .gap(4.0)
                    .radius(6.0)
                    .fill(p.chrome)
                    .child(text(service.name.clone()).font(font::CALLOUT_SEMIBOLD).color(p.text).wrap())
                    .child(caption(service.description.as_deref().unwrap_or(""), p))
                    .child(caption(&status, p));
                if let Some(problem) = problem {
                    card = card.child(text(problem.to_string()).font(font::CAPTION).color(p.warning).wrap());
                }
                cards = cards.child(card);
            }
            el().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(cards)
        }
        Some(Ok(Data::Files(dir))) => {
            let directory = dir.path.trim_end_matches('/');
            let parent = directory
                .rsplit_once('/')
                .map(|(parent, _)| if parent.is_empty() { "/" } else { parent })
                .map(str::to_string);
            let parent_button =
                button("task-files-up", "Up", false, p).disabled(parent.is_none()).on_press(move |s: &mut State| {
                    if let Some(parent) = &parent {
                        s.task_directory(parent);
                    }
                });
            let input = field("task-directory", &pane.path, "Folder path", true, p)
                .color(p.text)
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut State| {
                    let Surface::Task(pane) = &mut s.task_rail.surface else { unreachable!() };
                    &mut pane.path
                })
                .on_submit(|s: &mut State, _| s.read_task_pane());
            let mut entries = col().w_full().gap(3.0).padding(8.0);
            for entry in &dir.entries {
                let icon_ = if entry.directory() { &icons::FOLDER } else { &icons::PACKAGE };
                let path = entry.path.clone();
                let mut item = row()
                    .key(format!("task-file-{}", entry.path))
                    .w_full()
                    .padding(6.0)
                    .gap(8.0)
                    .center_y()
                    .child(icon(icon_, 13.0).color(p.text_secondary))
                    .child(text(entry.name.clone()).font(font::CALLOUT).color(p.text).truncate());
                if entry.directory() {
                    item = item
                        .role("button")
                        .focusable(true)
                        .hover_fill(p.hover)
                        .on_press(move |s: &mut State| s.task_directory(&path));
                }
                entries = entries.child(item);
            }
            if dir.entries.is_empty() {
                entries = entries.child(caption("This folder is empty", p));
            }
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(row().w_full().padding(7.0).gap(6.0).center_y().child(parent_button).child(input))
                .child(el().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(entries))
        }
    }
}
