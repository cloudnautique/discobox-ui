//! The New Box sheet, backed by the selected computer's launch catalog.

use super::icons;
use super::widgets::{button, field, keycap, menu_button, sheet, spinner};
use crate::app::State;
use crate::app::new_box::{ManagerAccess, NewBox, SecretDraft, recent_repositories, repository_choice};
use crate::keys::{AppAction, display};
use crate::theme::{Palette, font};
use rune::{El, PopupItem, PopupMenu, ScrollSpec, Tx, col, el, icon, row, text, text_input};

type Pick = fn(&mut State, &str, &mut Tx);

fn picker(key: &'static str, title: &str, choices: Vec<PopupItem>, disabled: bool, p: &Palette, pick: Pick) -> El {
    menu_button(key, title, p).disabled(disabled).opacity(if disabled { 0.5 } else { 1.0 }).on_press_tx(
        move |_: &mut State, tx: &mut Tx| {
            let menu = choices.iter().cloned().fold(PopupMenu::new(), PopupMenu::item);
            tx.popup_menu(menu, key, move |s: &mut State, picked, tx| {
                if let Some(id) = picked {
                    pick(s, id, tx);
                }
            });
        },
    )
}

fn destination(label: &str, symbol: &'static rune::Icon, control: El, p: &Palette) -> El {
    row()
        .h(43.0)
        .w_full()
        .px(12.0)
        .gap(10.0)
        .center_y()
        .child(icon(symbol, 15.0).color(p.text_secondary))
        .child(text(label.to_string()).font(font::CALLOUT_MEDIUM).color(p.text))
        .child(el().grow(1.0))
        .child(control)
}

fn section(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CAPTION_SEMIBOLD).color(p.text_secondary)
}

fn caption(label: &str, p: &Palette) -> El {
    text(label.to_string()).font(font::CAPTION).color(p.text_secondary).wrap()
}

fn draft(s: &mut State) -> &mut NewBox {
    s.new_box.as_mut().expect("new box is open")
}

fn initial_field(s: &State) -> &'static str {
    if s.new_box.as_ref().is_some_and(|d| !d.repository.text.is_empty()) {
        "new-box-prompt"
    } else {
        "new-box-repository"
    }
}

pub fn open(s: &mut State, tx: &mut Tx) {
    s.open_new_box();
    tx.focus(initial_field(s), false);
}

fn destinations(s: &State, d: &NewBox, p: &Palette) -> El {
    let host = s.host(&d.host);
    let computers: Vec<_> = s
        .hosts
        .iter()
        .filter(|h| h.connection.is_connected())
        .map(|h| PopupItem::new(h.id.clone(), h.name.clone()).checked(d.host == h.id))
        .collect();
    let computer = picker(
        "new-box-computer",
        host.map_or("Choose a computer", |h| h.name.as_str()),
        computers.clone(),
        computers.is_empty() || d.creating,
        p,
        |s, id, tx| {
            if draft(s).host != id {
                s.choose_new_box_host(id);
                tx.focus(initial_field(s), false);
            }
        },
    );
    let pools = std::iter::once(PopupItem::new("", "Automatic placement").checked(d.pool.is_empty()))
        .chain(
            d.catalog
                .pools
                .iter()
                .map(|pool| PopupItem::new(pool.id.clone(), pool.name.clone()).checked(d.pool == pool.id)),
        )
        .collect();
    let pool = picker(
        "new-box-pool",
        d.catalog.pools.iter().find(|pool| pool.id == d.pool).map_or("Automatic placement", |pool| &pool.name),
        pools,
        d.loading || d.creating || d.catalog.pools.is_empty(),
        p,
        |s, id, _| draft(s).pool = id.into(),
    );
    let harnesses = d
        .catalog
        .harness_configs
        .iter()
        .map(|h| {
            let suffix = if Some(&h.id) == d.catalog.default_harness_id.as_ref() { " · Default" } else { "" };
            let unavailable = if h.configured() { "" } else { " — not configured" };
            PopupItem::new(h.id.clone(), format!("{}{suffix}{unavailable}", h.name))
                .checked(d.harness == h.id)
                .enabled(h.configured())
        })
        .collect();
    let harness = picker(
        "new-box-harness",
        &d.harness().map_or_else(
            || "Choose a harness".into(),
            |h| {
                if Some(&h.id) == d.catalog.default_harness_id.as_ref() {
                    format!("{} · Default", h.name)
                } else {
                    h.name.clone()
                }
            },
        ),
        harnesses,
        d.loading || d.creating || d.catalog.harness_configs.is_empty(),
        p,
        |s, id, _| {
            let d = draft(s);
            d.harness = id.into();
            d.manager = ManagerAccess::Default;
        },
    );
    col().gap(8.0).child(section("DESTINATION & AGENT", p)).child(
        col()
            .radius(8.0)
            .fill(p.chrome)
            .border(1.0, p.border)
            .child(destination("Computer", &icons::MONITOR, computer, p))
            .child(el().h(1.0).fill(p.border).ml(38.0))
            .child(destination("Pool", &icons::LAYERS, pool, p))
            .child(el().h(1.0).fill(p.border).ml(38.0))
            .child(destination("Harness", &icons::TERMINAL, harness, p)),
    )
}

