//! Editor picker, launch confirmations, and box-link entry.

use super::icons;
use super::widgets::{button, confirmation, field, sheet, spinner};
use crate::app::{BoxRef, State};
use crate::editor::Editor;
use crate::features::box_editor::{Intent, Stage};
use crate::theme::{Palette, font};
use rune::{El, FileDialogOptions, PopupItem, PopupMenu, ScrollSpec, TextEdit, Tx, el, row, text};

/// The editor menu's items for a box: open, or start and open, in each editor, then locate one.
/// The header's picker and the box menu's *Open in Editor* are both this.
pub fn items(s: &State, target: &BoxRef) -> PopupMenu {
    let running = s.host(&target.host).and_then(|h| h.find(&target.id)).is_some_and(|b| b.is_running());
    let editors = if s.editor.looking_for_editors() { &Editor::ALL[..] } else { s.editor.installed.as_slice() };
    // The last one used comes first, for a header with no room for its name.
    let last = s.editor.preferred(s.prefs.last_box_editor.as_deref());
    let editors = last.iter().chain(editors.iter().filter(|e| Some(**e) != last)).collect::<Vec<_>>();
    let mut menu = PopupMenu::new();
    for editor in &editors {
        let title = if running { editor.name().into() } else { format!("Start & Open in {}…", editor.name()) };
        menu = menu.item(PopupItem::new(format!("editor-{}", editor.id()), title));
    }
    if editors.is_empty() {
        menu = menu.item(PopupItem::new("no-editors", "No supported editor found").enabled(false));
    }
    let locate = Editor::ALL.into_iter().fold(PopupMenu::new(), |menu, editor| {
        menu.item(PopupItem::new(format!("locate-{}", editor.id()), editor.name()))
    });
    menu.separator().submenu("Locate Editor…", locate)
}

/// Runs a pick from [`items`]; false when `id` isn't one of its.
pub fn pick(s: &mut State, target: &BoxRef, id: &str, tx: &mut Tx) -> bool {
    let named = |prefix| id.strip_prefix(prefix).and_then(|id| Editor::ALL.into_iter().find(|e| e.id() == id));
    if let Some(editor) = named("editor-") {
        choose(s, tx, target.clone(), editor);
    } else if let Some(editor) = named("locate-") {
        locate_editor(tx, editor);
    } else {
        return false;
    }
    true
}

/// The header's editor menu, for the box it shows.
pub fn menu(s: &State, target: BoxRef, tx: &mut Tx) {
    tx.popup_menu(items(s, &target), "editor-picker", move |s: &mut State, picked, tx| {
        if let Some(id) = picked {
            pick(s, &target, id, tx);
        }
    });
}

fn locate_editor(tx: &mut Tx, editor: Editor) {
    tx.open_file(
        FileDialogOptions { title: format!("Locate {}…", editor.name()), ..Default::default() },
        move |s: &mut State, picked, _| match picked {
            Ok(Some(path)) if editor.locate(path.clone()).is_some() => {
                s.prefs.editor_apps.insert(editor.id().into(), path.to_string_lossy().into_owned());
                s.prefs_changed();
            }
            Ok(Some(_)) => {
                s.notice = Some((
                    "Choose the Visual Studio Code or Zed application with its command-line launcher.".into(),
                    true,
                ))
            }
            Ok(None) => {}
            Err(e) => s.notice = Some((e.to_string(), true)),
        },
    );
}

/// Opens `target` in `editor`, asking what it needs first (the CLI, SSH, or to start the box).
pub fn choose(s: &mut State, tx: &mut Tx, target: BoxRef, editor: Editor) {
    s.begin_editor(target, editor);
    if s.editor.intent.as_ref().is_some_and(|i| matches!(i.stage, Stage::Locate)) {
        locate_cli(tx);
    }
}

fn locate_cli(tx: &mut Tx) {
    tx.open_file(
        FileDialogOptions { title: "Locate the installed discobox CLI…".into(), ..Default::default() },
        |s: &mut State, picked, _| match picked {
            Ok(Some(path)) => s.editor_located_cli(path),
            Ok(None) => s.dismiss_editor(),
            Err(e) => {
                if let Some(i) = &mut s.editor.intent {
                    i.stage = Stage::Error(e.to_string());
                }
            }
        },
    );
}

fn copy(message: &str, p: &Palette) -> El {
    text(message.to_string()).font(font::CALLOUT).color(p.text_secondary).wrap()
}

fn cli_detail(detail: &str, p: &Palette) -> El {
    el().w_full().max_h(200.0).scroll(ScrollSpec::default()).child(copy(detail, p).w_full().min_w(0.0).selectable(true))
}

