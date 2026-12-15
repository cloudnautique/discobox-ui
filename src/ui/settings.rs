//! The Settings window's view (UX-SPEC §1.1, §2.17, §3.4, §4), with discobox-ui's copy.

use super::widgets::{button, field, sheet, switch};
use crate::prefs::Prefs;
use crate::settings::{Editor, Kind, Settings, Tab};
use crate::theme::{Palette, font};
use rune::{Cursor, Cx, El, PopupItem, PopupMenu, ScrollSpec, Tx, col, edit_access, el, row, text};

mod credentials;
pub mod harness;

const MAC: bool = cfg!(target_os = "macos");

pub fn view(w: &Settings, cx: &mut Cx<Settings>) -> El {
    let p = Palette::new(w.prefs.app_appearance.is_dark(cx.system_dark()));
    let body = scripted_page(w, &p);
    let mut root = col()
        .key("settings")
        .w_full()
        .h_full()
        .fill(p.surface)
        .child(scripted_tabs(w, &p))
        .child(col().key("settings-body").grow(1.0).min_h(0.0).w_full().child(body));
    if let Some(e) = &w.editor {
        let room = cx.window_size().1;
        root = root
            .child(sheet("connection-editor", 480.0, editor(w, e, room, &p), &p, |w: &mut Settings| w.editor = None));
    }
    if let Some(i) = w.removing {
        root = root.child(sheet("remove-connection", 380.0, remove_dialog(w, i, &p), &p, |w: &mut Settings| {
            w.removing = None
        }));
    }

    if let Some(editor) = &w.credentials.editor {
        root = root.child(credentials::modal(w, editor, &p));
    }
    super::widgets::with_popup(root, &w.popup, p.dark, |w: &mut Settings| &mut w.popup)
}

/// The toolbar of tabs, drawn by `psycho/settings/tabs.tsx`. The script mounts under its own
/// key, so the bar keeps its name here, and the window drag is Rust's.
fn scripted_tabs(w: &Settings, p: &Palette) -> El {
    let model = super::psycho::settings::tabs_model(w);
    w.psycho.render_in::<Settings, _>("settingsTabs", &model, p).key("settings-tabs").window_drag()
}

/// Appearance, Notifications and Diagnostics, drawn by `psycho/settings/pages.tsx`.
fn scripted_page(w: &Settings, p: &Palette) -> El {
    let Some(model) = super::psycho::settings::model(w) else { return el() };
    let page = super::psycho::with_slots(fields(w, p), || w.psycho.render_in::<Settings, _>("settingsPage", &model, p));
    // The script mounts under its own key, so the form keeps its name here.
    match w.tab {
        Tab::Keybindings | Tab::Connections => page,
        _ => page.key("settings-form"),
    }
}