fn repository(s: &State, d: &NewBox, p: &Palette) -> El {
    let current = s.selected_box().filter(|(h, _)| h.id == d.host).and_then(|(_, b)| repository_choice(b));
    let mut choices = Vec::new();
    if let Some((source, title)) = &current {
        choices.push(PopupItem::new("current-heading", "Current repository").enabled(false));
        choices.push(PopupItem::new(*source, title.clone()).checked(d.repository.text == *source));
    }
    if let Some(h) = s.host(&d.host) {
        let recent: Vec<_> = recent_repositories(h)
            .into_iter()
            .filter(|(source, _)| current.as_ref().is_none_or(|(current, _)| current != source))
            .collect();
        if !recent.is_empty() {
            choices.push(PopupItem::new("recent-heading", "Recent repositories on this computer").enabled(false));
            choices.extend(
                recent
                    .into_iter()
                    .map(|(source, title)| PopupItem::new(source, title).checked(d.repository.text == source)),
            );
        }
    }
    if choices.is_empty() {
        choices.push(PopupItem::new("empty", "No recent repositories on this computer").enabled(false));
    }
    choices.push(PopupItem::new("", "No repository"));
    col().gap(8.0).child(section("Repository", p)).child(
        row()
            .center_y()
            .gap(8.0)
            .child(
                field("new-box-repository", &d.repository, "owner/repository or Git URL", false, p)
                    .grow(1.0)
                    .min_w(0.0)
                    .disabled(d.creating)
                    .color(p.text)
                    .on_edit(|s: &mut State| &mut draft(s).repository),
            )
            .child(picker("new-box-repositories", "Recent repositories", choices, d.creating, p, |s, id, tx| {
                draft(s).repository = rune::TextEdit::new(id);
                tx.focus("new-box-prompt", false);
            })),
    )
}

fn manager(s: &State, d: &NewBox, p: &Palette) -> El {
    let default = if d.default_manager(s) { "Harness default · Enabled" } else { "Harness default · Off" };
    let choices = [
        ("default", default, ManagerAccess::Default),
        ("off", "Off for this box", ManagerAccess::Off),
        ("on", "Enable for this box", ManagerAccess::On),
    ];
    let title = choices.iter().find(|(_, _, choice)| *choice == d.manager).map_or(default, |(_, title, _)| *title);
    let legacy = d.harness().is_some_and(|h| h.legacy());
    let mut card = col().gap(8.0).padding(12.0).radius(8.0).fill(p.chrome).border(1.0, p.border)
        .child(section("MANAGER ACCESS", p))
        .child(row().center_y().gap(8.0)
            .child(text("Discobox API access").font(font::CALLOUT_MEDIUM).color(p.text))
            .child(el().grow(1.0))
            .child(picker("new-box-manager", title, choices.into_iter().map(|(id, title, choice)| {
                PopupItem::new(id, title).checked(choice == d.manager)
            }).collect(), d.harness().is_none() || legacy || d.creating, p, |s, id, _| {
                draft(s).manager = match id {
                    "off" => ManagerAccess::Off,
                    "on" => ManagerAccess::On,
                    _ => ManagerAccess::Default,
                };
            })))
        .child(caption(if legacy {
            "This host uses the legacy harness API. Update Discobox to enable API access at launch."
        } else {
            "API access lets this box act as a manager: discover boxes, create children and manage boxes it leads, within Discobox’s permissions. It grants no credential access."
        }, p));
    if d.manager(s) {
        card =
            card.child(warning("Creating this box also enables its Discobox API access on the selected computer.", p));
    }
    card
}

fn secret(s: &mut State, id: u64) -> &mut SecretDraft {
    draft(s).secrets.iter_mut().find(|secret| secret.id == id).expect("secret draft is open")
}

