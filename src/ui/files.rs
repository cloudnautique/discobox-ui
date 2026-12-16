use super::{icons, widgets};
use crate::app::State;
use crate::client::files::Entry;
use crate::features::files::{Choice, Conflict, DragStatus};
use crate::theme::{Palette, font};
use rune::{El, PopupAnchor, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text};

pub fn pane(s: &State, p: &Palette) -> El {
    browser(s, false, p)
}

pub fn task_pane(s: &State, p: &Palette) -> El {
    browser(s, true, p)
}

fn browser(s: &State, compact: bool, p: &Palette) -> El {
    let b = &s.files;
    let mut toolbar = row()
        .gap(6.0)
        .center_y()
        .child(
            widgets::button("files-source", "Source", false, p)
                .disabled(!b.can_navigate())
                .on_press(|s: &mut State| s.load_files(s.files.source.clone())),
        )
        .child(
            widgets::button("files-up", "Up", false, p).disabled(!b.can_navigate() || b.directory() == "/").on_press(
                |s: &mut State| {
                    let parent = s
                        .files
                        .directory()
                        .rsplit_once('/')
                        .map(|(parent, _)| parent)
                        .filter(|p| !p.is_empty())
                        .unwrap_or("/");
                    s.load_files(parent.to_string());
                },
            ),
        )
        .child(el().grow(1.0))
        .child(
            widgets::button("files-preview", "Preview", false, p).disabled(b.preview_selection().is_none()).on_press(
                |s: &mut State, tx: &mut Tx| {
                    if let Some(path) = s.files.preview_selection().map(|entry| entry.path.clone()) {
                        super::file_preview::open(s, &path, tx);
                    }
                },
            ),
        );
    let upload = widgets::menu_button("files-upload", "Upload…", p).disabled(!b.can_transfer()).on_press(
        |s: &mut State, tx: &mut Tx| {
            let identity = s.files.identity().clone();
            let menu = PopupMenu::new()
                .item(PopupItem::new("files", "Choose Files…"))
                .item(PopupItem::new("folder", "Choose Folder…"));
            tx.popup_menu(menu, "files-upload", move |s: &mut State, picked, tx| {
                if let Some(kind) = picked
                    && *s.files.identity() == identity
                {
                    s.choose_file_upload(kind == "folder", tx);
                }
            });
        },
    );
    let download = widgets::button("files-download", "Download", false, p)
        .disabled(
            !b.can_transfer()
                || b.selected.is_empty()
                || b.selected_entries().iter().any(|entry| !entry.transferable()),
        )
        .on_press(|s: &mut State, tx: &mut Tx| s.choose_file_download(s.files.selected_entries(), tx));
    let refresh = widgets::icon_button("files-refresh", &icons::REFRESH, "Refresh folder", p)
        .disabled(!b.can_navigate())
        .on_press(|s: &mut State| s.load_files(s.files.directory().clone()));
    let actions = if compact {
        toolbar = toolbar.child(refresh);
        Some(row().gap(6.0).child(upload).child(download))
    } else {
        toolbar = toolbar.child(upload).child(download).child(refresh);
        None
    };
    toolbar = col().gap(8.0).padding(10.0).fill(p.chrome).child(toolbar).children(actions).child(
        widgets::field("files-path", &b.path, "Folder path", true, p)
            .color(p.text)
            .disabled(!b.can_navigate())
            .on_edit(|s: &mut State| &mut s.files.path)
            .on_submit(|s: &mut State, _| s.load_files(s.files.path.text.clone())),
    );

    let mut body = col().grow(1.0).min_h(0.0).w_full();
    if b.entries.is_empty() {
        let message = if b.loading {
            "Opening source folder…"
        } else if b.is_saved() {
            "This folder was empty."
        } else if b.error.is_some() || b.identity().is_none() {
            "Files unavailable"
        } else {
            "Drop files into this folder"
        };
        let mut empty = col()
            .center()
            .grow(1.0)
            .gap(8.0)
            .child(icon(&icons::FOLDER, 25.0).color(p.accent))
            .child(text(message).font(font::HEADLINE).color(p.text));
        if b.loading {
            empty = empty.child(widgets::spinner(14.0, p));
        } else if let Some(error) = &b.error {
            empty = empty
                .child(el().max_w(520.0).child(text(error.clone()).wrap().font(font::CALLOUT).color(p.text_secondary)))
                .child(
                    widgets::button("files-retry", "Try Again", false, p)
                        .on_press(|s: &mut State| s.load_files(s.files.directory().clone())),
                );
        } else if b.identity().is_none() && !b.is_saved() {
            empty = empty.child(text("Start this task to open its files.").font(font::CALLOUT).color(p.text_secondary));
        } else if b.can_transfer() {
            let hint =
                if compact { "Files are copied to this task." } else { "Files are copied to the selected task." };
            empty = empty.child(text(hint).font(font::CAPTION).color(p.text_secondary));
        }
        body = body.child(empty);
    } else {
        let palette = *p;
        let rows = col()
            .key("file-rows")
            .w_full()
            .growth(rune::GrowthSpec::default())
            .virtual_rows(
                b.entries.len(),
                32.0,
                |s: &State, i| format!("file-{}", s.files.entries[i].path).into(),
                move |s: &State, i| file_row(s, &s.files.entries[i], &palette),
            )
            .virtual_rows_version(b.rows_revision());
        body = body
            .child(
                row()
                    .h(26.0)
                    .px(12.0)
                    .center_y()
                    .fill(p.chrome)
                    .child(text("Name").grow(1.0).font(font::CAPTION_SEMIBOLD).color(p.text_secondary))
                    .child(text("Size").w(90.0).font(font::CAPTION_SEMIBOLD).color(p.text_secondary)),
            )
            .child(widgets::hairline_h(p))
            .child(col().key("files-scroll").scroll(ScrollSpec::default()).grow(1.0).min_h(0.0).child(rows));
    }
    if b.can_transfer() {
        body =
            body.on_drop_files(|s: &mut State, paths, _| s.upload_files(paths.to_vec(), s.files.directory().clone()));
    }

    let mut view = col()
        .key("files-pane")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .fill(p.canvas)
        .child(toolbar)
        .child(widgets::hairline_h(p))
        .child(body)
        .child(widgets::hairline_h(p));
    if let Some(transfer) = &b.transfer {
        view = view.child(
            row()
                .gap(8.0)
                .padding(10.0)
                .center_y()
                .fill(p.surface)
                .child(widgets::spinner(14.0, p))
                .child(text(format!("{transfer}  {}", size(b.progress))).font(font::CAPTION).color(p.text).grow(1.0))
                .child(
                    widgets::button("cancel-file-transfer", "Cancel", false, p).on_press(State::cancel_file_transfer),
                ),
        );
    }
    if !b.entries.is_empty()
        && let Some(error) = &b.error
    {
        view = view.child(text(error.clone()).wrap_anywhere().padding(10.0).font(font::CAPTION).color(p.warning));
    }
    let count = if b.selected.is_empty() {
        if b.entries.len() == 1 { "1 item".into() } else { format!("{} items", b.entries.len()) }
    } else {
        format!("{} selected", b.selected.len())
    };
    view.child(
        row()
            .h(30.0)
            .px(12.0)
            .gap(10.0)
            .center_y()
            .fill(p.chrome)
            .child(text(count).font(font::CAPTION).color(p.text_secondary))
            .child(el().grow(1.0))
            .child(
                text(b.receipt.clone().unwrap_or_else(|| {
                    if b.is_saved() {
                        "Saved file listing · Read only".into()
                    } else if !b.can_transfer() {
                        String::new()
                    } else if native_drag() {
                        "Drag in to upload · Drag out to save".into()
                    } else {
                        "Drag in to upload".into()
                    }
                }))
                .font(font::CAPTION)
                .color(p.text_secondary)
                .truncate(),
            ),
    )
}