pub fn launch_dialog(i: &Intent, p: &Palette) -> El {
    let bind = i.bind();
    let cancel = button("editor-cancel", "Cancel", false, p).on_press(|s: &mut State| s.dismiss_editor());
    let (title, body, footer) = match &i.stage {
        Stage::Locate => (
            "Locate the installed discobox CLI…".into(),
            copy("Locate the installed discobox CLI that provides the VS Code and Zed tools.", p),
            row().w_full().gap(8.0).child(cancel).child(el().grow(1.0)).child(
                button("editor-use-cli", "Use CLI", true, p).on_press(|_: &mut State, tx: &mut Tx| locate_cli(tx)),
            ),
        ),
        Stage::InvalidCli => (
            "Choose the discobox executable".into(),
            copy("Install the Discobox CLI or locate its executable and try again.", p),
            row().w_full().child(el().grow(1.0)).child(
                button("editor-error-ok", "OK", true, p).default_button().on_press(|s: &mut State| s.dismiss_editor()),
            ),
        ),
        Stage::Ssh => (
            "Use Discobox SSH aliases for editors".into(),
            copy(
                "Run discobox admin ssh-config enable to add managed Include lines to your SSH configuration and refresh configured servers. If your SSH aliases already work, continue with your existing configuration.",
                p,
            ),
            row()
                .w_full()
                .gap(8.0)
                .child(cancel)
                .child(el().grow(1.0))
                .child(
                    button("copy-ssh-setup", "Copy Setup Command", false, p)
                        .on_press(|_: &mut State, tx: &mut Tx| tx.copy("discobox admin ssh-config enable")),
                )
                .child(
                    button(&format!("editor-ssh-ready{bind}"), "Already Configured", true, p)
                        .default_button()
                        .on_press(move |s: &mut State| s.editor_ssh_ready(&bind)),
                ),
        ),
        Stage::Start => (
            format!("Start “{}”?", i.title),
            copy(&format!("Start this task on {} and open its workspace in {}.", i.computer, i.editor.name()), p),
            row().w_full().gap(8.0).child(cancel).child(el().grow(1.0)).child(
                button(&format!("editor-start-open{bind}"), &format!("Start & Open in {}", i.editor.name()), true, p)
                    .default_button()
                    .on_press(move |s: &mut State| s.editor_start_and_open(&bind)),
            ),
        ),
        Stage::Running => (
            format!("Opening “{}” in {}…", i.title, i.editor.name()),
            row().gap(10.0).center_y().child(spinner(14.0, p)).child(copy(&i.computer, p)),
            el(),
        ),
        Stage::Error(error) => (
            format!("Couldn’t open “{}” in {}", i.title, i.editor.name()),
            cli_detail(error, p),
            row().w_full().child(el().grow(1.0)).child(
                button("editor-error-ok", "OK", true, p).default_button().on_press(|s: &mut State| s.dismiss_editor()),
            ),
        ),
        Stage::Enroll { command, detail } => {
            let command = command.clone();
            (
                format!("Authorize the Discobox CLI on {}", i.computer),
                rune::col()
                    .gap(12.0)
                    .child(copy(
                        &format!(
                            "The editor connects using this computer’s CLI identity. Run the enrollment command on {}, then open “{}” again.",
                            i.computer, i.title
                        ),
                        p,
                    ))
                    .child(cli_detail(detail, p)),
                row().w_full().gap(8.0).child(cancel).child(el().grow(1.0)).child(
                    button("copy-editor-enrollment", "Copy Enrollment Command", true, p).on_press(
                        move |s: &mut State, tx: &mut Tx| {
                            tx.copy(command.clone());
                            s.dismiss_editor();
                        },
                    ),
                ),
            )
        }
    };
    sheet(
        "editor-dialog",
        560.0,
        confirmation(&title, &icons::TERMINAL, Some(&i.computer), body, footer, p),
        p,
        |s: &mut State| s.dismiss_editor(),
    )
}

pub fn link_dialog(s: &State, p: &Palette) -> El {
    if let Some(error) = &s.editor.link_error {
        return sheet(
            "box-link-error",
            480.0,
            confirmation(
                "Couldn’t open task link",
                &icons::ALERT,
                None,
                copy(error, p),
                row().w_full().child(el().grow(1.0)).child(
                    button("box-link-ok", "OK", true, p)
                        .default_button()
                        .on_press(|s: &mut State| s.editor.link_error = None),
                ),
                p,
            ),
            p,
            |s: &mut State| s.editor.link_error = None,
        );
    }
    let Some(input) = &s.editor.link_input else { return el() };
    let field = field("box-link-field", input, "discobox:///sbx_…", false, p)
        .color(p.text)
        .autofocus()
        .on_edit(|s: &mut State| s.editor.link_input.as_mut().expect("link dialog open"))
        .on_submit(|s: &mut State, _| submit_link(s));
    let footer = row()
        .w_full()
        .gap(8.0)
        .child(button("box-link-cancel", "Cancel", false, p).on_press(|s: &mut State| s.editor.link_input = None))
        .child(el().grow(1.0))
        .child(
            button("box-link-open", "Open Task", true, p)
                .default_button()
                .disabled(input.text.trim().is_empty())
                .on_press(submit_link),
        );
    sheet(
        "box-link-input",
        480.0,
        confirmation("Open Task Link", &icons::PACKAGE, None, field, footer, p),
        p,
        |s: &mut State| s.editor.link_input = None,
    )
}

pub fn open_link_entry(s: &mut State) {
    s.editor.link_error = None;
    s.editor.link_input = Some(TextEdit::new(""));
}

fn submit_link(s: &mut State) {
    if let Some(input) = s.editor.link_input.take() {
        s.receive_box_link(input.text.trim());
    }
}
