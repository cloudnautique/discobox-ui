//! The two windows reaching each other, and the harness window opening from the main one.

use super::*;

thread_local! {
    static MAIN: RefCell<Option<AppHandle<State>>> = const { RefCell::new(None) };
    static HARNESS_WINDOW: RefCell<Option<AppHandle<Settings>>> = const { RefCell::new(None) };
    static WINDOW: RefCell<Option<AppHandle<Settings>>> = const { RefCell::new(None) };
}

/// Connect the two windows. Called once, before the app runs.
pub fn install(main: AppHandle<State>, window: AppHandle<Settings>) {
    MAIN.with(|m| *m.borrow_mut() = Some(main));
    WINDOW.with(|w| *w.borrow_mut() = Some(window));
}

/// Run `f` on the main window's state.
pub(super) fn to_main(f: impl FnOnce(&mut State, &mut Tx) + Send + 'static) {
    MAIN.with(|m| {
        if let Some(h) = m.borrow().as_ref() {
            h.update(f);
        }
    });
}

pub fn install_harness_window(window: AppHandle<Settings>) {
    HARNESS_WINDOW.with(|w| *w.borrow_mut() = Some(window));
}

pub fn hide_harness_window() {
    HARNESS_WINDOW.with(|w| {
        if let Some(h) = w.borrow().as_ref() {
            h.hide();
        }
    });
}

pub fn open_harness_box(target: crate::app::BoxRef) {
    to_main(move |s, _| {
        if s.host(&target.host).is_some_and(|h| h.connection().is_connected() && h.find(&target.id).is_some()) {
            s.select(target);
            MAIN.with(|m| {
                if let Some(handle) = m.borrow().as_ref() {
                    handle.focus();
                }
            });
        }
    });
    hide_harness_window();
}

pub fn new_box_for_harness(host: String, harness: String) {
    to_main(move |s, tx| {
        if s.new_box.is_none() && s.host(&host).is_some_and(|h| h.is_demo() && h.connection().is_connected()) {
            s.open_new_box();
            if s.new_box.as_ref().is_some_and(|d| d.host != host) {
                s.choose_new_box_host(&host);
            }
            if let Some(d) = &mut s.new_box {
                d.harness = harness;
            }
            tx.focus("new-box-repository", false);
        }
        MAIN.with(|m| {
            if let Some(handle) = m.borrow().as_ref() {
                handle.focus();
            }
        });
    });
    hide_harness_window();
}

pub fn open_harness_window(snapshot: Snapshot, host: String, id: String, name: String, source: Option<String>) {
    HARNESS_WINDOW.with(|w| {
        let Some(h) = w.borrow().clone() else { return };
        h.update(move |w: &mut Settings, _| {
            w.load(snapshot);
            w.catalog_host = Some(host);
            w.set_tab(Tab::Harnesses);
            w.open_harness(id, name, source);
        });
        h.open();
        h.show();
        h.focus();
    });
}

/// What *Settings…* on a harness card opens: that harness's management, on the card's computer.
/// None when the computer doesn't list it.
pub fn harness_settings_request(s: &State, host: &str, id: &str) -> Option<(Snapshot, String, String, String)> {
    let name = s.harness.configs(host)?.configs().as_ref()?.iter().find(|c| c.id == id)?.name.clone();
    let snapshot = Snapshot { active_host: Some(host.to_owned()), ..s.settings_snapshot() };
    Some((snapshot, host.to_owned(), id.to_owned(), name))
}

pub fn open_harness_settings(s: &State, host: &str, id: &str) {
    if let Some((snapshot, host, id, name)) = harness_settings_request(s, host, id) {
        open_harness_window(snapshot, host, id, name, None);
    }
}

pub fn open_box_harness(s: &State, target: &crate::app::BoxRef) {
    let Some(b) = s.host(&target.host).and_then(|h| h.find(&target.id)) else { return };
    let Some(id) = &b.config.harness_config_id else { return };
    let name = b.harness_name().unwrap_or_else(|| id.clone());
    open_harness_window(s.settings_snapshot(), target.host.clone(), id.clone(), name, Some(target.id.clone()));
}

pub fn open(s: &State, tab: Option<Tab>) {
    let snapshot = s.settings_snapshot();
    WINDOW.with(|w| {
        let Some(h) = w.borrow().clone() else { return };
        h.update(move |w: &mut Settings, _| {
            w.fit_pending = true;
            w.load(snapshot);
            w.reset_keybinding_drafts();
            if let Some(tab) = tab {
                w.set_tab(tab);
            }
        });
        h.open();
        h.show();
        h.focus();
    });
}

/// Called from the main window's poll: send Settings what changed, while it is showing.
pub fn sync(s: &mut State) {
    if s.take_settings_boxes_ready() {
        // Let Rune request activation while the Settings window can still supply the input serial.
        MAIN.with(|m| {
            if let Some(h) = m.borrow().as_ref() {
                h.open();
            }
        });
        WINDOW.with(|w| {
            if let Some(h) = w.borrow().as_ref() {
                h.close();
            }
        });
        return;
    }
    let handles = [WINDOW.with(|w| w.borrow().clone()), HARNESS_WINDOW.with(|w| w.borrow().clone())];
    if !handles.iter().flatten().any(AppHandle::is_visible) {
        return;
    }
    let snapshot = s.settings_snapshot();
    if s.settings_sent.as_ref() == Some(&snapshot) {
        return;
    }
    s.settings_sent = Some(snapshot.clone());
    for handle in handles.into_iter().flatten() {
        if handle.is_visible() {
            let snapshot = snapshot.clone();
            handle.update(move |w: &mut Settings, _| w.load(snapshot));
        }
    }
}
