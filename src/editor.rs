//! Local editor and CLI discovery, bounded process execution, and platform link registration.

use crate::app::State;
use crate::net::endpoint::{Endpoint, platform_default};
use crate::net::iroh::IrohOptions;
use crate::net::paths::{cli_state_dir, user_home};
use crate::prefs::Prefs;
use rune::AppHandle;
use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::fs::File;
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

    #[cfg(not(target_os = "macos"))]
    fn binary_names(self) -> &'static [&'static str] {
        match self {
            Self::VSCode if cfg!(windows) => &["code.exe", "code.cmd"],
            Self::Zed if cfg!(windows) => &["zed.exe"],
            Self::VSCode => &["code"],
            Self::Zed => &["zed"],
        }
    }

    #[cfg(target_os = "macos")]
    fn bundle_id(self) -> &'static str {
        match self {
            Self::VSCode => "com.microsoft.VSCode",
            Self::Zed => "dev.zed.Zed",
        }
    }

    #[cfg(target_os = "macos")]
    pub fn locate(self, path: PathBuf) -> Option<PathBuf> {
        use objc2_foundation::{NSBundle, NSString, NSURL};

        if !path.is_absolute() {
            return None;
        }
        let url = NSURL::fileURLWithPath(&NSString::from_str(path.to_str()?));
        let id = NSBundle::bundleWithURL(&url)?.bundleIdentifier()?;
        if !id.isEqualToString(&NSString::from_str(self.bundle_id())) {
            return None;
        }
        executable(path.join(match self {
            Self::VSCode => "Contents/Resources/app/bin/code",
            Self::Zed => "Contents/MacOS/cli",
        }))
    }

    #[cfg(not(target_os = "macos"))]
    pub fn locate(self, path: PathBuf) -> Option<PathBuf> {
        let file = path.file_name()?.to_str()?;
        if self.binary_names().iter().any(|n| file.eq_ignore_ascii_case(n)) { executable(path) } else { None }
    }

    #[cfg(target_os = "macos")]
    fn find_installed(self) -> Option<PathBuf> {
        use objc2_app_kit::NSWorkspace;
        use objc2_foundation::NSString;

        let url = NSWorkspace::sharedWorkspace()
            .URLForApplicationWithBundleIdentifier(&NSString::from_str(self.bundle_id()))?;
        self.locate(PathBuf::from(url.path()?.to_string()))
    }

    #[cfg(not(target_os = "macos"))]
    fn find_installed(self) -> Option<PathBuf> {
        let from_path =
            path_dirs().find_map(|dir| self.binary_names().iter().find_map(|name| self.locate(dir.join(name))));
        if from_path.is_some() {
            return from_path;
        }
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        match self {
            Self::VSCode if cfg!(windows) => {
                local.and_then(|base| self.locate(base.join("Programs/Microsoft VS Code/bin/code.cmd"))).or_else(|| {
                    std::env::var_os("ProgramFiles")
                        .map(PathBuf::from)
                        .and_then(|base| self.locate(base.join("Microsoft VS Code/bin/code.cmd")))
                })
            }
            Self::Zed if cfg!(windows) => local.and_then(|base| self.locate(base.join("Programs/Zed/zed.exe"))),
            _ => user_home()
                .and_then(|h| self.binary_names().iter().find_map(|n| self.locate(h.join(".local/bin").join(n)))),
        }
    }

    pub fn find(self, prefs: &Prefs) -> Option<PathBuf> {
        prefs.editor_apps.get(self.id()).and_then(|p| self.locate(p.into())).or_else(|| self.find_installed())
    }
}

fn path_dirs() -> impl Iterator<Item = PathBuf> {
    std::env::var_os("PATH")
        .map(|value| std::env::split_paths(&value).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.is_absolute())
}

fn cli_fallback_dirs(home: Option<&Path>) -> impl Iterator<Item = PathBuf> {
    home.map(|dir| dir.join(".local/bin"))
        .into_iter()
        .chain(["/opt/homebrew/bin", "/usr/local/bin"].into_iter().filter(|_| cfg!(unix)).map(PathBuf::from))
}

