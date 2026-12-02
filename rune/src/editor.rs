//! Local editor and CLI discovery, bounded process execution, and platform link registration.

use crate::app::State;
use crate::prefs::Prefs;
use rune::AppHandle;
use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const APP_ID: &str = "ai.discobox.Rune";
pub const SCHEMES: [&str; 3] = ["discobox", "discobox+http", "discobox+https"];

thread_local! {
    static APP: RefCell<Option<AppHandle<State>>> = const { RefCell::new(None) };
}

pub fn install(handle: AppHandle<State>) {
    APP.with(|app| *app.borrow_mut() = Some(handle));
}

pub fn handle() -> Option<AppHandle<State>> {
    APP.with(|app| app.borrow().clone())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Editor {
    VSCode,
    Zed,
}

impl Editor {
    pub const ALL: [Self; 2] = [Self::VSCode, Self::Zed];

    pub fn id(self) -> &'static str {
        match self {
            Self::VSCode => "vscode",
            Self::Zed => "zed",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::VSCode => "VS Code",
            Self::Zed => "Zed",
        }
    }

    fn binary_names(self) -> &'static [&'static str] {
        match self {
            Self::VSCode if cfg!(windows) => &["code.exe", "code.cmd"],
            Self::Zed if cfg!(windows) => &["zed.exe"],
            Self::VSCode => &["code"],
            Self::Zed => &["zed"],
        }
    }

    fn candidate(self, path: PathBuf) -> Option<PathBuf> {
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("app")) {
            let bundle = path.file_name()?.to_str()?;
            let expected = match self {
                Self::VSCode => "Visual Studio Code.app",
                Self::Zed => "Zed.app",
            };
            if !bundle.eq_ignore_ascii_case(expected) {
                return None;
            }
            return executable(path.join(match self {
                Self::VSCode => "Contents/Resources/app/bin/code",
                Self::Zed => "Contents/MacOS/cli",
            }));
        }
        let file = path.file_name()?.to_str()?;
        if self.binary_names().iter().any(|n| file.eq_ignore_ascii_case(n))
            || (self == Self::VSCode && file.eq_ignore_ascii_case("Code.exe"))
        {
            executable(path)
        } else {
            None
        }
    }

    pub fn locate(self, path: PathBuf) -> Option<PathBuf> {
        self.candidate(path)
    }

    pub fn find(self, prefs: &Prefs) -> Option<PathBuf> {
        if let Some(saved) = prefs.editor_apps.get(self.id())
            && let Some(path) = self.candidate(PathBuf::from(saved))
        {
            return Some(path);
        }
        if cfg!(target_os = "macos") {
            let name = match self {
                Self::VSCode => "Visual Studio Code.app",
                Self::Zed => "Zed.app",
            };
            for base in std::iter::once(PathBuf::from("/Applications")).chain(home().map(|h| h.join("Applications"))) {
                if let Some(path) = self.candidate(base.join(name)) {
                    return Some(path);
                }
            }
        }
        let from_path =
            path_dirs().find_map(|dir| self.binary_names().iter().find_map(|name| self.candidate(dir.join(name))));
        if from_path.is_some() {
            return from_path;
        }
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        match self {
            Self::VSCode if cfg!(windows) => local
                .and_then(|base| self.candidate(base.join("Programs/Microsoft VS Code/bin/code.cmd")))
                .or_else(|| {
                    std::env::var_os("ProgramFiles")
                        .map(PathBuf::from)
                        .and_then(|base| self.candidate(base.join("Microsoft VS Code/bin/code.cmd")))
                }),
            Self::Zed if cfg!(windows) => local.and_then(|base| self.candidate(base.join("Programs/Zed/zed.exe"))),
            _ => home()
                .and_then(|h| self.binary_names().iter().find_map(|n| self.candidate(h.join(".local/bin").join(n)))),
        }
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute())
}

fn path_dirs() -> impl Iterator<Item = PathBuf> {
    std::env::var_os("PATH")
        .map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_absolute())
}

fn executable(path: PathBuf) -> Option<PathBuf> {
    let meta = path.metadata().ok()?;
    if !path.is_absolute() || !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return None;
        }
    }
    Some(path)
}

pub fn valid_cli(path: PathBuf) -> Option<PathBuf> {
    let name = path.file_name()?.to_str()?;
    if !name.eq_ignore_ascii_case(if cfg!(windows) { "discobox.exe" } else { "discobox" }) {
        return None;
    }
    let path = executable(path)?;
    if std::env::current_exe().ok().and_then(|p| p.canonicalize().ok()) == path.canonicalize().ok() {
        return None;
    }
    Some(path)
}

