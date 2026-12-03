//! Pair shortcut IPC with a fresh, matching keydown from the native webview host.

use serde::Deserialize;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};
use tao::window::Window;
use wry::WebView;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum Shortcut {
    Copy,
    Cut,
    SelectAll,
    Paste,
}

impl Shortcut {
    fn from_key(key: char) -> Option<Self> {
        match key.to_ascii_lowercase() {
            'c' => Some(Self::Copy),
            'x' => Some(Self::Cut),
            'a' => Some(Self::SelectAll),
            'v' => Some(Self::Paste),
            _ => None,
        }
    }

    pub fn command(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Cut => "cut",
            Self::SelectAll => "select-all",
            Self::Paste => "paste",
        }
    }
}

#[derive(Default)]
pub struct ShortcutGate(Cell<Option<(Shortcut, Instant)>>);

impl ShortcutGate {
    fn observe(&self, key: Option<char>, modifiers_match: bool, repeat: bool) {
        self.clear();
        if modifiers_match
            && !repeat
            && let Some(shortcut) = key.and_then(Shortcut::from_key)
        {
            self.0.set(Some((shortcut, Instant::now())));
        }
    }

    pub fn clear(&self) {
        self.0.set(None);
    }

    pub fn consume(&self, requested: Shortcut) -> bool {
        self.0
            .take()
            .is_some_and(|(observed, time)| observed == requested && time.elapsed() <= Duration::from_millis(300))
    }
}

#[cfg(target_os = "linux")]
pub fn observe(window: &Window, remote: &WebView, gate: Rc<ShortcutGate>) -> super::ErrorResult<()> {
    use gtk::{gdk::ModifierType, prelude::*};
    use tao::platform::unix::WindowExtUnix;
    use wry::WebViewExtUnix;

    let remote = remote.webview();
    let pressed = Rc::new(Cell::new(None));
    let keydown = pressed.clone();
    window.gtk_window().connect_key_press_event(move |window, event| {
        let repeat = keydown.replace(Some(event.hardware_keycode())) == Some(event.hardware_keycode());
        let modifiers = event.state()
            & (ModifierType::CONTROL_MASK
                | ModifierType::SHIFT_MASK
                | ModifierType::MOD1_MASK
                | ModifierType::SUPER_MASK
                | ModifierType::META_MASK);
        let focused = window.focused_widget().is_some_and(|focus| remote.is_focus() || focus.is_ancestor(&remote));
        gate.observe(event.keyval().to_unicode(), focused && modifiers == ModifierType::CONTROL_MASK, repeat);
        gtk::glib::Propagation::Proceed
    });
    window.gtk_window().connect_key_release_event(move |_, event| {
        if pressed.get() == Some(event.hardware_keycode()) {
            pressed.set(None);
        }
        gtk::glib::Propagation::Proceed
    });
    Ok(())
}

#[cfg(target_os = "macos")]
pub fn observe(_: &Window, remote: &WebView, gate: Rc<ShortcutGate>) -> super::ErrorResult<impl Drop + use<>> {
    use block2::RcBlock;
    use objc2::{rc::Retained, runtime::AnyObject};
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventModifierFlags, NSView};
    use std::ptr::NonNull;
    use wry::WebViewExtMacOS;

    struct Monitor(Retained<AnyObject>);
    impl Drop for Monitor {
        fn drop(&mut self) {
            // This token came from addLocalMonitor and is removed on the viewer thread.
            unsafe { NSEvent::removeMonitor(&self.0) };
        }
    }

    let window = remote.ns_window();
    let remote = remote.webview();
    let block = RcBlock::new(move |event: NonNull<NSEvent>| {
        // AppKit supplies a live NSEvent for the duration of this callback.
        let keydown = unsafe { event.as_ref() };
        let remote_view: &NSView = &remote;
        let focused = keydown.windowNumber() == window.windowNumber()
            && window
                .firstResponder()
                .and_then(|responder| responder.downcast::<NSView>().ok())
                .is_some_and(|view| std::ptr::eq(&*view, remote_view) || view.isDescendantOf(remote_view));
        let relevant = NSEventModifierFlags::Command
            | NSEventModifierFlags::Control
            | NSEventModifierFlags::Option
            | NSEventModifierFlags::Shift;
        let key = keydown.charactersIgnoringModifiers().and_then(|key| key.to_string().chars().next());
        gate.observe(
            key,
            focused && keydown.modifierFlags() & relevant == NSEventModifierFlags::Command,
            keydown.isARepeat(),
        );
        event.as_ptr()
    });
    // Return AppKit's original event and keep its monitor registered for the viewer lifetime.
    let monitor = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block) }
        .ok_or("Couldn’t observe native Desktop shortcuts")?;
    Ok(Monitor(monitor))
}

#[cfg(target_os = "windows")]
pub fn observe(_: &Window, remote: &WebView, gate: Rc<ShortcutGate>) -> super::ErrorResult<()> {
    use webview2_com::{AcceleratorKeyPressedEventHandler, Microsoft::Web::WebView2::Win32::*};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use wry::WebViewExtWindows;

    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, event| {
        if let Some(event) = event {
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            let mut key = 0;
            let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
            // WebView2 invokes this callback synchronously for the focused view's native key message.
            unsafe {
                event.KeyEventKind(&mut kind)?;
                if kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN {
                    event.VirtualKey(&mut key)?;
                    event.PhysicalKeyStatus(&mut status)?;
                    let down = |key| GetKeyState(i32::from(key)) < 0;
                    let modifiers = down(VK_CONTROL) && ![VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].into_iter().any(down);
                    gate.observe(char::from_u32(key), modifiers, status.WasKeyDown.as_bool());
                }
            }
        }
        Ok(())
    }));
    // The controller retains the callback until the webview is dropped.
    let mut token = 0;
    unsafe { remote.controller().add_AcceleratorKeyPressed(&handler, &mut token)? };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_fresh_matching_native_chord_authorizes_one_shortcut() {
        let gate = ShortcutGate::default();
        assert!(!gate.consume(Shortcut::Paste));
        gate.observe(Some('c'), true, false);
        assert!(!gate.consume(Shortcut::Paste));
        gate.observe(Some('v'), false, false);
        assert!(!gate.consume(Shortcut::Paste));
        gate.observe(Some('v'), true, true);
        assert!(!gate.consume(Shortcut::Paste));
        gate.observe(Some('r'), true, false);
        assert!(!gate.consume(Shortcut::Paste));
        gate.0.set(Some((Shortcut::Paste, Instant::now() - Duration::from_secs(1))));
        assert!(!gate.consume(Shortcut::Paste));
        gate.observe(Some('V'), true, false);
        assert!(gate.consume(Shortcut::Paste));
        assert!(!gate.consume(Shortcut::Paste));
    }
}