/// The text fields the scripted page places by name (`slot`), bound to the window's drafts.
fn fields(w: &Settings, p: &Palette) -> Vec<(String, El)> {
    if w.tab == Tab::Credentials && w.catalog_project().is_some() {
        let search = field("credential-search", &w.catalog.search, "Search credentials", false, p)
            .w_full()
            .on_edit(edit_access(|w: &mut Settings| &mut w.catalog.search));
        let mut out = vec![("credential-search".into(), search)];
        if w.github.card() && w.github.setup() == crate::features::github::accounts::Setup::Start {
            let name = field("github-app-name", &w.github_app_name, "discobox-yourname", false, p)
                .w_full()
                .on_edit(edit_access(|w: &mut Settings| &mut w.github_app_name));
            out.push(("github-app-name".into(), name));
            let owner = field("github-app-owner", &w.github_app_owner, "your own account", false, p)
                .w_full()
                .on_edit(edit_access(|w: &mut Settings| &mut w.github_app_owner));
            out.push(("github-app-owner".into(), owner));
            let url =
                field("github-existing-url", &w.github_existing_url, "https://github.com/apps/your-app", false, p)
                    .w_full()
                    .on_edit(edit_access(|w: &mut Settings| &mut w.github_existing_url));
            out.push(("github-existing-url".into(), url));
            let id = field("github-existing-id", &w.github_existing_id, "Iv23…", false, p)
                .w_full()
                .on_edit(edit_access(|w: &mut Settings| &mut w.github_existing_id));
            out.push(("github-existing-id".into(), id));
            let owner = field("github-existing-owner", &w.github_existing_owner, "organisation login", false, p)
                .w_full()
                .on_edit(edit_access(|w: &mut Settings| &mut w.github_existing_owner));
            out.push(("github-existing-owner".into(), owner));
        }
        if w.github.token_form() {
            let token = field("github-token", &w.github_token, "Paste the token", true, p)
                .w_full()
                .on_edit(edit_access(|w: &mut Settings| &mut w.github_token));
            let scope = field("github-scope", &w.github_scope, "acme or acme/web", false, p)
                .w_full()
                .on_edit(edit_access(|w: &mut Settings| &mut w.github_scope));
            out.push(("github-token".into(), token));
            out.push(("github-scope".into(), scope));
        }
        return out;
    }
    if w.tab == Tab::Connections {
        let name = field("computer-name", &w.computer_name, w.system_computer_name, false, p)
            .grow(1.0)
            .on_edit(|w: &mut Settings| &mut w.computer_name);
        return vec![("computer-name".into(), name)];
    }
    if w.tab != Tab::Keybindings {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, (a, edit)) in w.shortcut_drafts.iter().enumerate() {
        let key = format!("shortcut-{}", a.id());
        let f = field(&key, edit, "Shortcut", false, p)
            .w(180.0)
            .on_edit(edit_access(move |w: &mut Settings| &mut w.shortcut_drafts[i].1));
        out.push((key, f));
    }
    for (i, (_, edit)) in w.command_drafts.iter().enumerate() {
        let key = format!("command-{i}");
        let f = field(&key, edit, "Keys", true, p)
            .w(150.0)
            .on_edit(edit_access(move |w: &mut Settings| &mut w.command_drafts[i].1));
        out.push((key, f));
    }
    out
}

// ---- building blocks ------------------------------------------------------------------------

/// A grouped form: sections on the surface, scrolling as one.
fn form(sections: Vec<El>) -> El {
    let mut c = col().w_full().px(24.0).py(20.0).gap(18.0);
    for s in sections {
        c = c.child(s);
    }
    el().key("settings-form").w_full().grow(1.0).min_h(0.0).scroll(ScrollSpec::default()).child(c)
}

/// A titled card of rows, as `.formStyle(.grouped)` draws a Section.
fn section(title: Option<&str>, rows: Vec<El>, p: &Palette) -> El {
    let mut card = col().w_full().radius(8.0).fill(p.canvas).border(1.0, p.border);
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(row().w_full().pl(12.0).child(el().grow(1.0).h(1.0).fill(p.border)));
        }
        card = card.child(r);
    }
    let mut s = col().w_full().gap(6.0);
    if let Some(t) = title {
        s = s.child(text(t.to_string()).font(font::CALLOUT_SEMIBOLD).color(p.text_secondary).pl(4.0));
    }
    s.child(card)
}

/// One labelled row: the label on the left, its control on the right, a caption beneath.
fn line(label: &str, control: El, caption: Option<&str>, p: &Palette) -> El {
    let mut c = col()
        .px(12.0)
        .py(9.0)
        .gap(4.0)
        .child(row().w_full().gap(12.0).center_y().child(body_text(label, p).grow(1.0)).child(control));
    if let Some(t) = caption {
        c = c.child(caption_text(t, p));
    }
    c
}

/// A row that is only words: a caption inside a card.
fn note(t: &str, p: &Palette) -> El {
    col().px(12.0).py(9.0).child(caption_text(t, p))
}

