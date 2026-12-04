//! The desktop viewer runs in its own process so the OS webview owns its event loop.

pub(crate) mod proxy;
mod shortcuts;
pub mod workspace;

use arboard::Clipboard;
use serde::Deserialize;
use shortcuts::{Authorization, Shortcut, ShortcutGate};
use std::io::{Read as _, Write as _};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::rc::Rc;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Fullscreen, Window, WindowBuilder};
use url::Url;
use wry::{NewWindowResponse, WebView, WebViewBuilder};

const MAX_CLIPBOARD: usize = 1 << 20;
const TOOLBAR_HEIGHT: f64 = 42.0;
type Error = Box<dyn std::error::Error>;
type ErrorResult<T> = Result<T, Error>;

pub struct Viewer {
    process: Child,
    commands: ChildStdin,
}

impl Viewer {
    pub fn open(title: &str, port: Option<u16>) -> Result<Self, Error> {
        let mut process = Command::new(std::env::current_exe()?)
            .arg("--desktop-window")
            .arg(title)
            .arg(port.map(|port| port.to_string()).unwrap_or_else(|| "demo".into()))
            .stdin(Stdio::piped())
            .spawn()?;
        let keep_open = process.stdin.take().expect("piped viewer lifetime");
        Ok(Self { process, commands: keep_open })
    }

    pub fn show(&mut self) -> std::io::Result<()> {
        self.commands.write_all(b"f")
    }

    pub fn exited(&mut self) -> std::io::Result<Option<std::process::ExitStatus>> {
        self.process.try_wait()
    }
}

impl Drop for Viewer {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
enum RemoteEvent {
    Ready(bool),
    Clipboard(String),
    Error(String),
    Shortcut(Shortcut),
}

enum ViewerEvent {
    Close,
    Focus,
    Toolbar(String),
    Paste,
    PasteExpired,
    Remote(RemoteEvent),
}

pub fn run(title: &str, port: Option<u16>) -> Result<(), Error> {
    let origin = match port {
        Some(port) => format!("http://127.0.0.1:{port}"),
        None => crate::net::transport::runtime().block_on(proxy::demo_url())?,
    };
    let event_loop = EventLoopBuilder::<ViewerEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title(format!("Desktop — {title}"))
        .with_inner_size(tao::dpi::LogicalSize::new(1000, 690))
        .with_min_inner_size(tao::dpi::LogicalSize::new(750, 500))
        .build(&event_loop)?;

    let closed = event_loop.create_proxy();
    std::thread::spawn(move || {
        let mut stdin = std::io::stdin().lock();
        let mut command = [0];
        while stdin.read_exact(&mut command).is_ok() {
            if command == *b"f" {
                let _ = closed.send_event(ViewerEvent::Focus);
            }
        }
        let _ = closed.send_event(ViewerEvent::Close);
    });
    let remote_events = event_loop.create_proxy();
    let toolbar_events = event_loop.create_proxy();
    let shortcut_gate = Rc::new(ShortcutGate::default());
    let ipc_gate = shortcut_gate.clone();
    let allowed_origin = Url::parse(&origin)?.origin();
    let ipc_origin = allowed_origin.clone();
    let shortcut_script = include_str!("shortcuts.js")
        .replace("__DISCOBOX_MAC__", if cfg!(target_os = "macos") { "true" } else { "false" });
    let remote = WebViewBuilder::new()
        .with_initialization_script(shortcut_script)
        .with_incognito(true)
        .with_url(&origin)
        .with_navigation_handler(move |url| Url::parse(&url).is_ok_and(|url| url.origin() == allowed_origin))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |event| {
            if event.body().len() <= 6 * MAX_CLIPBOARD
                && Url::parse(&event.uri().to_string()).is_ok_and(|url| url.origin() == ipc_origin)
                && let Ok(message) = serde_json::from_str(event.body())
            {
                let event = match message {
                    RemoteEvent::Shortcut(command) => match ipc_gate.consume(command) {
                        Authorization::Accepted if command == Shortcut::Paste => ViewerEvent::Paste,
                        Authorization::Accepted => ViewerEvent::Toolbar(command.command().into()),
                        Authorization::Expired if command == Shortcut::Paste => ViewerEvent::PasteExpired,
                        _ => return,
                    },
                    other => ViewerEvent::Remote(other),
                };
                let _ = remote_events.send_event(event);
            }
        });
    // The remote view's IPC can report status or offer a copy. The trusted toolbar
    // has its own IPC connection for viewer controls.
    let toolbar = WebViewBuilder::new()
        .with_incognito(true)
        .with_html(
            include_str!("toolbar.html")
                .replace("__COMPUTER__", if cfg!(target_os = "macos") { "Mac" } else { "computer" })
                .replace("__MODIFIER__", if cfg!(target_os = "macos") { "⌘" } else { "Ctrl+" }),
        )
        .with_navigation_handler(|url| url == "about:blank" || url.starts_with("data:text/html,"))
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_ipc_handler(move |event| {
            if event.body().len() < 40 {
                let _ = toolbar_events.send_event(ViewerEvent::Toolbar(event.into_body()));
            }
        });
    let (toolbar, remote) = build_views(&window, toolbar, remote)?;
    #[cfg(target_os = "macos")]
    let native_monitor = shortcuts::observe(&window, &remote, shortcut_gate.clone())?;
    #[cfg(not(target_os = "macos"))]
    shortcuts::observe(&window, &remote, shortcut_gate.clone())?;
    let mut clipboard = Clipboard::new().ok();
    let mut connected = false;
    let mut shortcuts = false;
    let mut sync = true;
    let mut copy_requested = false;
    let mut copied: Option<String> = None;
    let mut error: Option<String> = None;

