use super::*;

/// The agent's edited files, read out of the Getting started box before it is archived, waiting
/// for the manager to run so they can be copied in. Both ways of making a manager end with them.
///
/// The files sit in a private temporary folder that goes away when the last copy of this value is
/// dropped, whichever way the copy ended (or never started).
#[derive(Clone, Debug)]
pub struct Staged {
    dir: Arc<std::sync::Mutex<Option<tempfile::TempDir>>>,
    path: std::path::PathBuf,
    /// Relative paths, in the layout of the manager's repository.
    pub(in crate::features::onboarding) files: Vec<String>,
}

impl Staged {
    pub fn new(dir: tempfile::TempDir, files: Vec<String>) -> Self {
        let path = dir.path().to_path_buf();
        Self { dir: Arc::new(std::sync::Mutex::new(Some(dir))), path, files }
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Stops the folder removing itself, for files the person still needs: a copy that failed.
    pub fn keep(&self) -> std::path::PathBuf {
        if let Some(dir) = self.dir.lock().ok().and_then(|mut d| d.take()) {
            return dir.keep();
        }
        self.path.clone()
    }
}

impl PartialEq for Staged {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.files == other.files
    }
}

pub struct FilesReply {
    pub(super) host: String,
    pub(super) generation: u64,
    /// The manager the upload was for, the conversation that made it, and the files, so the
    /// answer lands only there, and a failed upload for a conversation that was left keeps them.
    pub(super) manager: BoxRef,
    pub(super) attempt: u64,
    pub(super) staged: Staged,
    pub(super) result: Result<usize>,
}

/// A path the agent listed, only when it stays inside the repository.
///
/// The agent's box is Linux and its paths use `/`, but they are joined onto a folder on *this*
/// computer, so anything this platform would read as more than a plain name is refused: a
/// backslash or a drive (`C:`) on Windows, a NUL or control character anywhere, and any component
/// that is not an ordinary file name once the platform has parsed the path.
pub(super) fn safe_relative(path: &str) -> Option<&str> {
    copy_problem(path).is_none().then(|| path.trim().trim_start_matches("./"))
}

/// Why a file the agent edited is not copied to the manager's repository, in words that follow
/// the path: it isn't a plain path inside it, or it is in a place that can run or rewrite things
/// behind the person's back (`.git`, where hooks and the repository's own settings live, and
/// `.github/workflows`, which GitHub runs with the repository's secrets).
pub fn copy_problem(path: &str) -> Option<&'static str> {
    use std::path::Component;
    let p = path.trim().trim_start_matches("./");
    let plain = !p.is_empty()
        && !p.starts_with('/')
        && !p.chars().any(|c| c.is_control() || c == '\\' || c == ':')
        && p.split('/').all(|c| !c.is_empty() && c != ".." && c != ".")
        && std::path::Path::new(p).components().all(|c| matches!(c, Component::Normal(_)));
    if !plain {
        return Some("is not a plain path inside the repository.");
    }
    let parts: Vec<String> = p.split('/').map(str::to_ascii_lowercase).collect();
    if parts.iter().any(|c| c == ".git") {
        return Some("is inside .git, which Discobox never writes to.");
    }
    if parts.windows(2).any(|w| w[0] == ".github" && w[1] == "workflows") {
        return Some("is a GitHub workflow, which Discobox doesn’t copy: it would run with the repository’s secrets.");
    }
    None
}