pub fn find_cli(prefs: &Prefs) -> Option<PathBuf> {
    let name = if cfg!(windows) { "discobox.exe" } else { "discobox" };
    prefs.editor_discobox_cli.as_ref().and_then(|p| valid_cli(p.into())).or_else(|| {
        path_dirs()
            .chain(home().map(|h| h.join(".local/bin")))
            .chain([PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/usr/local/bin")])
            .find_map(|dir| valid_cli(dir.join(name)))
    })
}

pub fn ssh_configured(prefs: &Prefs) -> bool {
    let state =
        std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).or_else(|| home().map(|h| h.join(".local/state")));
    prefs.editor_ssh_configured
        || state
            .and_then(|dir| std::fs::read_to_string(dir.join("discobox/cli/ssh/include-preference")).ok())
            .is_some_and(|value| value.trim() == "enabled")
}

pub fn arguments(editor: Editor, launcher: &Path, endpoint: &str, project: &str, box_id: &str) -> Vec<OsString> {
    let mut args: Vec<OsString> =
        ["--auto-start-server=false", "--server", endpoint, "--project", project, "tools", editor.id(), "--program"]
            .into_iter()
            .map(Into::into)
            .collect();
    args.push(launcher.as_os_str().to_owned());
    args.push(format!("discobox:///{box_id}").into());
    args
}

fn allowed_env(name: &OsStr) -> bool {
    let Some(name) = name.to_str() else { return false };
    let name = if cfg!(windows) { name.to_ascii_uppercase() } else { name.into() };
    matches!(
        name.as_str(),
        "HOME"
            | "USER"
            | "LOGNAME"
            | "SHELL"
            | "PATH"
            | "TMPDIR"
            | "LANG"
            | "SSH_AUTH_SOCK"
            | "DISPLAY"
            | "WAYLAND_DISPLAY"
            | "DBUS_SESSION_BUS_ADDRESS"
            | "APPDATA"
            | "LOCALAPPDATA"
            | "USERPROFILE"
            | "SYSTEMROOT"
            | "WINDIR"
            | "COMSPEC"
            | "PATHEXT"
            | "TEMP"
            | "TMP"
    ) || name.starts_with("LC_")
        || name.starts_with("XDG_")
}

struct OutputFile(PathBuf);

impl Drop for OutputFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn run_cli(path: &Path, args: &[OsString], relays: &str) -> Result<(bool, String), String> {
    let capture =
        std::env::temp_dir().join(format!("discobox-editor-{}-{:016x}", std::process::id(), rand::random::<u64>()));
    let mut options = OpenOptions::new();
    options.create_new(true).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut reader = options.open(&capture).map_err(|e| e.to_string())?;
    let _cleanup = OutputFile(capture);
    let writer = || reader.try_clone().map(Stdio::from).map_err(|e| e.to_string());
    let mut command = Command::new(path);
    command
        .args(args)
        .env_clear()
        .envs(std::env::vars_os().filter(|(k, _)| allowed_env(k)))
        .stdin(Stdio::null())
        .stdout(writer()?)
        .stderr(writer()?);
    if let Some(home) = home() {
        command.current_dir(home);
    }
    if !relays.is_empty() {
        command.env("DISCOBOX_IROH_RELAY_URLS", relays);
    }
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err("The Discobox CLI timed out. Check the editor before trying again.".into());
        }
        std::thread::sleep(Duration::from_millis(40));
    };
    let len = reader.metadata().map_err(|e| e.to_string())?.len();
    reader.seek(SeekFrom::Start(len.saturating_sub(8192))).map_err(|e| e.to_string())?;
    let mut buffer = Vec::new();
    reader.take(8192).read_to_end(&mut buffer).map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&buffer).trim().to_string();
    Ok((
        status.success(),
        if text.is_empty() && !status.success() { format!("Discobox exited with {status}.") } else { text },
    ))
}

#[cfg(target_os = "linux")]
pub fn register_linux() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| home().map(|h| h.join(".local/share")))
        .ok_or_else(|| "Couldn’t find the user’s applications directory.".to_string())?;
    let path = exe
        .to_str()
        .filter(|p| !p.contains(['\n', '\r']))
        .ok_or_else(|| "The Discobox executable path cannot be registered.".to_string())?;
    let mut escaped = String::new();
    for ch in path.chars() {
        if matches!(ch, '"' | '`' | '$' | '\\') {
            // Desktop entry string escaping runs before Exec argument unquoting.
            escaped.push_str(if ch == '\\' { "\\\\\\" } else { "\\\\" });
        }
        if ch == '%' {
            escaped.push('%');
        }
        escaped.push(ch);
    }
    let file = format!("{APP_ID}.desktop");
    let types = SCHEMES.map(|scheme| format!("x-scheme-handler/{scheme}"));
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Discobox (Rune)\nExec=\"{escaped}\" %u\nTerminal=false\nMimeType={};\n",
        types.join(";")
    );
    crate::net::paths::write_atomic(&root.join("applications").join(&file), entry.as_bytes(), false)
        .map_err(|e| e.to_string())?;
    for content_type in types {
        let status =
            Command::new("xdg-mime").args(["default", &file, &content_type]).status().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!("Couldn’t set the default link handler for {content_type}."));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_is_one_argument_and_app_credentials_are_excluded() {
        let launcher = Path::new("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code");
        let args = arguments(Editor::VSCode, launcher, "https://computer.test", "project", "sbx_demo");
        assert_eq!(args[0], "--auto-start-server=false");
        assert_eq!(args[7], "--program");
        assert_eq!(args[8], launcher.as_os_str());
        assert_eq!(args[9], "discobox:///sbx_demo");
        assert!(allowed_env(OsStr::new("SSH_AUTH_SOCK")));
        assert!(allowed_env(OsStr::new("LC_MESSAGES")));
        assert!(!allowed_env(OsStr::new("DISCOBOX_API_TOKEN")));
        assert!(!allowed_env(OsStr::new("GH_TOKEN")));
    }
}
