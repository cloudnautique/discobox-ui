//! The audit companion pane and Tools & review sheet.

use super::icons;
use super::widgets::{button, confirmation, field, icon_button, menu_button, sheet, spinner};
use crate::app::{BoxRef, State};
use crate::client::{AUDIT_SOURCES, AuditRecord};
use crate::features::audit_tools::{Audit, Part, Session, Tools};
use crate::theme::{Palette, font};
use rune::{El, FileDialogOptions, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text};
use rune_kit::{Kit, SplitPane};
use std::borrow::Cow;
use std::rc::Rc;

/// *Audit* and *Tools*, as the header's tools button and the box menu list them.
pub fn items(menu: PopupMenu) -> PopupMenu {
    menu.item(PopupItem::new("audit", "Audit")).item(PopupItem::new("tools", "Tools"))
}

/// Runs a pick from [`items`] on the open box, when that is still `target`.
pub fn pick(s: &mut State, target: &BoxRef, id: &str, tx: &mut Tx) {
    if s.selection.selected() != Some(target) {
        return;
    }
    match id {
        "audit" => open_audit(s, tx),
        "tools" => s.open_tools(),
        _ => {}
    }
}

/// The header's workspace tools menu, for the box it shows.
pub fn menu(target: BoxRef, tx: &mut Tx) {
    tx.popup_menu(items(PopupMenu::new()), "workspace-tools-menu", move |s: &mut State, picked, tx| {
        if let Some(id) = picked {
            pick(s, &target, id, tx);
        }
    });
}

pub fn open_audit(s: &mut State, tx: &mut Tx) {
    s.open_audit();
    tx.focus("audit-search", false);
}

pub fn companion(s: &State, agent: El, p: &Palette) -> El {
    let view = if let Some(audit) = &s.extras.audit {
        audit_pane(audit, p)
    } else if let Some(session) = &s.extras.session {
        session_pane(session, false, p)
    } else {
        return agent;
    };
    SplitPane::horizontal(0.55, agent, view)
        .key("workspace-extra-split")
        .min_sizes(280.0, 350.0)
        .divider_color(p.border)
        .build(&Kit::neutral(p.dark))
        .grow(1.0)
        .min_w(0.0)
}

fn caption(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CAPTION).color(p.text_secondary).wrap()
}

fn heading(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CALLOUT_SEMIBOLD).color(p.text)
}

fn warning(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CAPTION).color(p.warning).wrap().selectable(true)
}