fn file_row(s: &State, entry: &Entry, p: &Palette) -> El {
    let active = s.files.selected.contains(&entry.path);
    let directory = entry.directory();
    let entry = std::rc::Rc::new(entry.clone());
    let click = entry.clone();
    let key_preview = entry.clone();
    let menu = entry.clone();
    let drag = entry.clone();
    let draggable = native_drag() && s.files.can_transfer() && entry.transferable();
    let mut name = col()
        .min_w(0.0)
        .grow(1.0)
        .instant_changes()
        .child(text(entry.name.clone()).font(font::CALLOUT).color(p.text).truncate());
    let label = |value: String| text(value).font(font::CAPTION).color(p.text_secondary).truncate();
    let status = match s.files.drag.status(&entry.path) {
        Some(DragStatus::Downloading(0)) => Some(label("Downloading… drag when ready".into())),
        Some(DragStatus::Downloading(bytes)) => Some(label(format!("Downloading… drag when ready · {}", size(bytes)))),
        Some(DragStatus::Ready) => Some(label("Ready to drag".into())),
        Some(DragStatus::Failed(error)) => Some(label("Can’t drag · use Download…".into()).help(error)),
        None => None,
    };
    if let Some(status) = status {
        name = name.child(status);
    }
    let mut element = row()
        .h(32.0)
        .px(12.0)
        .center_y()
        .gap(8.0)
        .fill(if active { p.selection } else { rune::Color::TRANSPARENT })
        .hover_fill(p.hover)
        .role("row")
        .checked(active)
        .focusable(!s.files.is_saved())
        .disabled(s.files.is_saved())
        .label(entry.name.clone())
        .on_press(move |s: &mut State, tx: &mut Tx| {
            let mods = tx.mods();
            s.select_file_row(&click.path, mods.primary() || mods.shift, draggable, tx.clock());
            if let Some(at) = s.file_drag_wake() {
                tx.wake_at(at);
            }
        })
        .on_key_preview(move |s: &mut State, ev, tx| {
            if !directory
                && matches!(&ev.key, rune::Key::Text(value) if value == " ")
                && ev.mods == rune::Mods::default()
            {
                if !tx.key_repeat() {
                    super::file_preview::open(s, &key_preview.path, tx);
                }
                return true;
            }
            false
        })
        .on_secondary_press(move |s: &mut State, press, tx| open_row_menu(s, &menu, press, tx))
        .on_drag_end({
            let end = drag.clone();
            move |s: &mut State, outcome, tx| {
                s.finish_file_drag(&end.path, outcome, tx.clock());
                if let Some(at) = s.file_drag_wake() {
                    tx.wake_at(at);
                }
            }
        })
        .child(icon(if directory { &icons::FOLDER } else { &icons::FILE }, 14.0).color(if directory {
            p.accent
        } else {
            p.text_secondary
        }))
        .child(name)
        .child(
            text(if directory { "—".into() } else { size(entry.size) })
                .w(90.0)
                .font(font::CAPTION)
                .color(p.text_secondary),
        );
    if draggable {
        let hover = drag.clone();
        element = element
            .press_on_down()
            .on_hover_change(move |s: &mut State, inside, tx| {
                s.hover_file_drag(&hover.path, inside, tx.clock());
                if let Some(at) = s.file_drag_wake() {
                    tx.wake_at(at);
                }
            })
            .drag_out(move |s: &State| s.file_drag_item(&drag.path));
    }
    if directory {
        let enter = entry.clone();
        element = element.on_double_press(move |s: &mut State| s.load_files(enter.path.clone()));
        if s.files.can_transfer() {
            element = element
                .on_drop_files(move |s: &mut State, paths, _| s.upload_files(paths.to_vec(), entry.path.clone()));
        }
    } else {
        element =
            element.on_double_press(move |s: &mut State, tx: &mut Tx| super::file_preview::open(s, &entry.path, tx));
    }
    element
}