fn body_text(t: &str, p: &Palette) -> El {
    text(t.to_string()).font(font::BODY).color(p.text)
}

fn caption_text(t: &str, p: &Palette) -> El {
    text(t.to_string()).font(font::CAPTION).color(p.text_secondary).wrap().w_full()
}

/// A switch bound to a preference.
fn pref_switch(key: &str, on: bool, enabled: bool, p: &Palette, set: fn(&mut Prefs, bool)) -> El {
    let s = switch(key, on, enabled, p).label(key.to_string());
    if !enabled {
        return s.disabled(true);
    }
    s.on_press(move |w: &mut Settings| w.patch(move |prefs| set(prefs, !on)))
}

/// A push button that is pressable only when `enabled`.
fn action(key: &str, title: &str, prominent: bool, enabled: bool, p: &Palette, f: fn(&mut Settings)) -> El {
    let b = button(key, title, prominent, p);
    if enabled { b.on_press(f) } else { b.disabled(true).opacity(0.45) }
}

fn link_button(key: &str, title: &str, p: &Palette) -> El {
    text(title.to_string())
        .key(key)
        .font(font::CALLOUT)
        .color(p.accent)
        .cursor(Cursor::Pointer)
        .focusable(true)
        .role("button")
        .label(title.to_string())
}

// ---- Connections ----------------------------------------------------------------------------

pub(crate) fn row_menu(w: &Settings, id: &str, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
    let Some(h) = w.hosts.iter().find(|h| h.id == id) else { return };
    let (action, enabled) = h.connection_action();
    let mut menu = PopupMenu::new().item(PopupItem::new("connect", action.title()).enabled(enabled));
    if h.live {
        menu = menu.item(PopupItem::new("disconnect", "Disconnect"));
    }
    if !h.local {
        menu = menu.item(PopupItem::new("copy", "Copy Address"));
    }
    if let Some(i) = h.saved {
        menu = menu
            .item(PopupItem::new(format!("edit:{i}"), "Edit…"))
            .separator()
            .item(PopupItem::new(format!("remove:{i}"), "Remove…"));
    }
    let (id, address) = (h.id.clone(), h.address.clone());
    tx.popup_menu(menu, at, move |w: &mut Settings, picked, tx| match picked {
        Some("connect") if enabled => w.connect(&id, action),
        Some("disconnect") => w.disconnect(&id),
        Some("copy") => tx.copy(address.clone()),
        Some(other) => {
            if let Some(i) = other.strip_prefix("edit:").and_then(|i| i.parse().ok()) {
                w.edit(Some(i));
            } else if let Some(i) = other.strip_prefix("remove:").and_then(|i| i.parse().ok()) {
                w.removing = Some(i);
            }
        }
        None => {}
    });
}

/// The room a sheet's scrolling body may take in a window `window_height` tall: what is left once
/// its pinned footer and a margin above and below are kept.
const EDITOR_FOOTER: f32 = 66.0;
const SHEET_MARGIN: f32 = 48.0;

fn editor_body_room(window_height: f32) -> f32 {
    (window_height - EDITOR_FOOTER - 2.0 * SHEET_MARGIN).max(120.0)
}

fn editor(w: &Settings, e: &Editor, window_height: f32, p: &Palette) -> El {
    let body = super::psycho::with_slots(editor_fields(e, p), || {
        w.psycho.render_in::<Settings, _>("settingsSheet", &super::psycho::settings::editor_sheet(e), p)
    });
    // The body scrolls when the window is short; Cancel, Test Connection and Save stay in view.
    // A column, not a stack (`el()`): a stack's scroll never moves.
    let body = col()
        .key("connection-editor-body")
        .w_full()
        .max_h(editor_body_room(window_height))
        .scroll(ScrollSpec::default())
        .child(body);
    col().w_full().child(body).child(editor_footer(e, p))
}

