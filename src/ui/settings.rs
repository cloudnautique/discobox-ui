//! The Settings window's view (UX-SPEC §1.1, §2.17, §3.4, §4), with discobox-ui's copy.

use super::icons;
use super::widgets::{button, field, hairline_h, menu_button, segmented, sheet, switch};
use crate::prefs::Prefs;
use crate::settings::{Editor, Kind, RowStatus, Settings, Tab, enrollment_command};
use crate::theme::{Appearance, Palette, font};
use rune::{Cursor, Cx, El, PopupItem, PopupMenu, ScrollSpec, Tx, col, edit_access, el, icon, row, text};

mod catalog;
mod credentials;
pub mod harness;

const MAC: bool = cfg!(target_os = "macos");

pub fn view(w: &Settings, cx: &mut Cx<Settings>) -> El {
    let p = Palette::new(w.prefs.app_appearance.is_dark(cx.system_dark()));
    let body = match w.tab {
        Tab::Appearance | Tab::Notifications | Tab::Diagnostics => scripted_page(w, &p),
        Tab::Connections => connections(w, &p),
        Tab::Keybindings => keybindings(w, &p),
        Tab::Harnesses | Tab::Credentials => form(catalog::view(w, &p)),
    };
    let mut root = col()
        .key("settings")
        .w_full()
        .h_full()
        .fill(p.surface)
        .child(tabs(w, &p))
        .child(col().key("settings-body").grow(1.0).min_h(0.0).w_full().child(body));
    if let Some(e) = &w.editor {
        root = root.child(sheet("connection-editor", 480.0, editor(w, e, &p), &p, |w: &mut Settings| w.editor = None));
    }
    if let Some(i) = w.removing {
        root = root.child(sheet("remove-connection", 380.0, remove_dialog(w, i, &p), &p, |w: &mut Settings| {
            w.removing = None
        }));
    }

    if let Some(editor) = &w.credentials.editor {
        root = root.child(credentials::modal(editor, &p));
    }
    super::widgets::with_popup(root, &w.popup, p.dark, |w: &mut Settings| &mut w.popup)
}

/// Appearance, Notifications and Diagnostics, drawn by `psycho/settings/pages.tsx`.
fn scripted_page(w: &Settings, p: &Palette) -> El {
    #[cfg(test)]
    if super::parity::rust_oracle() {
        return match w.tab {
            Tab::Appearance => form(appearance(w, p)),
            Tab::Notifications => form(notifications(w, p)),
            _ => form(diagnostics(w, p)),
        };
    }
    match super::psycho::settings::model(w) {
        // The script mounts under its own key, so the form keeps its name here.
        Some(model) => w.psycho.render_in::<Settings, _>("settingsPage", &model, p).key("settings-form"),
        None => el(),
    }
}

// ---- building blocks ------------------------------------------------------------------------

fn tab_icon(tab: Tab) -> &'static rune::Icon {
    match tab {
        Tab::Appearance => &icons::PALETTE,
        Tab::Notifications => &icons::BELL,
        Tab::Connections => &icons::NETWORK,
        Tab::Diagnostics => &icons::ACTIVITY,
        Tab::Keybindings => &icons::KEYBOARD,
        Tab::Harnesses => &icons::TERMINAL,
        Tab::Credentials => &icons::KEY,
    }
}