fn audit_pane(a: &Audit, p: &Palette) -> El {
    let controls = row()
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(5.0)
        .center_y()
        .child(menu_button("audit-source", &a.source, p).on_press(|s: &mut State, tx: &mut Tx| {
            let Some(audit) = &s.extras.audit else { return };
            let menu = std::iter::once("All").chain(AUDIT_SOURCES).fold(PopupMenu::new(), |menu, source| {
                menu.item(PopupItem::new(source, source).checked(audit.source == source))
            });
            tx.popup_menu(menu, "audit-source", |s: &mut State, pick, _| {
                if let Some((a, source)) = s.extras.audit.as_mut().zip(pick) {
                    a.source = source.into();
                    a.reconcile_selection();
                }
            });
        }))
        .child(button("audit-follow", "Follow", a.follow, p).checked(a.follow).on_press(|s: &mut State| {
            if let Some(a) = &mut s.extras.audit {
                a.follow = !a.follow;
            }
        }))
        .child(
            field("audit-search", &a.query, "Search audit", false, p)
                .color(p.text)
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut State| &mut s.extras.audit.as_mut().expect("audit open").query),
        )
        .child(
            icon_button("audit-refresh", &icons::REFRESH, "Refresh audit", p)
                .disabled(a.loading)
                .on_press(|s: &mut State| s.read_audit(false)),
        );
    let mut notices = col().w_full().gap(6.0).px(8.0);
    if !a.missing.is_empty() {
        notices = notices.child(warning(&format!("Unavailable trails: {}", a.missing.join("; ")), p));
    }
    if !a.limited.is_empty() {
        notices = notices.child(warning(
            &format!("Recent-event limit reached: {}. Earlier events may be missing.", a.limited.join(", ")),
            p,
        ));
    }
    if a.retention_limited {
        notices = notices.child(warning(
            "Audit history reached its 32 MiB or 50,000-event limit. Oldest events are removed as new events arrive.",
            p,
        ));
    }
    if let Some(error) = &a.error {
        notices = notices.child(warning(error, p));
    }
    let palette = *p;
    let indices = Rc::new(a.filtered_indices());
    let keys = indices.clone();
    let list = if !indices.is_empty() {
        col().key("audit-events").w_full().h_full().min_h(0.0).scroll(ScrollSpec::default()).child(
            col().key("audit-event-rows").growth(rune::GrowthSpec::default()).virtual_rows(
                indices.len(),
                49.0,
                move |s: &State, index| {
                    s.extras.audit.as_ref().and_then(|a| a.records.get(keys[index])).map_or_else(
                        || Cow::Owned(format!("missing-{index}")),
                        |record| Cow::Borrowed(record.id.as_str()),
                    )
                },
                move |s: &State, index| {
                    let Some(audit) = &s.extras.audit else { return el() };
                    let Some(r) = audit.records.get(indices[index]) else { return el() };
                    audit_row(audit, r, &palette)
                },
            ),
        )
    } else {
        el().w_full().h_full().center().child(if a.records.is_empty() && a.error.is_none() {
            caption(if a.last_read.is_none() { "Reading audit…" } else { "No audit events" }, p)
        } else {
            el()
        })
    };
    let panes = if a.record().is_some() {
        SplitPane::vertical(2.0 / 3.0, list, detail(a, p))
            .key("audit-list-detail")
            .min_sizes(100.0, 130.0)
            .divider_color(p.border)
            .build(&Kit::neutral(p.dark))
            .grow(1.0)
            .min_h(0.0)
    } else {
        list.grow(1.0).min_h(0.0)
    };
    let last = a
        .last_read
        .map_or_else(String::new, |at| chrono::DateTime::<chrono::Utc>::from(at).format("%H:%M:%S UTC").to_string());
    let footer = row()
        .w_full()
        .px(8.0)
        .py(8.0)
        .gap(7.0)
        .center_y()
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(
            text(format!("{} retained events", a.records.len())).font(font::CAPTION).color(p.text_secondary).truncate(),
        )
        .child(el().grow(1.0))
        .child(text(last).font(font::CAPTION).color(p.text_tertiary).truncate())
        .child(
            button("audit-older", "Load older", false, p)
                .disabled(!a.can_load_older())
                .opacity(if a.can_load_older() { 1.0 } else { 0.5 })
                .on_press(|s: &mut State| s.read_audit(true)),
        );
    col()
        .key("audit-pane")
        .w_full()
        .h_full()
        .min_h(0.0)
        .fill(p.surface)
        .child(row().px(8.0).py(5.0).center_y().child(heading("Audit", p)).child(el().grow(1.0)).child(
            icon_button("close-audit", &icons::X, "Close Audit", p).on_press(|s: &mut State| s.extras.audit = None),
        ))
        .child(controls)
        .child(notices)
        .child(panes)
        .child(footer)
}

fn audit_row(a: &Audit, r: &AuditRecord, p: &Palette) -> El {
    let selected = a.selected.as_ref() == Some(&r.id);
    let id = r.id.clone();
    col()
        .key(format!("audit-row-{}", r.id))
        .w_full()
        .px(8.0)
        .py(6.0)
        .gap(3.0)
        .fill(if selected { p.selection } else { p.surface })
        .hover_fill(p.hover)
        .focusable(true)
        .role("option")
        .checked(selected)
        .label(r.summary.clone())
        .on_press(move |s: &mut State| s.select_audit_record(id.clone()))
        .child(text(r.summary.clone()).font(font::CALLOUT).color(p.text).truncate())
        .child(text(format!("{} · {}", r.source, r.time)).font(font::CAPTION).color(p.text_secondary).truncate())
}

