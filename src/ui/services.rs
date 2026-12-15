//! The port menu. The services list is drawn by `psycho/inspector/services.tsx`
//! (`ui::psycho::inspector`).

use crate::app::State;
use rune::{PopupAnchor, PopupItem, PopupMenu, Tx};

pub(crate) fn port_menu_in(
    s: &State,
    slot: crate::features::services::Slot,
    key: (u16, bool),
    address: String,
    anchor: impl Into<PopupAnchor>,
    tx: &mut Tx,
) {
    let Some(target) = s.service_target(slot).cloned() else { return };
    let available = !s.is_demo() && s.service_is_current(slot, &target) && s.services_in(slot).is_available();
    let mut menu = PopupMenu::new();
    if !key.1 {
        menu = menu
            .item(PopupItem::new("http", "Open as HTTP").enabled(available))
            .item(PopupItem::new("https", "Open as HTTPS").enabled(available))
            .separator();
    }
    menu = menu.item(PopupItem::new("copy", "Copy Address"));
    tx.popup_menu(menu, anchor, move |s: &mut State, picked, tx| match picked {
        Some(scheme @ ("http" | "https")) => s.open_service_port_in(slot, &target, key, scheme, tx),
        Some("copy") if s.service_is_current(slot, &target) => tx.copy(address.clone()),
        _ => {}
    });
}
