//! Home fixtures shared by `home_layout` and `home_rules`.

use super::*;

pub(super) fn drawn(s: State, size: (f32, f32)) -> Runtime<State> {
    let mut rt = Runtime::new(s, crate::ui::view, size, Env::new(true, 1.0));
    rt.frame(0.0);
    rt.frame(0.25);
    if let Some(error) = rt.state.psycho.script.error() {
        panic!("script error: {error}");
    }
    rt
}

pub(super) fn has(rt: &Runtime<State>, key: &str) -> bool {
    rt.elements().into_iter().any(|e| e.key.as_deref() == Some(key) && !e.exiting)
}

/// Home with the sidebar hidden, so the window's width is Home's own.
pub(super) fn alone(mut s: State) -> State {
    s.prefs.sidebar_visible = false;
    s
}

/// The demo's terraform-manager (a worker working) and web-manager (a worker working) are active;
/// docs, ops, qa and release (stopped) are quiet.
pub(super) fn six_managers() -> State {
    let mut s = home_ready();
    if let Some(mut h) = s.edit_host_inventory("demo") {
        let manager = h.boxes().iter().find(|b| b.id == "demo-manager").cloned().unwrap();
        let worker = h.boxes().iter().find(|b| b.id == "demo-worker-triage").cloned().unwrap();
        for name in ["web", "docs", "ops", "qa", "release"] {
            let mut m = manager.clone();
            m.id = format!("{name}-manager");
            m.display_name = format!("{name}-manager");
            if name == "release" {
                m.runtime.runtime_state = Some("stopped".into());
            }
            h.boxes_mut().push(m);
        }
        let mut w = worker;
        w.id = "web-worker".into();
        w.display_name = "Build the new shell".into();
        w.parent_sandbox_id = Some("web-manager".into());
        h.boxes_mut().push(w);
    }
    s
}

/// The rect of the text `text` inside the element keyed `key`.
pub(super) fn text_in(rt: &Runtime<State>, key: &str, text: &str) -> [f32; 4] {
    let all = rt.elements();
    let row = all.iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).unwrap_or_else(|| panic!("{key}"));
    all.iter()
        .find(|e| e.path.starts_with(&row.path) && e.text.as_deref() == Some(text))
        .unwrap_or_else(|| panic!("{text:?} in {key}"))
        .rect
}
