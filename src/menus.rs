use crate::app::State;
use crate::*;

/// A key equivalent for a menu item, when the shortcut is one the menu can show.
pub(crate) fn equivalent(spec: &str) -> Option<rune::Shortcut> {
    if spec.trim().is_empty() { None } else { rune::Shortcut::parse_on(spec, rune::KeyPlatform::current()).ok() }
}

pub(crate) fn item(
    title: &str,
    keys: Option<&str>,
    action: impl Fn(&mut State, &mut Tx) + Send + Sync + 'static,
) -> MenuItem<State> {
    let mut it = MenuItem::with_action(title, action).keys_first();
    if let Some(sc) = keys.and_then(equivalent) {
        it = it.key_equivalent(sc);
    }
    it
}

/// The menu bar (UX-SPEC §3.5): native on macOS. Elsewhere the same menus open from the
/// toolbar's menu button ([`app_menu`]).
pub(crate) fn menu_bar(mut app: App<State>) -> App<State> {
    // Native menu bars are macOS-only; elsewhere the toolbar's menu button (`app_menu`) has them.
    if !cfg!(target_os = "macos") {
        return app;
    }
    let prefs = Prefs::load();
    let shortcuts = prefs.shortcuts();
    let keys = |action: AppAction| shortcuts.spec(action);
    app = app.menu_item(item("Settings…", Some("mod+,"), |s, _| settings::open(s, None)).id("settings"));
    let new_box = keys(AppAction::NewBox);
    for it in [
        item("New Box", Some(new_box), |s, tx| run_action(s, AppAction::NewBox, tx)).id("new-box"),
        item("Open Box Link…", None, |s, _| ui::editor::open_link_entry(s)).id("open-box-link"),
        item("Register Box Links", None, |s, _| s.register_box_links()).id("register-box-links"),
        item("Refresh Workspace", Some(keys::REFRESH_SHORTCUT), |s, _| s.refresh()).id("refresh"),
        item("Disconnect Selected Computer", None, |s, tx| run_command(s, Command::Disconnect, tx)).id("disconnect"),
    ] {
        app = app.menu_item(it.menu("File"));
    }
    for a in AppAction::ALL.into_iter().filter(|a| *a != AppAction::Help && *a != AppAction::NewBox) {
        let k = keys(a);
        app = app.menu_item(item(a.title(), Some(k), move |s, tx| run_action(s, a, tx)).id(a.id()).menu("Workspace"));
    }
    app = app.menu_item(MenuItem::separator().menu("Workspace"));
    for c in Command::ALL {
        app = app.menu_item(
            MenuItem::with_action(c.title(), move |s: &mut State, tx: &mut Tx| run_command(s, c, tx))
                .id(format!("leader-{c:?}"))
                .menu("Workspace"),
        );
    }
    app = app
        .menu_item(
            item("New Shell", None, |s, _| s.set_shell_layout(prefs::ShellLayout::Managers))
                .id("new-shell")
                .menu("View"),
        )
        .menu_item(
            item("Classic View", None, |s, _| s.set_shell_layout(prefs::ShellLayout::Classic))
                .id("classic-view")
                .menu("View"),
        )
        .menu_item(item("Pool Resources…", None, |s, _| open_pool_resources(s)).id("pool-resources").menu("View"));
    let help = keys(AppAction::Help);
    app.menu_item(
        item("Workspace Help", Some(help), |s, tx| run_action(s, AppAction::Help, tx)).id("help").menu("Help"),
    )
}

/// View › Pool Resources…: the computer in scope, else the first connected.
pub(crate) fn open_pool_resources(s: &mut State) {
    if let Some(host) = ui::sidebar::pool_target(s) {
        s.open_pool_resources(&host);
    }
}

/// The in-window menu for Windows and Linux: the menu bar's menus from one toolbar button.
pub(crate) fn app_menu(s: &State, tx: &mut Tx) {
    use rune::{PopupItem, PopupMenu};
    let entry = |id: String, title: &str, spec: &str| {
        let it = PopupItem::new(id, title);
        match equivalent(spec) {
            Some(k) => it.key_equivalent(k),
            None => it,
        }
    };
    let action = |a: AppAction| entry(format!("action:{}", a.id()), a.title(), s.shortcuts.spec(a));
    let file = PopupMenu::new()
        .item(action(AppAction::NewBox))
        .item(PopupItem::new("open-box-link", "Open Box Link…"))
        .item(PopupItem::new("register-box-links", "Register Box Links"))
        .item(entry("refresh".into(), "Refresh Workspace", keys::REFRESH_SHORTCUT))
        .item(PopupItem::new("disconnect", "Disconnect Selected Computer"));
    let mut workspace = PopupMenu::new();
    for a in AppAction::ALL.into_iter().filter(|a| *a != AppAction::Help && *a != AppAction::NewBox) {
        workspace = workspace.item(action(a));
    }
    workspace = workspace.separator();
    for c in Command::ALL {
        workspace = workspace.item(PopupItem::new(format!("leader:{c:?}"), c.title()));
    }
    let view = PopupMenu::new()
        .item(PopupItem::new("new-shell", "New Shell"))
        .item(PopupItem::new("classic-view", "Classic View"))
        .item(PopupItem::new("pool-resources", "Pool Resources\u{2026}"));
    let menu = PopupMenu::new()
        .submenu("File", file)
        .submenu("View", view)
        .submenu("Workspace", workspace)
        .separator()
        .item(entry("settings".into(), "Settings…", "mod+,"))
        .item(action(AppAction::Help))
        .separator()
        .item(PopupItem::new("quit", "Quit Discobox"));
    tx.popup_menu(menu, if s.managers_shell() { "side-brand" } else { "app-menu" }, |s: &mut State, picked, tx| {
        let Some(id) = picked else { return };
        match id {
            "open-box-link" => ui::editor::open_link_entry(s),
            "register-box-links" => s.register_box_links(),
            "refresh" => s.refresh(),
            "disconnect" => run_command(s, Command::Disconnect, tx),
            "settings" => settings::open(s, None),
            "new-shell" => s.set_shell_layout(prefs::ShellLayout::Managers),
            "classic-view" => s.set_shell_layout(prefs::ShellLayout::Classic),
            "pool-resources" => open_pool_resources(s),
            "quit" => {
                flush_prefs_on_exit(s, tx);
                tx.quit();
            }
            other => {
                if let Some(a) =
                    other.strip_prefix("action:").and_then(|i| AppAction::ALL.into_iter().find(|a| a.id() == i))
                {
                    run_action(s, a, tx);
                } else if let Some(c) =
                    other.strip_prefix("leader:").and_then(|n| Command::ALL.into_iter().find(|c| format!("{c:?}") == n))
                {
                    run_command(s, c, tx);
                }
            }
        }
    });
}