/// Reads the agent's edited files out of its box into a local folder, keeping their layout.
///
/// Every file the proposal lists is copied whole, byte for byte; if any can't be (it isn't a plain
/// path, can't be read, changed while it was read, or isn't a regular file) the whole staging
/// fails with the name of that file, so a manager is never made from a partial or altered set.
pub(super) async fn stage_files(access: Access, files: &[String]) -> Result<Option<Staged>> {
    use crate::client::ClientError;
    let dir = stage_dir()?;
    let mut kept = Vec::new();
    for listed in files {
        let name = safe_relative(listed).ok_or_else(|| {
            ClientError::new(format!(
                "{} {}",
                crate::activity::clean_text(listed, 120),
                copy_problem(listed).unwrap_or("is not a plain path inside the repository.")
            ))
        })?;
        let fail = |why: &str| ClientError::new(format!("Couldn’t read {name} from the Getting started task: {why}"));
        let remote = format!("{FILES_DIR}/{name}");
        // Every folder on the way is checked to be one: a link there could carry the file into a
        // place the path says it isn't, `.git` among them (sec:t28).
        let mut folder = String::new();
        for part in name.split('/').take(name.split('/').count() - 1) {
            folder = if folder.is_empty() { part.to_owned() } else { format!("{folder}/{part}") };
            match access.stat(&format!("{FILES_DIR}/{folder}")).await.map_err(|e| fail(&e.message))? {
                Some(entry) if entry.kind == "directory" => {}
                _ => return Err(fail(&format!("{folder} isn’t a plain folder."))),
            }
        }
        let Some(before) = access.stat(&remote).await.map_err(|e| fail(&e.message))? else {
            return Err(fail("it isn’t there."));
        };
        if before.kind != "file" {
            return Err(fail("it isn’t a regular file."));
        }
        let local = dir.path().join(name);
        if let Some(parent) = local.parent() {
            std::fs::create_dir_all(parent).map_err(|e| fail(&e.to_string()))?;
        }
        let count = access.download_file(&remote, local.clone()).await.map_err(|e| fail(&e.message))?;
        let after = access.stat(&remote).await.map_err(|e| fail(&e.message))?;
        if count != before.size || after.is_none_or(|a| a.version != before.version || a.kind != "file") {
            return Err(fail("it changed while it was being read."));
        }
        kept.push(name.to_owned());
    }
    Ok((!kept.is_empty()).then(|| Staged::new(dir, kept)))
}

/// A fresh folder only this user can open, with a name nobody can predict, that removes itself
/// when dropped.
pub(super) fn stage_dir() -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("discobox-onboarding-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir().map_err(|e| crate::client::ClientError::new(e.to_string()))
}

/// Where the manager's source is checked out: the directory the box recorded for it, else the one
/// the source layer would have chosen for the repository's URL (a lowercase slug, so a repository
/// named `Manager_Config` is `/workspace/manager-config`), else `/workspace/manager`.
pub(crate) fn checkout_dir(recorded: Option<&serde_json::Value>, url: Option<&str>) -> String {
    let recorded = recorded
        .and_then(|s| s["destination"]["directory"].as_str())
        .filter(|d| d.starts_with("/workspace/") && !d.contains("..") && !d.ends_with('/'));
    if let Some(dir) = recorded {
        return dir.to_owned();
    }
    let url = url.map(|u| u.trim_end_matches('/')).filter(|u| !u.is_empty());
    match url {
        Some(url) => crate::client::source::Repository { url: url.to_owned(), reference: None, path: None }.directory(),
        None => "/workspace/manager".to_owned(),
    }
}

/// Puts each staged file at its path in the manager's workspace, replacing what is there.
pub(super) async fn upload_staged(access: Access, staged: &Staged, checkout: &str) -> Result<usize> {
    let mut n = 0;
    for file in &staged.files {
        let local = staged.path().join(file);
        let remote_dir = match file.rsplit_once('/') {
            Some((dir, _)) => format!("{checkout}/{dir}"),
            None => checkout.to_owned(),
        };
        access.upload(vec![local], &remote_dir, true).await?;
        n += 1;
    }
    Ok(n)
}

/// True when a refusal is about the Discobox API flag.
pub(super) fn refuses_api(message: &str) -> bool {
    let m = message.to_lowercase();
    m.contains("discoboxapi") || m.contains("discobox api") || m.contains("api access")
}

/// Where the agent leaves the files it changed in its copy of the manager repository, in the
/// repository's own layout: `~/.discobox/proposals/files/<path>`.
pub const FILES_DIR: &str = "~/.discobox/proposals/files";