#[cfg(unix)]
fn launch_path(path: impl Iterator<Item = PathBuf>, home: Option<&Path>) -> Result<OsString, String> {
    let mut dirs = Vec::new();
    for dir in path.chain(cli_fallback_dirs(home)).chain(["/usr/bin", "/bin"].map(PathBuf::from)) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    std::env::join_paths(dirs).map_err(|e| e.to_string())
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
    cli_candidates(prefs).into_iter().next()
}

pub fn cli_candidates(prefs: &Prefs) -> Vec<PathBuf> {
    let home = user_home();
    ordered_cli_candidates(prefs.editor_discobox_cli.as_deref(), path_dirs().chain(cli_fallback_dirs(home.as_deref())))
}

fn ordered_cli_candidates(saved: Option<&str>, paths: impl Iterator<Item = PathBuf>) -> Vec<PathBuf> {
    let name = if cfg!(windows) { "discobox.exe" } else { "discobox" };
    let mut candidates = Vec::new();
    for path in saved.map(PathBuf::from).into_iter().chain(paths.map(|dir| dir.join(name))).filter_map(valid_cli) {
        if !candidates.contains(&path) {
            candidates.push(path);
        }
    }
    candidates
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CliFailure {
    ResponseDecode,
    UnsupportedTool,
    Other,
}

pub fn classify_cli_failure(detail: &str) -> CliFailure {
    let detail = detail.to_ascii_lowercase();
    if detail.contains("decode response") || detail.contains("unexpected field") {
        CliFailure::ResponseDecode
    } else if detail.contains("unknown command") || detail.contains("unknown flag") {
        CliFailure::UnsupportedTool
    } else {
        CliFailure::Other
    }
}

pub fn cli_failure_detail(editor: Editor, cli: &Path, candidates: &[PathBuf], detail: &str) -> String {
    format_cli_failure(editor, cli, candidates, client_version(cli).as_deref(), detail)
}

pub(crate) fn format_cli_failure(
    editor: Editor,
    cli: &Path,
    candidates: &[PathBuf],
    version: Option<&str>,
    detail: &str,
) -> String {
    let advice = match classify_cli_failure(detail) {
        CliFailure::ResponseDecode => {
            format!("The Discobox CLI at {} is older than the server. Update it and try again.\n\n", cli.display())
        }
        CliFailure::UnsupportedTool => {
            format!("Update the Discobox CLI to a version that supports tools {}.\n\n", editor.id())
        }
        CliFailure::Other => String::new(),
    };
    let mut text = format!(
        "{advice}Discobox CLI used\n{}\n{}\n\n{detail}",
        cli.display(),
        version.unwrap_or("Client version unavailable.")
    );
    let mut others = candidates.iter().filter(|candidate| *candidate != cli).peekable();
    if others.peek().is_some() {
        use std::fmt::Write;
        text.push_str("\n\nOther Discobox CLI candidates in search order");
        for path in others {
            let _ = write!(text, "\n{}", path.display());
        }
    }
    text
}

fn client_version(cli: &Path) -> Option<String> {
    let probe = |args: &[&str]| {
        let args: Vec<OsString> = args.iter().map(Into::into).collect();
        let (true, output) = run_cli_for(cli, &args, "", Duration::from_secs(2)).ok()? else { return None };
        output
            .lines()
            .map(str::trim)
            .find(|line| {
                line.strip_prefix("client version ")
                    .or_else(|| line.strip_prefix("discobox version "))
                    .is_some_and(|version| !version.trim().is_empty())
            })
            .map(str::to_owned)
    };
    // Older CLIs may only support --version. A reserved loopback port keeps
    // that fallback local even if the CLI also tries to report the server version.
    probe(&["version", "--client"]).or_else(|| probe(&["--server", "http://127.0.0.1:0", "--version"]))
}

pub fn ssh_configured(prefs: &Prefs) -> bool {
    prefs.editor_ssh_configured
        || std::fs::read_to_string(cli_state_dir().join("ssh/include-preference"))
            .is_ok_and(|value| value.trim() == "enabled")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub address: String,
    pub remote: bool,
    pub relays: String,
    pub direct_only: bool,
}

impl Server {
    pub fn new(endpoint: &Endpoint, address: Option<&str>, iroh: &IrohOptions) -> Self {
        let form = match (endpoint, platform_default()) {
            (Endpoint::Unix(path), Endpoint::Unix(default)) if resolved_path(path) == resolved_path(&default) => {
                Some("unix://")
            }
            (Endpoint::Npipe(pipe), Endpoint::Npipe(default)) if pipe.eq_ignore_ascii_case(&default) => {
                Some("npipe://")
            }
            _ => address.map(str::trim),
        };
        let remote = endpoint.is_remote_peer();
        Self {
            address: form.map_or_else(|| endpoint.address(), str::to_owned),
            remote,
            relays: if remote { iroh.relays.join(",") } else { String::new() },
            direct_only: remote && iroh.direct_only,
        }
    }
}

// A default socket may not exist yet. Resolve symlinks in the existing part of its path.
fn resolved_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => resolved_path(parent).join(name),
        _ => path.to_path_buf(),
    })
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
            | "XDG_STATE_HOME"
            | "XDG_CONFIG_HOME"
            | "XDG_CACHE_HOME"
            | "XDG_RUNTIME_DIR"
            | "XDG_DATA_HOME"
    ) || name.starts_with("LC_")
        || (cfg!(target_os = "linux")
            && matches!(name.as_str(), "DISPLAY" | "WAYLAND_DISPLAY" | "DBUS_SESSION_BUS_ADDRESS"))
        || (cfg!(windows)
            && matches!(
                name.as_str(),
                "APPDATA"
                    | "LOCALAPPDATA"
                    | "USERPROFILE"
                    | "SYSTEMROOT"
                    | "WINDIR"
                    | "COMSPEC"
                    | "PATHEXT"
                    | "TEMP"
                    | "TMP"
            ))
}