fn secret_card(item: &SecretDraft, creating: bool, p: &Palette) -> El {
    let id = item.id;
    let name = field(&format!("new-box-environment-{id}"), &item.environment, "OBOT_MCP_TOKEN", true, p)
        .disabled(creating)
        .color(p.text)
        .on_edit(move |s: &mut State| &mut secret(s, id).environment);
    let host = field(&format!("new-box-allowed-host-{id}"), &item.host, "mcp.example.com", false, p)
        .disabled(creating)
        .color(p.text)
        .on_edit(move |s: &mut State| &mut secret(s, id).host);
    let token = field(&format!("new-box-secret-value-{id}"), &item.token, "Paste token", false, p)
        .secure()
        .disabled(creating)
        .color(p.text)
        .on_edit(move |s: &mut State| &mut secret(s, id).token);
    col()
        .gap(8.0)
        .padding(12.0)
        .radius(8.0)
        .fill(p.canvas)
        .border(1.0, p.border)
        .child(
            row().center_y().child(section("Box secret", p)).child(el().grow(1.0)).child(
                button(&format!("new-box-remove-secret-{id}"), "Remove secret", false, p)
                    .disabled(creating)
                    .on_press(move |s: &mut State| draft(s).secrets.retain(|secret| secret.id != id)),
            ),
        )
        .child(col().gap(4.0).child(section("Environment variable", p)).child(name))
        .child(col().gap(4.0).child(section("Allowed host", p)).child(host))
        .child(col().gap(4.0).child(section("Secret value", p)).child(token))
}

fn secrets(d: &NewBox, p: &Palette) -> El {
    let count = if d.secrets.is_empty() { "Optional".into() } else { d.secrets.len().to_string() };
    let mut card = col().gap(10.0).padding(12.0).radius(8.0).fill(p.chrome).border(1.0, p.border).child(
        row()
            .center_y()
            .gap(8.0)
            .child(
                button("new-box-secrets", "Box secrets", false, p)
                    .disabled(d.creating)
                    .on_press(|s: &mut State| draft(s).show_secrets ^= true),
            )
            .child(el().grow(1.0))
            .child(caption(&count, p)),
    );
    if !d.show_secrets {
        return card;
    }
    card = card.child(caption(
        "API keys and MCP tokens used by this box. Agent sign-in is managed separately in Settings → Harnesses.",
        p,
    ));
    for item in &d.secrets {
        card = card.child(secret_card(item, d.creating, p));
    }
    if d.secrets.len() < 16 {
        let title = if d.secrets.is_empty() { "Add secret" } else { "Add another secret" };
        card = card.child(
            row().child(
                button("new-box-add-secret", title, false, p)
                    .disabled(d.creating)
                    .on_press(|s: &mut State| draft(s).add_secret()),
            ),
        );
    }
    card = card.child(caption("Use ${VARIABLE} in your MCP headers. Discobox supplies a placeholder and inserts the token for requests to its destination host. Older servers may ask you to approve its first use.", p));
    if !d.secrets.is_empty() {
        card = card.child(caption("Token drafts are cleared when you change computers or close this window.", p));
    }
    card
}

fn warning(msg: &str, p: &Palette) -> El {
    text(msg.to_string()).font(font::CALLOUT).color(p.warning).wrap()
}

fn resources(d: &NewBox, p: &Palette) -> El {
    let health = d.health();
    let mut summary = col().gap(8.0).child(
        row()
            .gap(8.0)
            .center_y()
            .child(if health.messages.is_empty() { caption(&health.title, p) } else { warning(&health.title, p) })
            .child(el().grow(1.0))
            .child(
                button("new-box-resources", if d.show_resources { "Hide Details" } else { "Details" }, false, p)
                    .disabled(d.creating)
                    .on_press(|s: &mut State| draft(s).show_resources ^= true),
            ),
    );
    for message in health.messages {
        summary = summary.child(warning(&message, p));
    }
    if let Some(e) = &d.catalog.pool_error {
        summary = summary.child(caption(e, p));
    }
    if d.show_resources {
        if let Some(pool) = d.pool() {
            let memory = crate::resources::bytes(crate::resources::number(&pool.resources["memory"]["availableBytes"]));
            let cpu = crate::resources::cpu(crate::resources::number(&pool.resources["total"]["cpuVcpus"]));
            let capacity = crate::resources::cpu(pool.cpu_capacity());
            summary = summary.child(caption(&format!("Memory available {memory} · CPU {cpu} of {capacity}"), p));
        }
        summary = summary.child(caption(crate::resources::CACHE_NOTE, p)).child(
            button("new-box-manage-resources", "Manage Resources…", false, p)
                .disabled(d.creating || d.loading)
                .on_press(State::open_new_box_resources),
        );
    }
    summary
}

