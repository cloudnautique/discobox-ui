use super::{button, field, line, menu_button, note, section};
use crate::credentials::Mode;
use crate::settings::{Settings, Tab};
use crate::settings_catalog::Catalog;
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, Tx, edit_access, el, row, text};

pub(super) fn view(w: &Settings, p: &Palette) -> Vec<El> {
    let selected = w.catalog_row();
    let project = w.catalog_project();
    let harnesses = w.tab == Tab::Harnesses;
    let subtitle = if harnesses {
        "Shared logins, settings and launch defaults on the selected computer."
    } else {
        "Stored credentials on the selected computer."
    };
    let computer = menu_button("catalog-computer", selected.map_or("Computer", |row| row.name.as_str()), p)
        .on_press_tx(|w: &mut Settings, tx: &mut Tx| {
            let mut menu = PopupMenu::new();
            for host in &w.hosts {
                menu = menu.item(
                    PopupItem::new(host.id.clone(), host.name.clone())
                        .checked(w.catalog_host.as_ref() == Some(&host.id)),
                );
            }
            tx.popup_menu(menu, "catalog-computer", |w: &mut Settings, picked, _| {
                if let Some(id) = picked {
                    w.catalog_host = Some(id.to_string());
                    w.sync_catalog();
                }
            });
        });
    let mut content = vec![row().child(computer), text(subtitle).font(font::CALLOUT).color(p.text_secondary)];
    let Some(_) = project else {
        content.push(section(Some("Connect to Discobox"), vec![note("Choose a server in Connection settings.", p)], p));
        return content;
    };
    if harnesses {
        content.push(text("The default is shared with other Discobox clients on this computer and project. New boxes preselect it; existing boxes keep their harness.")
            .font(font::CAPTION).color(p.text_secondary).wrap().w_full());
    } else {
        content.push(
            field("credential-search", &w.catalog.search, "Search credentials", false, p)
                .w_full()
                .on_edit(edit_access(|w: &mut Settings| &mut w.catalog.search)),
        );
    }
    if let Some(error) = &w.catalog.error {
        content.push(text(error.clone()).font(font::CAPTION).color(p.danger));
    }
    let rows = match &w.catalog.data {
        Catalog::Harnesses { rows, default } => rows
            .iter()
            .map(|harness| {
                let is_default = default.as_deref() == Some(harness.id.as_str());
                let control = if is_default {
                    text("Default").font(font::CAPTION).color(p.text_secondary)
                } else {
                    let id = harness.id.clone();
                    button(&format!("default-{}", harness.id), "Make Default", false, p)
                        .disabled(w.catalog.busy || harness.configured == Some(false))
                        .on_press(move |w: &mut Settings| w.make_default_harness(id.clone()))
                };
                let id = harness.id.clone();
                let name = harness.name.clone();
                line(
                    &harness.name,
                    row().gap(8.0).center_y().child(control).child(
                        button(&format!("manage-{id}"), "Manage…", false, p)
                            .on_press(move |w: &mut Settings| w.manage_catalog_harness(id.clone(), name.clone())),
                    ),
                    Some(harness.status()),
                    p,
                )
            })
            .collect(),
        Catalog::Credentials(rows) => {
            let matches = w.catalog.matches(rows);
            if matches.is_empty() {
                vec![note(if rows.is_empty() { "No stored credentials" } else { "No matching credentials" }, p)]
            } else {
                matches
                    .into_iter()
                    .map(|credential| {
                        let kind_and_host = [&credential.kind, &credential.host]
                            .into_iter()
                            .filter(|value| !value.is_empty())
                            .map(String::as_str)
                            .collect::<Vec<_>>()
                            .join(" · ");
                        let mut actions = row().gap(6.0).center_y();
                        for (mode, title) in
                            [(Mode::Rotate, "Rotate token…"), (Mode::Details, "Details…"), (Mode::Delete, "Delete…")]
                        {
                            if mode == Mode::Rotate && credential.kind != "token" {
                                continue;
                            }
                            let id = credential.id.clone();
                            let name = credential.name.clone();
                            actions =
                                actions.child(button(title, title, false, p).disabled(w.catalog.busy).on_press(
                                    move |w: &mut Settings| w.open_credential(id.clone(), name.clone(), mode),
                                ));
                        }
                        line(&credential.name, actions, Some(&kind_and_host), p)
                    })
                    .collect()
            }
        }
        Catalog::Empty if w.catalog.busy => vec![note("Loading…", p)],
        Catalog::Empty => Vec::new(),
    };
    if !rows.is_empty() {
        content.push(section(None, rows, p));
    }
    content.push(row().w_full().child(el().grow(1.0)).child(
        button("refresh-catalog", "Refresh", false, p).disabled(w.catalog.busy).on_press(Settings::refresh_catalog),
    ));
    content
}