fn detail(a: &Audit, p: &Palette) -> El {
    let Some(r) = a.record() else { return el() };
    let mut header = row()
        .w_full()
        .center_y()
        .gap(5.0)
        .px(8.0)
        .py(6.0)
        .child(text(r.source.clone()).font(font::CAPTION_SEMIBOLD).color(p.text))
        .child(el().grow(1.0));
    if r.source == "HTTP" && r.record_id.is_some() && r.pool_id.is_some() {
        header = header
            .child(
                button("audit-request-body", "Request body", false, p)
                    .on_press(|s: &mut State| s.read_audit_body(Part::Request)),
            )
            .child(
                button("audit-response-body", "Response body", false, p)
                    .on_press(|s: &mut State| s.read_audit_body(Part::Response)),
            )
            .child(menu_button("audit-export", "Export", p).on_press(|_: &mut State, tx: &mut Tx| {
                let menu = [Part::Request, Part::Response, Part::Stream]
                    .into_iter()
                    .fold(PopupMenu::new(), |menu, part| menu.item(PopupItem::new(part.id(), part.export_title())));
                tx.popup_menu(menu, "audit-export", |s: &mut State, choice, tx| {
                    let Some(part) = [Part::Request, Part::Response, Part::Stream]
                        .into_iter()
                        .find(|part| Some(part.id()) == choice)
                    else {
                        return;
                    };
                    export(s, tx, part);
                });
            }));
    }
    let mut contents = col()
        .w_full()
        .padding(8.0)
        .gap(8.0)
        .child(text(r.detail.clone()).font(font::MONO).color(p.text).wrap().selectable(true));
    if let Some(status) = &a.export_status {
        contents = contents.child(caption(status, p));
    }
    if let Some(preview) = a.body.as_ref().filter(|b| b.id == r.id) {
        contents = contents.child(heading(preview.part.title(), p)).child(match &preview.value {
            None => spinner(14.0, p),
            Some(Ok(text_)) => text(text_.clone()).font(font::MONO).color(p.text).wrap().selectable(true),
            Some(Err(e)) => warning(&e.message, p),
        });
    }
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .child(header)
        .child(el().w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(contents))
}

fn export(s: &mut State, tx: &mut Tx, part: Part) {
    let Some(record) = s.extras.audit.as_ref().and_then(|a| a.record()) else { return };
    let (id, file_id) = (record.id.clone(), record.record_id.as_deref().unwrap_or("recording"));
    let safe_file_id =
        file_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect::<String>();
    let default = format!("{safe_file_id}-{}.{}", part.id(), if part == Part::Stream { "jsonl" } else { "bin" });
    tx.save_file(
        FileDialogOptions { title: "Export recording".into(), file_name: Some(default), ..Default::default() },
        move |s: &mut State, result, _| match result {
            Ok(Some(path)) => s.save_audit_body(part, &id, path),
            Ok(None) => {}
            Err(error) => s.notice = Some((format!("Couldn’t export recording: {error}"), true)),
        },
    );
}

pub(super) fn session_pane(session: &Session, embedded: bool, p: &Palette) -> El {
    let title = if session.exec.is_harness() { "Additional session".into() } else { session.exec.title() };
    let body = if let Some(screen) = &session.screen {
        let mut lines = screen.scrollback.clone();
        lines.extend(screen.lines.iter().cloned());
        text(lines.join("\n")).font(font::MONO).color(p.terminal_fg).selectable(true)
    } else if let Some(error) = &session.error {
        text(error.clone()).font(font::MONO).color(p.terminal_fg).wrap()
    } else {
        text("Loading the terminal…").font(font::MONO).color(p.terminal_fg)
    };
    let label =
        if embedded && session.screen.as_ref().is_some_and(|screen| screen.exited || screen.observed_at.is_some()) {
            "Saved terminal state · Read only"
        } else {
            "Preview · read-only"
        };
    let controls = (!embedded).then(|| {
        row()
            .gap(8.0)
            .center_y()
            .child(
                icon_button("refresh-workspace-session", &icons::REFRESH, "Reload this terminal", p)
                    .on_press(|s: &mut State| s.read_session_screen()),
            )
            .child(
                icon_button("close-workspace-session", &icons::X, "Hide session", p)
                    .on_press(|s: &mut State| s.extras.session = None),
            )
    });
    col()
        .key(if embedded { "task-changes-session" } else { "workspace-session" })
        .w_full()
        .h_full()
        .min_h(0.0)
        .px(8.0)
        .pb(8.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .py(6.0)
                .child(heading(&title, p))
                .child(el().grow(1.0))
                .child(caption(label, p))
                .children(controls),
        )
        .child(
            el().w_full()
                .grow(1.0)
                .min_h(0.0)
                .padding(12.0)
                .radius(7.0)
                .fill(p.terminal_bg)
                .scroll(ScrollSpec::stick_bottom())
                .scroll_xy()
                .child(body),
        )
}

fn card(p: &Palette) -> El {
    col().w_full().radius(8.0).fill(p.chrome).border(1.0, p.border)
}

fn tool_row(title: &str, detail: &str, problem: &str, enabled: bool, p: &Palette) -> El {
    let mut labels = col().gap(4.0).grow(1.0).min_w(0.0).child(heading(title, p));
    if !detail.is_empty() {
        labels = labels.child(caption(detail, p));
    }
    if !problem.is_empty() {
        labels = labels.child(warning(problem, p));
    }
    row()
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .center_y()
        .role("button")
        .label(title.to_string())
        .focusable(enabled)
        .disabled(!enabled)
        .hover_fill(if enabled { p.hover } else { p.chrome })
        .child(icon(&icons::TERMINAL, 16.0).color(p.accent))
        .child(labels)
        .child(icon(&icons::CHEVRON_RIGHT, 12.0).color(p.text_tertiary))
}