fn open_row_menu(s: &State, entry: &Entry, at: impl Into<PopupAnchor>, tx: &mut Tx) {
    let identity = s.files.identity().clone();
    let selected =
        if s.files.selected.contains(&entry.path) { s.files.selected_entries() } else { vec![entry.clone()] };
    let enabled = s.files.can_transfer() && selected.iter().all(Entry::transferable);
    let path = entry.path.clone();
    let mut menu = PopupMenu::new();
    if !entry.directory() {
        menu = menu.item(PopupItem::new("preview", "Preview").enabled(s.files.can_transfer()));
    }
    let menu =
        menu.item(PopupItem::new("download", "Download…").enabled(enabled)).item(PopupItem::new("copy", "Copy Path"));
    tx.popup_menu(menu, at, move |s: &mut State, picked, tx| {
        if *s.files.identity() != identity {
            return;
        }
        match picked {
            Some("preview") => super::file_preview::open(s, &path, tx),
            Some("download") => s.choose_file_download(selected.clone(), tx),
            Some("copy") => tx.copy(path.clone()),
            _ => {}
        }
    });
}

pub fn conflict(conflict: &Conflict, p: &Palette) -> El {
    let cancel = |s: &mut State| s.resolve_file_conflict(Choice::Cancel);
    let content = col().gap(12.0)
        .child(text(conflict.directory.clone()).font(font::MONO).color(p.text_secondary).selectable(true))
        .child(text("Replace matching files or skip existing names. Folders merge their contents; files copied before a cancellation remain in the task.")
            .wrap().font(font::CALLOUT).color(p.text));
    let footer = row()
        .gap(8.0)
        .child(widgets::button("conflict-cancel", "Cancel", false, p).on_press(cancel))
        .child(el().grow(1.0))
        .child(
            widgets::button("conflict-skip", "Skip Existing", true, p)
                .default_button()
                .on_press(|s: &mut State| s.resolve_file_conflict(Choice::Skip)),
        )
        .child(
            widgets::button(
                "conflict-replace",
                "Replace",
                false,
                &Palette { text: p.danger, border: p.danger.alpha(0.6), hover: p.danger.alpha(0.12), ..*p },
            )
            .on_press(|s: &mut State| s.resolve_file_conflict(Choice::Replace)),
        );
    let subtitle = format!("{} matching names in the destination", conflict.count());
    widgets::sheet(
        "file-conflict",
        490.0,
        widgets::confirmation("Files already exist", &icons::FILE, Some(&subtitle), content, footer, p),
        p,
        cancel,
    )
}

fn native_drag() -> bool {
    !cfg!(target_os = "linux") || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

pub(super) fn size(bytes: u64) -> String {
    match bytes {
        0..=999 => format!("{bytes} B"),
        1000..=999_999 => format!("{:.1} KB", bytes as f64 / 1e3),
        1_000_000..=999_999_999 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}
