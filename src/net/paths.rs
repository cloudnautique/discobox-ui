//! Where discobox keeps things on each OS, matching the Go client (adrg/xdg and
//! `cli/internal/cli/statedir*.go`) so this app and the `discobox` CLI share one setup.

use std::path::PathBuf;

fn env_path(name: &str) -> Option<PathBuf> {
    // adrg/xdg ignores relative values, as the XDG spec asks.
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute())
}

pub fn user_home() -> Option<PathBuf> {
    const HOME_VAR: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env_path(HOME_VAR).or_else(|| dirs::home_dir().filter(|p| p.is_absolute()))
}

fn home() -> PathBuf {
    user_home().unwrap_or_else(std::env::temp_dir)
}

#[cfg(windows)]
fn local_app_data() -> PathBuf {
    env_path("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local"))
}

/// xdg.ConfigHome: `$XDG_CONFIG_HOME`, else `~/.config`, `~/Library/Application Support` on
/// macOS, `%LOCALAPPDATA%` on Windows.
pub fn config_home() -> PathBuf {
    if let Some(p) = env_path("XDG_CONFIG_HOME") {
        return p;
    }
    #[cfg(target_os = "macos")]
    return home().join("Library").join("Application Support");
    #[cfg(windows)]
    return local_app_data();
    #[cfg(not(any(target_os = "macos", windows)))]
    return home().join(".config");
}

/// `<config home>/discobox`: `client.yaml`, `servers.json`, and this app's `desktop.json`.
/// Discobox UI Next uses `<config home>/discobox-ui-next` instead (`brand::CONFIG_DIR`).
pub fn config_dir() -> PathBuf {
    config_home().join(crate::brand::CONFIG_DIR)
}

/// The CLI's state directory: `$XDG_STATE_HOME/discobox/cli`, else `~/.local/state/discobox/cli`
/// (macOS included), `%LOCALAPPDATA%\discobox\cli` on Windows.
pub fn cli_state_dir() -> PathBuf {
    if let Some(p) = env_path("XDG_STATE_HOME") {
        return p.join("discobox").join("cli");
    }
    #[cfg(windows)]
    return local_app_data().join("discobox").join("cli");
    #[cfg(not(windows))]
    return home().join(".local").join("state").join("discobox").join("cli");
}

/// Write a file the way the CLI does: a temporary beside it, then rename, so a reader never
/// sees half of one. `private` makes it 0600 in a 0700 directory.
pub fn write_atomic(path: &std::path::Path, data: &[u8], private: bool) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(std::path::Path::new("."));
    std::fs::create_dir_all(dir)?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));
    }
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("file"),
        std::process::id()
    ));
    std::fs::write(&tmp, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(if private { 0o600 } else { 0o644 }))?;
    }
    let _ = private;
    std::fs::rename(&tmp, path)
}