fn tools(s: &State, t: &Tools, p: &Palette) -> El {
    let running = s.selected_box().is_some_and(|(_, b)| b.is_running());
    let mut list = card(p);
    if t.loading {
        list = list
            .child(row().padding(16.0).gap(8.0).center_y().child(spinner(14.0, p)).child(caption("Loading tools…", p)));
    } else if t.tools.is_empty() {
        list = list.child(
            col()
                .padding(16.0)
                .gap(6.0)
                .child(heading("No tools available", p))
                .child(caption("Tools reported by this task appear here.", p)),
        );
    } else {
        for tool in &t.tools {
            let enabled = !t.busy && running && tool.available();
            let problem = if tool.problem.is_empty() && tool.runs != "sandbox" {
                "This tool cannot run in this task."
            } else {
                &tool.problem
            };
            let id = tool.id.clone();
            list = list.child(
                tool_row(&tool.name, &tool.description, problem, enabled, p)
                    .key(format!("launch-{}", tool.id))
                    .on_press(move |s: &mut State| s.launch_tool(Some(&id), false)),
            );
        }
    }
    list
}

fn tool_state(s: &mut State) -> &mut Tools {
    s.extras.tools.as_mut().expect("tools open")
}

pub fn tools_sheet(s: &State, t: &Tools, height: f32, p: &Palette) -> El {
    let advanced = button("advanced-review", "Advanced review", false, p)
        .disabled(t.busy)
        .on_press(|s: &mut State| tool_state(s).advanced ^= true);
    let mut advanced_card = card(p)
        .padding(12.0)
        .gap(8.0)
        .child(row().child(advanced))
        .child(caption("Compare commits, branches or pull-request refs.", p));
    if t.advanced {
        advanced_card = advanced_card
            .child(heading("Base ref or SHA", p))
            .child(
                field("review-base", &t.base, "main", false, p)
                    .color(p.text)
                    .disabled(t.busy)
                    .on_edit(|s: &mut State| &mut tool_state(s).base),
            )
            .child(heading("Head ref or SHA", p))
            .child(
                field("review-head", &t.head, "feature-branch", false, p)
                    .color(p.text)
                    .disabled(t.busy)
                    .on_edit(|s: &mut State| &mut tool_state(s).head),
            )
            .child(caption("Both refs must be available in this task. Review comments stay in its repository.", p))
            .child(
                row().child(el().grow(1.0)).child(
                    button("open-review", "Open review", true, p)
                        .disabled(!t.can_review())
                        .opacity(if t.can_review() { 1.0 } else { 0.5 })
                        .on_press(|s: &mut State| s.launch_tool(Some("ai.discobox.diff"), true)),
                ),
            );
    }
    let mut body = col()
        .w_full()
        .gap(12.0)
        .child(heading("Task tools", p))
        .child(caption("Open a tool beside your agent.", p))
        .child(tools(s, t, p))
        .child(advanced_card)
        .child(heading("Additional session", p))
        .child(caption("Keep your current agent and open another session in this task.", p))
        .child(
            card(p).child(
                tool_row(
                    "Open another agent session",
                    "Uses this task’s harness and working directory.",
                    "",
                    !t.busy && !t.loading && s.selected_box().is_some_and(|(_, b)| b.is_running()),
                    p,
                )
                .key("new-agent-session")
                .on_press(|s: &mut State| s.launch_tool(None, false)),
            ),
        );
    if let Some(error) = &t.error {
        body = body.child(warning(error, p));
    }
    let footer = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(if t.busy { spinner(14.0, p) } else { el() })
        .child(if t.busy { caption("Opening session…", p) } else { el() })
        .child(el().grow(1.0))
        .child(button("tools-done", "Done", false, p).disabled(t.busy).on_press(|s: &mut State| s.close_tools()));
    let title = s.selection.selected().map(|target| s.box_title(target));
    let content = confirmation(
        "Tools & review",
        &icons::TERMINAL,
        title.as_deref(),
        el().w_full().h((height - 208.0).clamp(200.0, 480.0)).scroll(ScrollSpec::default()).child(body),
        footer,
        p,
    );
    sheet("tools-sheet", 620.0, content, p, |s: &mut State| s.close_tools())
}