    event_loop.run(move |event, _, flow| {
        #[cfg(target_os = "macos")]
        let _monitor = &native_monitor;
        *flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(ViewerEvent::Close) => {
                *flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => shortcut_gate.clear(),
            Event::UserEvent(ViewerEvent::Focus) => {
                window.set_minimized(false);
                window.set_focus();
            }
            #[cfg(not(target_os = "linux"))]
            Event::WindowEvent { event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }, .. } => {
                let (top, content) = bounds(&window);
                let _ = toolbar.set_bounds(top);
                let _ = remote.set_bounds(content);
            }
            Event::UserEvent(ViewerEvent::Remote(message)) => match message {
                RemoteEvent::Ready(ready) if ready != connected => {
                    connected = ready;
                    error = None;
                    update_status(&toolbar, connected, None);
                }
                RemoteEvent::Error(message) if error.as_ref() != Some(&message) => {
                    update_status(&toolbar, connected, Some(&message));
                    error = Some(message);
                }
                RemoteEvent::Clipboard(value) if value.len() <= MAX_CLIPBOARD => {
                    if (sync || copy_requested)
                        && let Some(clipboard) = &mut clipboard
                    {
                        let _ = clipboard.set_text(value.clone());
                    }
                    copied = Some(value);
                    copy_requested = false;
                }
                _ => {}
            },
            Event::UserEvent(ViewerEvent::PasteExpired) if connected => {
                update_status(&toolbar, connected, Some("The paste shortcut timed out. Press it again."));
            }
            Event::UserEvent(ViewerEvent::Paste) if connected => {
                if let Some(value) = clipboard.as_mut().and_then(|clipboard| clipboard.get_text().ok()) {
                    if value.len() <= MAX_CLIPBOARD {
                        let value = serde_json::to_string(&value).expect("serialize clipboard text");
                        let _ = remote.evaluate_script(&format!("window.discoboxNative.paste({value},{shortcuts})"));
                        let _ = remote.focus();
                        update_status(&toolbar, connected, None);
                    } else {
                        update_status(&toolbar, connected, Some("Paste is limited to 1 MiB of text."));
                    }
                }
            }
            Event::UserEvent(ViewerEvent::Toolbar(command)) => match command.as_str() {
                "copy" | "cut" | "select-all" if connected => {
                    let key = match command.as_str() {
                        "cut" => "x",
                        "select-all" => "a",
                        _ => "c",
                    };
                    if key != "a" {
                        if let (Some(clipboard), Some(value)) = (&mut clipboard, &copied) {
                            let _ = clipboard.set_text(value.clone());
                        }
                        copy_requested = true;
                    }
                    let _ = remote.evaluate_script(&format!("window.discoboxNative.command('{key}',{shortcuts})"));
                    let _ = remote.focus();
                }
                "paste-focus" if connected => {
                    let _ = remote.focus();
                    update_status(
                        &toolbar,
                        connected,
                        Some(if cfg!(target_os = "macos") {
                            "Press ⌘V to paste into the desktop."
                        } else {
                            "Press Ctrl+V to paste into the desktop."
                        }),
                    );
                }
                "shortcuts-on" => shortcuts = true,
                "shortcuts-off" => shortcuts = false,
                "sync" => {
                    sync = !sync;
                    let _ = toolbar.evaluate_script(&format!("window.updateClipboardSync({sync})"));
                }
                "reconnect" => {
                    shortcut_gate.clear();
                    connected = false;
                    copy_requested = false;
                    copied = None;
                    error = None;
                    update_status(&toolbar, false, None);
                    let _ = remote.load_url(&origin);
                }
                "fullscreen" => {
                    let fullscreen = window.fullscreen().is_none().then_some(Fullscreen::Borderless(None));
                    window.set_fullscreen(fullscreen);
                }
                "browser" => {
                    if let Some(port) = port {
                        std::thread::spawn(move || {
                            let _ = open_browser(&format!("http://127.0.0.1:{port}"));
                        });
                    }
                }
                "toolbar-ready" => update_status(&toolbar, connected, error.as_deref()),
                _ => {}
            },
            _ => {}
        }
    });
}