fn output_tail(mut reader: File) -> std::io::Result<String> {
    let len = reader.metadata()?.len();
    reader.seek(SeekFrom::Start(len.saturating_sub(8192)))?;
    let mut buffer = Vec::new();
    reader.take(8192).read_to_end(&mut buffer)?;
    Ok(String::from_utf8_lossy(&buffer).trim().to_string())
}

/// Spawns the CLI, waiting out `ETXTBSY` ("Text file busy"). Linux refuses to execute a file while any
/// process holds it open for writing, and a process forked on another thread while a file is being
/// written inherits that descriptor until it execs: so a CLI that was just installed or replaced
/// (or, in tests, a script just written) can be refused for the few microseconds the stray child
/// takes to exec. It is the file, not the CLI, that is briefly busy; a second try is the fix the
/// kernel's own documentation gives. Bounded, so a file that stays open for writing still fails.
fn spawn_when_not_busy(command: &mut Command) -> std::io::Result<std::process::Child> {
    let deadline = Instant::now() + Duration::from_secs(1);
    loop {
        match command.spawn() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            result => return result,
        }
    }
}

pub fn run_cli(path: &Path, args: &[OsString], relays: &str) -> Result<(bool, String), String> {
    run_cli_for(path, args, relays, Duration::from_secs(60))
}