/// The toolbar of tabs, as a macOS Settings window draws its TabView.
fn tabs(w: &Settings, p: &Palette) -> El {
    let mut bar = row()
        .key("settings-tabs")
        .w_full()
        .h(58.0)
        .gap(2.0)
        .center()
        .fill(p.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .window_drag()
        .role("tablist");
    for tab in Tab::ALL {
        let on = w.tab == tab;
        let color = if on { p.accent } else { p.text_secondary };
        let mut t = col()
            .key(format!("tab-{}", tab.title().to_lowercase()))
            .w(76.0)
            .h(48.0)
            .gap(3.0)
            .center()
            .radius(6.0)
            .cursor(Cursor::Pointer)
            .role("tab")
            .checked(on)
            .focusable(true)
            .label(tab.title())
            .on_press(move |w: &mut Settings| w.set_tab(tab))
            .child(icon(tab_icon(tab), 18.0).color(color))
            .child(text(tab.title()).font(font::CAPTION).color(if on { p.text } else { p.text_secondary }));
        t = if on { t.fill(p.hover) } else { t.hover_fill(p.hover) };
        bar = bar.child(t);
    }
    bar
}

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

// ---- Appearance -----------------------------------------------------------------------------

fn appearance(w: &Settings, p: &Palette) -> Vec<El> {
    let options: Vec<(Appearance, &str)> = Appearance::ALL.iter().map(|a| (*a, a.title())).collect();
    let theme = segmented("appearance-theme", &options, w.prefs.app_appearance, p, |w: &mut Settings, a| {
        w.patch(move |prefs| prefs.app_appearance = a)
    })
    .w(220.0);
    let follows = if MAC {
        "System follows your Mac’s appearance. Applies to app windows and dialogs; terminal palettes stay independent."
    } else {
        "System follows your computer’s appearance. Applies to app windows and dialogs; terminal palettes stay independent."
    };
    let rail = w.prefs.inspector_compact_rail;
    let rail_menu = menu_button("inspector-collapsed", if rail { "Show compact rail" } else { "Hide completely" }, p)
        .on_press_tx(move |_: &mut Settings, tx: &mut Tx| {
            let menu = PopupMenu::new()
                .item(PopupItem::new("rail", "Show compact rail").checked(rail))
                .item(PopupItem::new("hidden", "Hide completely").checked(!rail));
            tx.popup_menu(menu, "inspector-collapsed", |w: &mut Settings, picked, _| {
                if let Some(id) = picked {
                    let on = id == "rail";
                    w.patch(move |prefs| prefs.inspector_compact_rail = on);
                }
            });
        });
    vec![
        section(Some("Appearance"), vec![line("Theme", theme, Some(follows), p)], p),
        section(
            Some("Terminals"),
            vec![line(
                "Confirm before closing a shell",
                pref_switch("confirm-shell-close", w.prefs.confirm_shell_close, true, p, |prefs, v| {
                    prefs.confirm_shell_close = v
                }),
                Some(
                    "Closing a shell ends its running process. Additional agent terminals always require confirmation.",
                ),
                p,
            )],
            p,
        ),
        section(
            Some("Inspector"),
            vec![line(
                "When inspector is collapsed",
                rail_menu,
                Some(
                    "The compact rail keeps the selected box’s services one click away. Change Toggle Inspector in Keybindings to customize its shortcut.",
                ),
                p,
            )],
            p,
        ),
    ]
}

// ---- Notifications --------------------------------------------------------------------------

fn notifications(w: &Settings, p: &Palette) -> Vec<El> {
    let test = match &w.notification_test {
        Some(Ok(())) => Some("Test notification sent.".to_string()),
        Some(Err(error)) => Some(format!("Couldn’t send the test notification: {error}")),
        None => None,
    };
    vec![
        section(
            Some("Approvals"),
            vec![line(
                "Approval notifications",
                pref_switch("approval-notifications", w.prefs.approval_notifications_enabled, true, p, |prefs, v| {
                    prefs.approval_notifications_enabled = v
                }),
                Some("Get alerts from all connected computers."),
                p,
            )],
            p,
        ),
        section(
            Some("Boxes"),
            vec![line(
                "Boxes that need you",
                pref_switch(
                    "box-attention-notifications",
                    w.prefs.box_attention_notifications_enabled,
                    true,
                    p,
                    |prefs, v| prefs.box_attention_notifications_enabled = v,
                ),
                None,
                p,
            )],
            p,
        ),
        section(
            None,
            vec![line(
                "System notifications",
                button("test-notification", "Test Notification", false, p)
                    .disabled(w.testing_notifications)
                    .on_press(Settings::test_notification),
                test.as_deref(),
                p,
            )],
            p,
        ),
    ]
}

// ---- Diagnostics ----------------------------------------------------------------------------

fn diagnostics(w: &Settings, p: &Palette) -> Vec<El> {
    let policy = w.prefs.discobox_refresh_policy;
    let paused = policy.manual || w.launch_guest_reads_disabled;
    let primary = crate::keys::display(crate::keys::REFRESH_SHORTCUT);
    let manual_note = format!(
        "Manual mode pauses scheduled reads, including approval checks. Box events continue to arrive. Use {primary} to refresh the workspace and open the approval inbox to check requests."
    );
    let mut recovery = vec![line(
        "Pause automatic terminal reconnect after relaunch",
        pref_switch("pause-recovery", w.prefs.disable_terminal_recovery, true, p, |prefs, v| {
            prefs.disable_terminal_recovery = v
        }),
        Some(if w.launch_recovery_disabled {
            "Automatic terminal reconnect is paused for this launch."
        } else {
            "Automatic terminal reconnect is enabled for this launch."
        }),
        p,
    )];
    if w.launch_guest_reads_disabled {
        recovery.push(note(
            "The launch override pauses guest detail reads, usage collection and terminal recovery until relaunch.",
            p,
        ));
        if w.prefs.disable_automatic_guest_reads {
            recovery.push(
                col().px(12.0).py(9.0).child(
                    button("clear-launch-override", "Clear launch override for next launch", false, p)
                        .on_press(|w: &mut Settings| w.patch(|prefs| prefs.disable_automatic_guest_reads = false)),
                ),
            );
        }
    }
    let mut reads = w
        .hosts
        .iter()
        .map(|host| {
            let count = host.reads;
            line(
                &host.name,
                text(format!(
                    "{} in flight · {} finished · {} cancelled",
                    count.in_flight, count.finished, count.cancelled
                ))
                .font(font::CAPTION)
                .color(p.text_secondary),
                None,
                p,
            )
        })
        .collect::<Vec<_>>();
    reads.push(note(
        "Counts cover this app’s scheduled read helpers. Explicit actions and live streams have separate lifetimes.",
        p,
    ));
    let mut sections = vec![
        section(
            Some("Automatic refresh"),
            vec![
                line(
                    "Manual refresh for polled data",
                    pref_switch("manual-refresh", policy.manual, true, p, |prefs, v| {
                        prefs.discobox_refresh_policy.manual = v
                    }),
                    Some(&manual_note),
                    p,
                ),
                line(
                    "Pause terminal and service inventory reads",
                    pref_switch("pause-details", paused || policy.pause_details, !paused, p, |prefs, v| {
                        prefs.discobox_refresh_policy.pause_details = v
                    }),
                    None,
                    p,
                ),
                line(
                    "Pause harness usage reads",
                    pref_switch("pause-usage", paused || policy.pause_usage, !paused, p, |prefs, v| {
                        prefs.discobox_refresh_policy.pause_usage = v
                    }),
                    None,
                    p,
                ),
            ],
            p,
        ),
        section(Some("Terminal recovery"), recovery, p),
        section(Some("Scheduled companion reads this session"), reads, p),
    ];
    if w.legacy_identity_used {
        sections.push(section(
            Some("Iroh identity"),
            vec![note("This session used the existing CLI identity because the OS secure store was unavailable.", p)],
            p,
        ));
    }
    sections.push(row().child(
        button("restore-refresh", "Restore normal refresh", false, p).on_press(Settings::restore_normal_refresh),
    ));
    sections
}

// ---- Keybindings ----------------------------------------------------------------------------

fn keybindings(w: &Settings, p: &Palette) -> El {
    let shortcut_errors = w.shortcut_errors();
    let command_errors = w.command_errors();
    let mut shortcuts = Vec::new();
    for (i, (a, edit)) in w.shortcut_drafts.iter().enumerate() {
        shortcuts.push(binding_line(
            a.title(),
            field(&format!("shortcut-{}", a.id()), edit, "Shortcut", false, p)
                .w(180.0)
                .on_edit(edit_access(move |w: &mut Settings| &mut w.shortcut_drafts[i].1)),
            shortcut_errors.get(a).map(String::as_str),
            p,
        ));
    }
    let modifiers = if MAC { "cmd, shift, option, ctrl" } else { "ctrl, shift, alt" };
    let example = if MAC { "cmd+n or cmd+shift+[" } else { "mod+shift+n or mod+tab" };
    shortcuts.push(note(
        &format!(
            "Use {example}. Modifiers: {modifiers}. Leave blank to disable. These shortcuts also work in search fields."
        ),
        p,
    ));

    let leader = w.leader;
    let leader_menu = menu_button("leader", &format!("Control–{}", leader.to_ascii_uppercase()), p).on_press_tx(
        move |_: &mut Settings, tx: &mut Tx| {
            let mut menu = PopupMenu::new();
            for c in 'a'..='z' {
                menu = menu.item(
                    PopupItem::new(c.to_string(), format!("Control–{}", c.to_ascii_uppercase())).checked(c == leader),
                );
            }
            tx.popup_menu(menu, "leader", |w: &mut Settings, picked, _| {
                if let Some(c) = picked.and_then(|s| s.chars().next()) {
                    w.leader = c;
                }
            });
        },
    );

    let mut commands = Vec::new();
    for (i, (c, edit)) in w.command_drafts.iter().enumerate() {
        commands.push(binding_line(
            c.title(),
            field(&format!("command-{i}"), edit, "Keys", true, p)
                .w(150.0)
                .on_edit(edit_access(move |w: &mut Settings| &mut w.command_drafts[i].1)),
            command_errors.get(c).map(String::as_str),
            p,
        ));
    }
    commands.push(note(
        "Case matters: A means Shift-A. Separate successive keys with spaces (S 0), alternatives with commas (h, left). Leave blank to unbind. Digits 1–9 select terminal tabs.",
        p,
    ));

    let sections = vec![
        section(Some("App Shortcuts · No Leader Required"), shortcuts, p),
        section(
            Some("Leader"),
            vec![line(
                "Start a command with",
                leader_menu,
                Some(
                    "Press the leader, then a command. Press it twice to send it literally to the terminal. Escape cancels; an unfinished sequence expires after 3 seconds.",
                ),
                p,
            )],
            p,
        ),
        section(Some("Commands"), commands, p),
        section(
            None,
            vec![note(
                "Use Open tools for box tools, advanced review, and additional agent sessions. Use the box’s action menu for start, stop, archive, repair, and upgrade. Command keys are handled by this app and are not forwarded to the remote shell.",
                p,
            )],
            p,
        ),
    ];

    let mut footer =
        col().w_full().px(20.0).py(14.0).gap(8.0).fill(p.chrome).border_sides([1.0, 0.0, 0.0, 0.0], p.border);
    if let Err(e) = w.draft_shortcuts().validate() {
        footer = footer.child(text(e).font(font::CAPTION).color(p.danger));
    }
    if let Err(e) = w.draft_bindings().validate() {
        footer = footer.child(text(e).font(font::CAPTION).color(p.danger));
    }
    let can_save = w.keybindings_valid() && w.keybindings_changed();
    footer = footer.child(
        row()
            .w_full()
            .center_y()
            .child(
                button("restore-keybindings", "Restore Defaults", false, p)
                    .on_press(Settings::restore_default_keybindings),
            )
            .child(el().grow(1.0))
            .child(action("save-keybindings", "Save Keybindings", true, can_save, p, Settings::save_keybindings)),
    );
    col().w_full().h_full().child(form(sections)).child(footer)
}

/// A binding row: its title, the field, and the field's error beneath when it has one.
fn binding_line(title: &str, control: El, error: Option<&str>, p: &Palette) -> El {
    let mut c = col()
        .px(12.0)
        .py(7.0)
        .gap(3.0)
        .child(row().w_full().gap(12.0).center_y().child(body_text(title, p).grow(1.0)).child(control));
    if let Some(e) = error {
        c = c.child(text(e.to_string()).font(font::CAPTION).color(p.danger).wrap().w_full());
    }
    c
}

// ---- Connections ----------------------------------------------------------------------------

fn status_badge(status: RowStatus, p: &Palette) -> El {
    let (label, color) = match status {
        RowStatus::Connected => ("Connected", p.success),
        RowStatus::Busy(t) => (t, p.warning),
        RowStatus::Issue => ("Needs authorization", p.warning),
        RowStatus::Saved => ("Saved", p.text_tertiary),
    };
    let mut r = row().gap(5.0).center_y().label(label);
    if status != RowStatus::Saved {
        r = r.child(el().size(7.0, 7.0).radius(3.5).fill(color));
    }
    r.child(text(label).font(font::CAPTION).color(if status == RowStatus::Saved { p.text_tertiary } else { color }))
}

fn connections(w: &Settings, p: &Palette) -> El {
    let header = row()
        .w_full()
        .center_y()
        .child(
            row()
                .gap(8.0)
                .center_y()
                .child(icon(&icons::NETWORK, 18.0).color(p.accent))
                .child(text("Connections").font(font::TITLE2).color(p.text)),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .key("connections-add")
                .h(24.0)
                .px(9.0)
                .gap(5.0)
                .center_y()
                .radius(6.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .hover_fill(p.hover)
                .cursor(Cursor::Pointer)
                .focusable(true)
                .role("button")
                .label("Add Connection")
                .on_press(|w: &mut Settings| w.edit(None))
                .child(icon(&icons::PLUS, 12.0).color(p.text))
                .child(text("Add Connection").font(font::CALLOUT_MEDIUM).color(p.text)),
        );

    let name_row = col()
        .w_full()
        .gap(6.0)
        .child(
            row().w_full().gap(10.0).center_y().child(body_text("This computer’s name", p)).child(
                field("computer-name", &w.computer_name, w.system_computer_name, false, p)
                    .grow(1.0)
                    .on_edit(|w: &mut Settings| &mut w.computer_name),
            ),
        )
        .child(caption_text(
            "Used in the sidebar and remote peer registration commands. Leave blank to use the system computer name.",
            p,
        ));

    let mut list = col().w_full();
    for (i, h) in w.hosts.iter().enumerate() {
        if i > 0 {
            list = list.child(hairline_h(p));
        }
        let on = w.selected.as_deref() == Some(h.id.as_str());
        let name = if h.local { format!("{} (This computer)", h.name) } else { h.name.clone() };
        let (select_id, menu_id) = (h.id.clone(), h.id.clone());
        let mut r = row()
            .key(format!("connection-{i}"))
            .w_full()
            .px(12.0)
            .py(9.0)
            .gap(12.0)
            .center_y()
            .cursor(Cursor::Pointer)
            .role("option")
            .checked(on)
            .label(name.clone())
            .on_press(move |w: &mut Settings| w.selected = Some(select_id.clone()))
            .on_secondary_press(move |w: &mut Settings, press, tx: &mut Tx| {
                w.selected = Some(menu_id.clone());
                row_menu(w, &menu_id, press, tx);
            })
            .child(
                el().w(26.0)
                    .center()
                    .child(icon(if h.local { &icons::MONITOR } else { &icons::NETWORK }, 18.0).color(p.text_secondary)),
            )
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(3.0)
                    .child(text(name).font(font::BODY_MEDIUM).color(p.text).truncate())
                    .child(text(h.subtitle()).font(font::CAPTION).color(p.text_secondary).truncate()),
            )
            .child(status_badge(h.status, p));
        r = if on { r.fill(p.selection) } else { r.hover_fill(p.hover) };
        list = list.child(r);
    }
    let list = el()
        .w_full()
        .grow(1.0)
        .min_h(160.0)
        .radius(8.0)
        .fill(p.canvas)
        .border(1.0, p.border)
        .scroll(ScrollSpec::default())
        .child(list);

    let selected = w.selected_row();
    let editable = selected.is_some_and(|h| h.saved.is_some());
    let mut buttons = row().w_full().gap(8.0).center_y();
    buttons = buttons
        .child(action("connection-edit", "Edit…", false, editable, p, |w| {
            let i = w.selected_row().and_then(|h| h.saved);
            w.edit(i);
        }))
        .child(action("connection-remove", "Remove…", false, editable, p, |w| {
            w.removing = w.selected_row().and_then(|h| h.saved);
        }))
        .child(el().grow(1.0));
    if let Some(h) = selected {
        if h.live {
            let id = h.id.clone();
            buttons = buttons.child(
                button("connection-disconnect", "Disconnect", false, p)
                    .on_press(move |w: &mut Settings| w.disconnect(&id)),
            );
        }
        let (action, enabled) = h.connection_action();
        let id = h.id.clone();
        let b = button("connection-connect", action.title(), true, p);
        buttons = buttons.child(if enabled {
            b.on_press(move |w: &mut Settings| w.connect(&id, action))
        } else {
            b.disabled(true).opacity(0.45)
        });
    }

    let mut c = col().w_full().h_full().padding(24.0).gap(16.0).child(header).child(name_row).child(list);
    if let Some(e) = selected.and_then(|h| h.error.clone()) {
        c = c.child(text(e).font(font::CALLOUT).color(p.warning).selectable(true).wrap().w_full());
    }
    c.child(buttons).child(caption_text(
        "Show Boxes returns to the main window and shows boxes on this computer. Other computers stay connected.",
        p,
    ))
}

fn row_menu(w: &Settings, id: &str, at: impl Into<rune::PopupAnchor>, tx: &mut Tx) {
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

fn editor(w: &Settings, e: &Editor, p: &Palette) -> El {
    let title = if e.original.is_none() { "Add connection" } else { "Edit connection" };
    let header = row()
        .w_full()
        .px(20.0)
        .pt(18.0)
        .pb(10.0)
        .gap(8.0)
        .center_y()
        .child(icon(&icons::NETWORK, 16.0).color(p.accent))
        .child(text(title).font(font::HEADLINE).color(p.text));

    let kind = e.kind;
    let kind_menu =
        menu_button("connection-kind", kind.title(), p).on_press_tx(move |_: &mut Settings, tx: &mut Tx| {
            let mut menu = PopupMenu::new();
            for k in Kind::ALL {
                menu = menu.item(PopupItem::new(k.title(), k.title()).checked(k == kind));
            }
            tx.popup_menu(menu, "connection-kind", |w: &mut Settings, picked, _| {
                if let (Some(e), Some(t)) = (w.editor.as_mut(), picked) {
                    e.kind = Kind::ALL.into_iter().find(|k| k.title() == t).unwrap_or(Kind::Remote);
                }
            });
        });

    let address_label = if kind == Kind::Socket { "Socket address" } else { "Server address" };
    let address = rune::text_input(&e.address, font::MONO)
        .key("connection-address")
        .placeholder(kind.placeholder(), p.text_tertiary)
        .caret(p.accent, p.accent.alpha(0.3))
        .w_full()
        .h(64.0)
        .padding(7.0)
        .radius(6.0)
        .fill(p.canvas)
        .border(1.0, if e.address.focused { p.accent } else { p.border })
        .label(address_label)
        .on_edit(|w: &mut Settings| &mut w.editor.as_mut().expect("editor open").address);

    let mut rows = vec![
        line(
            "Name",
            field("connection-name", &e.name, "Studio", false, p)
                .w(260.0)
                .autofocus()
                .on_edit(|w: &mut Settings| &mut w.editor.as_mut().expect("editor open").name),
            None,
            p,
        ),
        line("Connect to", kind_menu, None, p),
        col().px(12.0).py(9.0).gap(6.0).child(body_text(address_label, p)).child(address),
    ];

    if kind == Kind::Remote {
        rows.push(note("Paste the Discobox address shared by the other computer.", p));
        rows.push(disclosure("enrollment", "Authorize this computer", e.enrollment, p, |w| {
            if let Some(e) = &mut w.editor {
                e.enrollment = !e.enrollment;
            }
        }));
        if e.enrollment {
            let mut auth = col().px(24.0).pb(10.0).gap(8.0).child(caption_text(
                "On the remote computer, enroll this app’s peer ID with Discobox. It uses the OS secure store and can import an existing CLI identity.",
                p,
            ));
            if e.loading_identity {
                auth = auth.child(caption_text("Loading identity…", p));
            }
            match &e.peer_id {
                None => {
                    auth = auth.child(row().child(action(
                        "show-peer-id",
                        "Show My Peer ID",
                        false,
                        !e.loading_identity,
                        p,
                        Settings::load_identity,
                    )))
                }
                Some(peer) => {
                    let (copy_peer, copy_cmd) = (peer.clone(), enrollment_command(peer, &w.resolved_name()));
                    auth =
                        auth.child(text(peer.clone()).font(font::MONO_CAPTION).color(p.text).selectable(true)).child(
                            row()
                                .gap(8.0)
                                .child(
                                    button("copy-peer-id", "Copy Peer ID", false, p)
                                        .on_press_tx(move |_: &mut Settings, tx: &mut Tx| tx.copy(copy_peer.clone())),
                                )
                                .child(
                                    button("copy-enrollment", "Copy Enrollment Command", false, p)
                                        .on_press_tx(move |_: &mut Settings, tx: &mut Tx| tx.copy(copy_cmd.clone())),
                                ),
                        );
                }
            }
            rows.push(auth);
        }
    }
    rows.push(disclosure("advanced", "Advanced", e.advanced, p, |w| {
        if let Some(e) = &mut w.editor {
            e.advanced = !e.advanced;
        }
    }));
    if e.advanced {
        let mut adv = col().px(24.0).pb(10.0).gap(8.0);
        if kind == Kind::Remote {
            let direct = e.direct_only;
            let toggle = switch("direct-only", direct, true, p).label("Direct connections only").on_press(
                move |w: &mut Settings| {
                    if let Some(e) = &mut w.editor {
                        e.direct_only = !direct;
                    }
                },
            );
            adv = adv
                .child(row().w_full().center_y().child(body_text("Direct connections only", p).grow(1.0)).child(toggle))
                .child(caption_text("Requires an ?addr=IP:port hint. Relays and discovery are disabled.", p));
            let relays = field("relay-urls", &e.relays, "Optional, comma-separated", false, p)
                .grow(1.0)
                .on_edit(|w: &mut Settings| &mut w.editor.as_mut().expect("editor open").relays);
            adv = adv.child(
                row()
                    .w_full()
                    .gap(10.0)
                    .center_y()
                    .opacity(if direct { 0.45 } else { 1.0 })
                    .child(body_text("HTTPS relay URLs", p))
                    .child(if direct { relays.disabled(true) } else { relays }),
            );
        }
        adv = adv.child(caption_text("Testing checks access without switching your active workspace.", p));
        if kind == Kind::Socket {
            adv = adv.child(caption_text("Use unix:// for the default server on this computer.", p));
        }
        rows.push(adv);
    }

    let mut content = col().w_full().px(20.0).gap(12.0).child(section(None, rows, p));
    if let Some(name) = &e.tested {
        content = content.child(
            row()
                .gap(6.0)
                .center_y()
                .child(icon(&icons::CHECK_CIRCLE, 14.0).color(p.success))
                .child(text(format!("Connection to {name} verified")).font(font::CALLOUT).color(p.success)),
        );
    }
    if let Some(err) = &e.error {
        content =
            content.child(text(err.clone()).font(font::CALLOUT).color(p.warning).selectable(true).wrap().w_full());
    }
    content = content.child(caption_text("Save now and finish setup later. Testing is optional.", p));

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
    footer = footer
        .child(action(
            "connection-test",
            "Test Connection",
            false,
            ready && !e.testing() && !e.loading_identity,
            p,
            Settings::test,
        ))
        .child(action("connection-save", "Save", true, ready, p, Settings::save_editor).default_button());

    col()
        .w_full()
        .child(header)
        .child(el().w_full().max_h(520.0).scroll(ScrollSpec::default()).child(content))
        .child(footer)
}

fn disclosure(key: &str, title: &str, open: bool, p: &Palette, toggle: fn(&mut Settings)) -> El {
    row()
        .key(key)
        .w_full()
        .px(12.0)
        .py(9.0)
        .gap(6.0)
        .center_y()
        .cursor(Cursor::Pointer)
        .role("button")
        .expanded(open)
        .focusable(true)
        .label(title.to_string())
        .on_press(toggle)
        .child(icon(if open { &icons::CHEVRON_DOWN } else { &icons::CHEVRON_RIGHT }, 12.0).color(p.text_secondary))
        .child(body_text(title, p))
}

fn remove_dialog(w: &Settings, i: usize, p: &Palette) -> El {
    let name = w.prefs.saved_connections.get(i).map(|c| c.name.clone()).unwrap_or_default();
    col()
        .w_full()
        .padding(20.0)
        .gap(10.0)
        .child(text("Remove saved computer?").font(font::HEADLINE).color(p.text))
        .child(caption_text(
            &format!(
                "Remove {name}? This removes the saved address. Access and any active connection remain available."
            ),
            p,
        ))
        .child(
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
                ),
        )
}