fn update_status(toolbar: &WebView, connected: bool, message: Option<&str>) {
    let text = message.unwrap_or(if connected { "Connected" } else { "Connecting…" });
    let text = serde_json::to_string(text).expect("serialize status");
    let _ = toolbar.evaluate_script(&format!("window.updateDesktopStatus({text},{connected})"));
}

fn open_browser(url: &str) -> std::io::Result<std::process::ExitStatus> {
    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    };
    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");
    command.arg(url).status()
}

#[cfg(target_os = "linux")]
fn build_views(
    window: &Window,
    toolbar: WebViewBuilder<'_>,
    remote: WebViewBuilder<'_>,
) -> wry::Result<(WebView, WebView)> {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;
    use wry::WebViewBuilderExtUnix;

    let layout = window.default_vbox().expect("Tao GTK container");
    let top = gtk::Box::new(gtk::Orientation::Vertical, 0);
    top.set_height_request(TOOLBAR_HEIGHT as i32);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 0);
    layout.pack_start(&top, false, false, 0);
    layout.pack_start(&body, true, true, 0);
    layout.show_all();
    Ok((toolbar.build_gtk(&top)?, remote.build_gtk(&body)?))
}

#[cfg(not(target_os = "linux"))]
fn bounds(window: &Window) -> (wry::Rect, wry::Rect) {
    use tao::dpi::{LogicalPosition, LogicalSize};
    let size = window.inner_size().to_logical::<f64>(window.scale_factor());
    (
        wry::Rect {
            position: LogicalPosition::new(0.0, 0.0).into(),
            size: LogicalSize::new(size.width, TOOLBAR_HEIGHT).into(),
        },
        wry::Rect {
            position: LogicalPosition::new(0.0, TOOLBAR_HEIGHT).into(),
            size: LogicalSize::new(size.width, (size.height - TOOLBAR_HEIGHT).max(1.0)).into(),
        },
    )
}

#[cfg(not(target_os = "linux"))]
fn build_views(
    window: &Window,
    toolbar: WebViewBuilder<'_>,
    remote: WebViewBuilder<'_>,
) -> wry::Result<(WebView, WebView)> {
    let (top, content) = bounds(window);
    Ok((toolbar.with_bounds(top).build_as_child(window)?, remote.with_bounds(content).build_as_child(window)?))
}