fn run_cli_for(path: &Path, args: &[OsString], relays: &str, timeout: Duration) -> Result<(bool, String), String> {
    // A launcher can inherit the streams. Use files so reading the CLI's output never waits
    // for the editor to close them, and give stderr its own capture on failure.
    let stdout = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    let stderr = tempfile::NamedTempFile::new().map_err(|e| e.to_string())?;
    let mut command = Command::new(path);
    command
        .args(args)
        .env_clear()
        .envs(std::env::vars_os().filter(|(k, _)| allowed_env(k)))
        .stdin(Stdio::null())
        .stdout(stdout.reopen().map_err(|e| e.to_string())?)
        .stderr(stderr.reopen().map_err(|e| e.to_string())?);
    let home = user_home();
    if let Some(home) = &home {
        let key = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
        command.env(key, home).current_dir(home);
    }
    #[cfg(unix)]
    command.env("PATH", launch_path(path_dirs(), home.as_deref())?);
    if !relays.is_empty() {
        command.env("DISCOBOX_IROH_RELAY_URLS", relays);
    }
    let mut child = spawn_when_not_busy(&mut command).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(40)),
            result => {
                let _ = child.kill();
                let _ = child.wait();
                if let Err(error) = result {
                    return Err(error.to_string());
                }
                let message = "The Discobox CLI timed out. Check the editor before trying again.";
                return match output_tail(stderr.into_file()) {
                    Ok(detail) if !detail.is_empty() => Err(format!("{message}\n\n{detail}")),
                    _ => Err(message.into()),
                };
            }
        }
    };
    let success = status.success();
    let text = if success {
        output_tail(stdout.into_file()).map_err(|e| e.to_string())?
    } else {
        let detail = output_tail(stderr.into_file()).map_err(|e| e.to_string())?;
        if detail.is_empty() {
            let detail = output_tail(stdout.into_file()).map_err(|e| e.to_string())?;
            if detail.is_empty() {
                match status.code() {
                    Some(code) => format!("Discobox exited with status {code}."),
                    None => format!("Discobox exited with {status}."),
                }
            } else {
                detail
            }
        } else {
            detail
        }
    };
    Ok((success, text))
}