/// The editor's text fields, which the script places by name (`slot`).
fn editor_fields(e: &Editor, p: &Palette) -> Vec<(String, El)> {
    let address_label = if e.kind == Kind::Socket { "Socket address" } else { "Server address" };
    let address = rune::text_input(&e.address, font::MONO)
        .key("connection-address")
        .color(p.text)
        .placeholder(e.kind.placeholder(), p.text_tertiary)
        .caret(p.accent, p.accent.alpha(0.3))
        .w_full()
        .h(64.0)
        .padding(7.0)
        .radius(6.0)
        .fill(p.canvas)
        .border(1.0, if e.address.focused { p.accent } else { p.border })
        .label(address_label)
        .on_edit(|w: &mut Settings| &mut w.editor.as_mut().expect("editor open").address);
    let name = field("connection-name", &e.name, "Studio", false, p)
        .w(260.0)
        .autofocus()
        .on_edit(|w: &mut Settings| &mut w.editor.as_mut().expect("editor open").name);
    let relays = field("relay-urls", &e.relays, "Optional, comma-separated", false, p)
        .grow(1.0)
        .on_edit(|w: &mut Settings| &mut w.editor.as_mut().expect("editor open").relays);
    let relays = if e.direct_only { relays.disabled(true) } else { relays };
    vec![("connection-name".into(), name), ("connection-address".into(), address), ("relay-urls".into(), relays)]
}

/// Cancel, Test Connection and Save, the default button.
fn editor_footer(e: &Editor, p: &Palette) -> El {
    let ready = !e.fields_empty();
    let mut footer = row()
        .w_full()
        .px(20.0)
        .py(14.0)
        .gap(8.0)
        .center_y()
        .child(button("connection-cancel", "Cancel", false, p).on_press(|w: &mut Settings| w.editor = None))
        .child(el().grow(1.0));
    if e.testing() {
        footer = footer.child(text("Testing…").font(font::CAPTION).color(p.text_secondary));
    }
    footer
        .child(action(
            "connection-test",
            "Test Connection",
            false,
            ready && !e.testing() && !e.loading_identity,
            p,
            Settings::test,
        ))
        .child(action("connection-save", "Save", true, ready, p, Settings::save_editor).default_button())
}

fn remove_dialog(w: &Settings, i: usize, p: &Palette) -> El {
    let words = w.psycho.render_in::<Settings, _>("settingsSheet", &super::psycho::settings::remove_sheet(w, i), p);
    col().w_full().padding(20.0).gap(10.0).child(words).child(remove_buttons(p))
}

/// Cancel, and Remove: the default button, which removes the saved address.
fn remove_buttons(p: &Palette) -> El {
    row()
        .w_full()
        .pt(8.0)
        .gap(8.0)
        .child(el().grow(1.0))
        .child(button("remove-cancel", "Cancel", false, p).on_press(|w: &mut Settings| w.removing = None))
        .child(
            row()
                .key("remove-confirm")
                .h(24.0)
                .px(10.0)
                .center_y()
                .radius(6.0)
                .fill(p.danger)
                .cursor(Cursor::Pointer)
                .focusable(true)
                .role("button")
                .label("Remove")
                .default_button()
                .on_press(Settings::confirm_remove)
                .child(text("Remove").font(font::CALLOUT_MEDIUM).color(rune::Color::WHITE)),
        )
}

#[cfg(test)]
mod sheet_tests {
    use super::editor_body_room;

    #[test]
    fn a_short_window_leaves_the_sheet_body_less_room_and_never_less_than_a_little() {
        // 680 pt tall (Settings' default): body + 66 footer + 48 margins above and below fit.
        assert!(editor_body_room(680.0) + 66.0 + 96.0 <= 680.0 + 0.01);
        assert!(editor_body_room(400.0) < editor_body_room(680.0));
        assert_eq!(editor_body_room(50.0), 120.0);
    }
}