pub fn view(s: &State, d: &NewBox, height: f32, p: &Palette) -> El {
    let mut header = row()
        .padding(24.0)
        .gap(12.0)
        .center_y()
        .child(
            el().size(36.0, 36.0)
                .center()
                .radius(10.0)
                .fill(p.selection)
                .child(icon(&icons::PACKAGE, 18.0).color(p.accent)),
        )
        .child(
            col()
                .gap(4.0)
                .child(text("New box").font(font::TITLE2).color(p.text))
                .child(caption("Create a workspace for your agent.", p)),
        )
        .child(el().grow(1.0));
    if let Some(spec) = s.shortcuts.0.get(&AppAction::NewBox).filter(|v| !v.is_empty()) {
        header = header.child(keycap(&display(spec), p));
    }
    let mut form = col()
        .w_full()
        .padding(24.0)
        .gap(18.0)
        .child(destinations(s, d, p))
        .child(repository(s, d, p))
        .child(
            col().gap(8.0).child(section("Starting prompt", p)).child(
                text_input(&d.prompt, font::BODY)
                    .key("new-box-prompt")
                    .h(100.0)
                    .w_full()
                    .padding(10.0)
                    .fill(p.canvas)
                    .radius(8.0)
                    .border(1.0, if d.prompt.focused { p.accent } else { p.border })
                    .placeholder("What would you like the agent to work on?", p.text_tertiary)
                    .label("Starting prompt")
                    .color(p.text)
                    .disabled(d.creating)
                    .on_edit(|s: &mut State| &mut draft(s).prompt),
            ),
        )
        .child(manager(s, d, p))
        .child(secrets(d, p));
    if let Err(e) = d.secret_payload() {
        form = form.child(warning(&e.message, p));
    }
    if let Some(e) = &d.error {
        form = form.child(warning(e, p));
    }
    if d.loading || d.creating {
        let label = if d.creating { "Preparing source and creating your box…" } else { "Loading harnesses…" };
        form = form.child(row().gap(8.0).center_y().child(spinner(14.0, p)).child(caption(label, p)));
        if d.creating {
            form = form.child(caption(
                "Repository delivery can take several minutes. This window stays open until it finishes.",
                p,
            ));
        }
    } else if d.catalog.harness_configs.iter().all(|h| !h.configured()) && !d.host.is_empty() && d.error.is_none() {
        form = form
            .child(caption("No configured harnesses are available. Configure a harness in Settings → Harnesses.", p));
    }
    if let Some(h) = s.host(&d.host).filter(|h| !h.is_demo() || !h.connection.is_connected()) {
        let msg = if h.connection.is_connected() {
            "Box creation is available in Demo."
        } else {
            "Connect to a server first."
        };
        form = form.child(caption(msg, p));
    } else if d.host.is_empty() {
        form = form.child(caption("Connect to a server first.", p));
    }
    let title = if d.manager(s) { "Create Manager Box" } else { "Create Box" };
    let can_create = d.can_create(s);
    let footer = col().gap(12.0).px(24.0).py(16.0).fill(p.chrome).child(resources(d, p)).child(
        row()
            .center_y()
            .gap(12.0)
            .child(
                button("new-box-cancel", "Cancel", false, p)
                    .disabled(d.creating)
                    .on_press(|s: &mut State| s.close_new_box()),
            )
            .child(el().grow(1.0))
            .child(
                button("new-box-create", title, true, p)
                    .default_button()
                    .disabled(!can_create)
                    .opacity(if can_create { 1.0 } else { 0.5 })
                    .on_press(|s: &mut State| s.create_new_box()),
            ),
    );
    let extra_summary = 22.0 * d.health().messages.len() as f32 + if d.show_resources { 68.0 } else { 0.0 };
    let form_height = (height - 196.0 - extra_summary).clamp(180.0, 580.0);
    let content = col()
        .child(header)
        .child(el().h(1.0).fill(p.border))
        .child(el().w_full().h(form_height).scroll(ScrollSpec::default()).child(form))
        .child(el().h(1.0).fill(p.border))
        .child(footer);
    sheet("new-box", 560.0, content, p, |s: &mut State| s.close_new_box())
}