impl Onboarding {
    /// The sheet-made manager runs: the files its agent edited are copied in, as the agent does
    /// itself when it makes the manager, so both ways end the same.
    pub(super) fn copy_staged_files(&mut self, cx: &mut Cx) {
        let (Some(staged), Some(manager)) = (self.staged.clone(), self.created.clone()) else { return };
        if self.copying {
            return;
        }
        let Some(h) = cx.host(&manager.host) else { return };
        let Some(b) = h.find(&manager.id).filter(|b| b.has_running_runtime()) else { return };
        let Some(project) = h.project_id().map(str::to_owned) else { return };
        let access =
            Access { client: h.transport().clone(), project, sandbox: manager.id.clone(), progress: Arc::new(|_| {}) };
        // The workspace is where the box checked its source out.
        let url = b.config.source.as_ref().and_then(|s| s["url"].as_str()).map(str::to_owned).or_else(|| {
            self.proposal
                .as_ref()
                .map(|p| Some(p.config_repo.clone()).filter(|c| !c.is_empty()).unwrap_or_else(|| p.factory.clone()))
        });
        let repo = checkout_dir(b.config.source.as_ref(), url.as_deref());
        let (host, generation) = (h.id().to_owned(), h.generation());
        let attempt = self.attempt;
        let kept = staged.clone();
        self.copying = true;
        cx.spawn(move || {
            let result = crate::net::transport::runtime().block_on(upload_staged(access, &staged, &repo));
            Msg::from(OnboardingMsg::Files(Box::new(FilesReply {
                host,
                generation,
                manager,
                attempt,
                staged: kept,
                result,
            })))
        });
    }

    pub(super) fn apply_files(&mut self, cx: &mut Cx, reply: FilesReply) {
        // The answer to an upload is about the manager's box, which a reconnect doesn't change, so
        // it is taken whichever connection it came over, and even after the computer was removed:
        // dropping it would leave `copying` set and lose the outcome (and, if it failed, the
        // pointer to the saved files).
        let host_present = cx.host(&reply.host).is_some();
        // An upload for a conversation that was left says nothing to this one and frees nothing of
        // its own; if it failed, the files are kept for the person.
        if reply.attempt != self.attempt {
            if let Err(e) = reply.result {
                let path = reply.staged.keep();
                let title = cx.view().box_title(&reply.manager);
                cx.notice(
                    format!(
                        "The edited files couldn’t be copied into {title}. {} They are saved in {} on this computer.",
                        e.message,
                        path.display()
                    ),
                    true,
                );
            }
            return;
        }
        self.copying = false;
        match reply.result {
            Ok(n) => {
                self.staged = None;
                self.files_note =
                    Some(format!("Copied {n} edited file{} into the manager.", if n == 1 { "" } else { "s" }));
                // The files are safe in the manager: now the Getting started box can go.
                let source = self.pending_archive.take().filter(|_| host_present);
                if let Some(source) = source {
                    cx.emit(Effect::Destroy(crate::features::boxes::Destruction::automatic(
                        vec![source.agent],
                        crate::features::boxes::Reason::GettingStarted,
                    )));
                }
            }
            // One try: the person is told, and the files stay in the Getting started box's folder.
            Err(e) => {
                // The folder stays, so nothing the agent edited is lost with a failed copy.
                // And the Getting started box is kept too: it still holds them.
                self.pending_archive = None;
                let saved = self.staged.take().map(|s| s.keep());
                self.files_note = Some(match saved {
                    Some(path) => format!(
                        "Couldn’t copy the edited files into the manager. {} They are saved in {} on this computer, and still in {FILES_DIR} of the Getting started task.",
                        e.message,
                        path.display()
                    ),
                    None => format!(
                        "Couldn’t copy the edited files into the manager. {} They are still in {FILES_DIR} of the Getting started task.",
                        e.message
                    ),
                });
            }
        }
    }
}