#[cfg(target_os = "linux")]
pub fn register_linux() -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| user_home().map(|h| h.join(".local/share")))
        .ok_or_else(|| "Couldn’t find the user’s applications directory.".to_string())?;
    let types = SCHEMES.map(|scheme| format!("x-scheme-handler/{scheme}"));
    let file = format!("{APP_ID}.desktop");
    write_linux_entry(&exe, &root, &file, &types)?;
    for content_type in types {
        let status =
            Command::new("xdg-mime").args(["default", &file, &content_type]).status().map_err(|e| e.to_string())?;
        if !status.success() {
            return Err(format!("Couldn’t set the default link handler for {content_type}."));
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn write_linux_entry(exe: &Path, root: &Path, file: &str, types: &[String]) -> Result<(), String> {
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
    let icon = root.join("icons/hicolor/512x512/apps").join(format!("{APP_ID}.png"));
    crate::net::paths::write_atomic(&icon, crate::app_icon::PNG, false).map_err(|e| e.to_string())?;
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName=Discobox (Rune)\nIcon={APP_ID}\nExec=\"{escaped}\" %u\nTerminal=false\nMimeType={};\n",
        types.join(";")
    );
    crate::net::paths::write_atomic(&root.join("applications").join(file), entry.as_bytes(), false)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_cli_compatibility_errors_without_confusing_the_separator_hint() {
        let hint = "a command goes after --: discobox tools vscode -- discobox:///sbx_demo";
        let cases = [
            (
                format!(
                    "decode response: decode ListSandboxesBody: decode SandboxRuntime: unexpected field \"startedFrom\"\n{hint}"
                ),
                CliFailure::ResponseDecode,
            ),
            ("Unexpected field \"startedFrom\"".into(), CliFailure::ResponseDecode),
            ("Decode response: unexpected Content-Type".into(), CliFailure::ResponseDecode),
            ("unknown command \"vscode\"".into(), CliFailure::UnsupportedTool),
            ("unknown flag: --program".into(), CliFailure::UnsupportedTool),
            (hint.into(), CliFailure::Other),
            ("dial unix: connection refused".into(), CliFailure::Other),
        ];
        for (detail, expected) in cases {
            assert_eq!(classify_cli_failure(&detail), expected, "{detail}");
        }
    }

    #[test]
    fn compatibility_detail_identifies_the_cli_and_lists_other_candidates() {
        let used = PathBuf::from("/usr/local/bin/discobox");
        let alternative = PathBuf::from("/opt/homebrew/bin/discobox");
        let candidates = [used.clone(), alternative.clone()];
        let error = format_cli_failure(
            Editor::VSCode,
            &used,
            &candidates,
            Some("client version v0.19.0"),
            "decode response: unexpected field \"startedFrom\"",
        );
        assert!(error.starts_with(&format!("The Discobox CLI at {} is older than the server.", used.display())));
        assert!(error.contains(&format!("Discobox CLI used\n{}\nclient version v0.19.0", used.display())));
        assert!(error.contains("decode response: unexpected field"));
        assert!(error.ends_with(&format!("Other Discobox CLI candidates in search order\n{}", alternative.display())));
        let error = format_cli_failure(Editor::Zed, &used, &[], None, "unknown flag: --program");
        assert!(error.starts_with("Update the Discobox CLI to a version that supports tools zed."));
        assert!(error.contains("Client version unavailable."));
    }

    #[cfg(unix)]
    #[test]
    fn cli_candidates_keep_saved_path_and_search_order() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let paths = ["saved", "path-first", "path-second", ".local/bin", "homebrew", "local"]
            .map(|name| temp.path().join(name));
        let executables = paths.each_ref().map(|dir| {
            std::fs::create_dir_all(dir).unwrap();
            let cli = dir.join("discobox");
            std::fs::write(&cli, "").unwrap();
            std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o700)).unwrap();
            cli
        });
        let search = paths[1..].iter().cloned().chain([paths[2].clone(), paths[0].clone()]);
        let candidates = ordered_cli_candidates(executables[0].to_str(), search);
        assert_eq!(candidates, executables);
    }

    #[cfg(unix)]
    #[test]
    fn probes_client_version_and_falls_back_for_older_cli() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let cli = temp.path().join("discobox");
        std::fs::write(
            &cli,
            "#!/bin/sh\n[ \"$*\" = 'version --client' ] || exit 1\nprintf 'client version v0.20.1\n'\n",
        )
        .unwrap();
        std::fs::set_permissions(&cli, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(client_version(&cli).as_deref(), Some("client version v0.20.1"));

        std::fs::write(
            &cli,
            "#!/bin/sh\n[ \"$*\" = '--server http://127.0.0.1:0 --version' ] || exit 1\nprintf 'discobox version v0.19.0\nserver version unavailable\n'\n",
        )
        .unwrap();
        assert_eq!(client_version(&cli).as_deref(), Some("discobox version v0.19.0"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_desktop_entry_registers_the_embedded_icon() {
        let root = tempfile::tempdir().unwrap();
        let file = format!("{APP_ID}.desktop");
        let types = SCHEMES.map(|scheme| format!("x-scheme-handler/{scheme}"));
        write_linux_entry(Path::new("/opt/Discobox (Rune)/discobox"), root.path(), &file, &types).unwrap();

        let entry = std::fs::read_to_string(root.path().join("applications").join(file)).unwrap();
        assert!(entry.lines().any(|line| line == format!("Icon={APP_ID}")));
        let icon = root.path().join("icons/hicolor/512x512/apps").join(format!("{APP_ID}.png"));
        assert_eq!(std::fs::read(icon).unwrap(), crate::app_icon::PNG);
    }

    const PEER: &str = "d1-dtztd73-fe72z95-54a1b3e-nfj0xh3-dw4rebf-6ep2hhn-ebaqm88-eewbp0v";

    #[test]
    fn editor_cli_arguments_match_the_connection_profile() {
        let remote = format!("iroh://{PEER}?addr=192.0.2.1%3A4433");
        let peer = format!("discobox://{PEER}?addr=192.0.2.1:4433");
        let custom_socket = "unix:///tmp/Box%20%23%20Custom/server.sock";
        let cases = [
            (custom_socket, custom_socket, false),
            (remote.as_str(), remote.as_str(), true),
            (peer.as_str(), peer.as_str(), true),
            ("discobox+https://example.test:9443", "discobox+https://example.test:9443", false),
            ("https://Example.test/", "https://Example.test/", false),
        ];
        let launcher = Path::new("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code");
        let iroh = IrohOptions { relays: vec!["https://relay.test".into()], direct_only: true, identity: None };
        for (profile, expected, remote) in cases {
            let endpoint = Endpoint::parse(profile).unwrap();
            let server = Server::new(&endpoint, Some(profile), &iroh);
            assert_eq!(
                arguments(Editor::VSCode, launcher, &server.address, "p_current", "sbx_demo"),
                [
                    OsStr::new("--auto-start-server=false"),
                    OsStr::new("--server"),
                    OsStr::new(expected),
                    OsStr::new("--project"),
                    OsStr::new("p_current"),
                    OsStr::new("tools"),
                    OsStr::new("vscode"),
                    OsStr::new("--program"),
                    launcher.as_os_str(),
                    OsStr::new("discobox:///sbx_demo"),
                ],
            );
            assert_eq!(server.remote, remote);
            assert_eq!(server.direct_only, remote);
            assert_eq!(server.relays, if remote { "https://relay.test" } else { "" });
        }
    }

    #[test]
    fn passes_the_default_local_endpoint_in_shorthand() {
        let endpoint = platform_default();
        let full = endpoint.address();
        let expected = if cfg!(windows) { "npipe://" } else { "unix://" };
        for address in [None, Some(full.as_str()), Some(expected)] {
            let server = Server::new(&endpoint, address, &IrohOptions::default());
            let args = arguments(
                Editor::Zed,
                Path::new("/Applications/Zed.app/Contents/MacOS/cli"),
                &server.address,
                "p_local",
                "sbx_local",
            );
            assert_eq!(args[2], expected);
            assert_eq!(args[4], "p_local");
            assert_eq!(args[6], "zed");
            assert_eq!(args[9], "discobox:///sbx_local");
        }
    }

    #[test]
    fn inherits_cli_state_and_shell_settings_without_app_credentials() {
        for allowed in ["HOME", "PATH", "SSH_AUTH_SOCK", "LC_MESSAGES", "XDG_CONFIG_HOME", "XDG_STATE_HOME"] {
            assert!(allowed_env(OsStr::new(allowed)), "{allowed}");
        }
        for excluded in ["DISCOBOX_SERVER", "DISCOBOX_API_TOKEN", "DISCOBOX_IROH_RELAY_URLS", "GH_TOKEN", "XDG_EXTRA"] {
            assert!(!allowed_env(OsStr::new(excluded)), "{excluded}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn minimal_gui_path_keeps_existing_tools_and_finds_homebrew_and_ssh() {
        let inherited = ["/usr/bin", "/bin"].map(PathBuf::from);
        let path = launch_path(inherited.into_iter(), Some(Path::new("/home/person"))).unwrap();
        assert_eq!(
            std::env::split_paths(&path).collect::<Vec<_>>(),
            ["/usr/bin", "/bin", "/home/person/.local/bin", "/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from),
        );
    }

    #[cfg(unix)]
    #[test]
    fn cli_failure_surfaces_stderr_and_peer_lookup_reads_stdout() {
        let shell = Path::new("/bin/sh");
        let run = |script: &str| run_cli(shell, &["-c".into(), script.into()], "").unwrap();
        assert_eq!(
            run("printf 'failed to resolve the VS Code launcher' >&2; printf 'unrelated output'; exit 2"),
            (false, "failed to resolve the VS Code launcher".into()),
        );
        assert_eq!(run("printf 'peer-id'; printf 'warning' >&2"), (true, "peer-id".into()));
        assert_eq!(run("printf 'stdout-only error'; exit 3"), (false, "stdout-only error".into()));
        assert_eq!(run("exit 5"), (false, "Discobox exited with status 5.".into()));
    }

    #[cfg(unix)]
    #[test]
    fn timed_out_cli_keeps_stderr() {
        let args = ["-c".into(), "printf 'still trying the relay' >&2; exec /bin/sleep 30".into()];
        let error = run_cli_for(Path::new("/bin/sh"), &args, "", Duration::from_secs(1)).unwrap_err();
        assert!(error.starts_with("The Discobox CLI timed out."));
        assert!(error.ends_with("still trying the relay"));
    }
}
