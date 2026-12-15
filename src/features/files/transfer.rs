//! Recursive file transfer with version checks and local staging.

use super::drag::{Budget, Export};
use crate::client::files::{Entry, FileOp, FileReply, Listing, Progress, cancellable_read, file_error};
use crate::client::{ClientError, Result, SharedClient};
use std::path::{Component, Path, PathBuf};

pub struct Access {
    pub(crate) client: SharedClient,
    pub(crate) project: String,
    pub(crate) sandbox: String,
    pub(crate) progress: Progress,
}

impl Access {
    async fn request(&self, path: &str, op: FileOp) -> Result<FileReply> {
        self.client.files(&self.project, &self.sandbox, path, op, self.progress.clone()).await
    }

    pub async fn list(&self, path: &str) -> Result<Listing> {
        match self.request(path, FileOp::List).await? {
            FileReply::Listing(list) => Ok(list),
            _ => Err(ClientError::new("Missing file list")),
        }
    }

    pub async fn stat(&self, path: &str) -> Result<Option<Entry>> {
        match self.request(path, FileOp::Stat).await? {
            FileReply::Metadata(entry) => Ok(entry),
            _ => Err(ClientError::new("Missing file metadata")),
        }
    }

    /// Tests: makes a directory on the server.
    #[cfg(test)]
    pub(crate) async fn mkdir_for_test(&self, path: &str) -> Result<()> {
        self.request(path, FileOp::Mkdir).await.map(drop)
    }

    /// The first `limit` bytes of a file, and whether that was all of it.
    pub async fn read_prefix(&self, path: &str, limit: usize) -> Result<(Vec<u8>, bool)> {
        match self.request(path, FileOp::ReadPrefix(limit)).await? {
            FileReply::Prefix { bytes, complete } => Ok((bytes, complete)),
            _ => Err(ClientError::new("Missing file")),
        }
    }

    /// Copies one remote file to `local`; the bytes written.
    pub async fn download_file(&self, path: &str, local: PathBuf) -> Result<u64> {
        match self.request(path, FileOp::Download { dest: local, limit: None }).await? {
            FileReply::Bytes(count) => Ok(count),
            _ => Err(ClientError::new("The download wasn’t confirmed.")),
        }
    }

    pub async fn save(&self, entries: Vec<Entry>, dest: &Path) -> Result<usize> {
        for entry in &entries {
            let name = safe_name(&entry.name)?;
            let stage = tempfile::Builder::new().prefix(".discobox-transfer-").tempdir_in(dest).map_err(file_error)?;
            let staged = stage.path().join("content");
            self.download_tree(&entry.path, &staged, 0, None).await?;
            publish(&staged, &dest.join(name)).map_err(file_error)?;
        }
        Ok(entries.len())
    }

    pub async fn stage(&self, entries: Vec<Entry>, cache: &Path, mut budget: Budget) -> Result<Export> {
        let folder = tempfile::tempdir_in(cache).map_err(file_error)?;
        let mut paths = Vec::with_capacity(entries.len());
        for entry in entries {
            let local = folder.path().join(safe_name(&entry.name)?);
            self.download_tree(&entry.path, &local, 0, Some(&mut budget)).await?;
            paths.push(local);
        }
        Ok(Export::new(folder, paths, budget))
    }

    async fn download_tree(
        &self,
        remote: &str,
        local: &Path,
        depth: usize,
        mut budget: Option<&mut Budget>,
    ) -> Result<()> {
        check_depth(depth)?;
        if let Some(budget) = &mut budget {
            budget.visit()?;
        }
        let cancellation = budget.as_deref().map(Budget::cancellation);
        let before = cancellable_read(cancellation, self.stat(remote))
            .await?
            .ok_or_else(|| ClientError::new(format!("File no longer exists: {remote}")))?;
        if before.directory() {
            tokio::fs::create_dir(local).await.map_err(file_error)?;
            for entry in cancellable_read(cancellation, self.list(remote)).await?.entries {
                let name = safe_name(&entry.name)?;
                Box::pin(self.download_tree(
                    &join_remote(remote, name),
                    &local.join(name),
                    depth + 1,
                    budget.as_deref_mut(),
                ))
                .await?;
            }
        } else if before.kind == "file" {
            let limit = budget.as_deref_mut().map(|budget| budget.reserve(before.size)).transpose()?;
            let FileReply::Bytes(count) = self.request(remote, FileOp::Download { dest: local.into(), limit }).await?
            else {
                return Err(ClientError::new("Missing download receipt"));
            };
            let after = cancellable_read(budget.as_deref().map(Budget::cancellation), self.stat(remote)).await?;
            if count != before.size || after.is_none_or(|entry| entry.version != before.version || entry.kind != "file")
            {
                return Err(ClientError::new("Remote file changed during download; partial copy discarded."));
            }
        } else {
            return Err(ClientError::new("Symlinks and special files cannot be downloaded."));
        }
        Ok(())
    }

    pub async fn upload(&self, files: Vec<PathBuf>, directory: &str, replace: bool) -> Result<usize> {
        for file in &files {
            let remote = join_remote(directory, local_name(file)?);
            self.upload_tree(file, &remote, replace, 0).await?;
        }
        Ok(files.len())
    }

    async fn upload_tree(&self, local: &Path, remote: &str, replace: bool, depth: usize) -> Result<()> {
        check_depth(depth)?;
        let info = tokio::fs::symlink_metadata(local).await.map_err(file_error)?;
        if info.is_dir() {
            self.request(remote, FileOp::Mkdir).await?;
            let mut children = tokio::fs::read_dir(local).await.map_err(file_error)?;
            while let Some(entry) = children.next_entry().await.map_err(file_error)? {
                let path = entry.path();
                let child = join_remote(remote, local_name(&path)?);
                Box::pin(self.upload_tree(&path, &child, replace, depth + 1)).await?;
            }
            return Ok(());
        }
        if !info.is_file() {
            return Err(ClientError::new(format!("Symlink or special file: {}", local.display())));
        }
        let version = match replace {
            true => match self.stat(remote).await? {
                Some(target) if target.kind == "file" && !target.version.is_empty() => Some(target.version),
                Some(_) => return Err(ClientError::new("Replacement target is not a versioned regular file.")),
                None => None,
            },
            false => None,
        };
        let source = open_local(local)?;
        let size = source.metadata().map_err(file_error)?.len();
        self.request(remote, FileOp::Upload { source, size, version }).await?;
        Ok(())
    }
}

fn open_local(path: &Path) -> Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        #[cfg(target_os = "linux")]
        options.custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32 | rustix::fs::OFlags::NONBLOCK.bits() as i32);
        #[cfg(target_os = "macos")]
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let source = options.open(path).map_err(file_error)?;
    if !source.metadata().map_err(file_error)?.is_file() {
        return Err(ClientError::new("Only regular files can be uploaded."));
    }
    Ok(source)
}

fn check_depth(depth: usize) -> Result<()> {
    if depth > 64 { Err(ClientError::new("Directory nesting limit reached.")) } else { Ok(()) }
}

pub fn local_name(path: &Path) -> Result<&str> {
    safe_name(path.file_name().and_then(|name| name.to_str()).unwrap_or(""))
}

pub fn safe_name(name: &str) -> Result<&str> {
    let mut parts = Path::new(name).components();
    let normal = matches!((parts.next(), parts.next()), (Some(Component::Normal(part)), None) if part == name);
    if !normal || name.contains(['/', '\\', '\0']) || cfg!(windows) && name.contains(':') {
        return Err(ClientError::new(format!("Unsafe file name: {name:?}")));
    }
    Ok(name)
}

pub fn join_remote(base: &str, name: &str) -> String {
    format!("{}/{name}", base.trim_end_matches('/'))
}

#[cfg(target_os = "linux")]
fn publish(from: &Path, to: &Path) -> std::io::Result<()> {
    use rustix::fs::{CWD, RenameFlags, renameat_with};
    renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE).map_err(Into::into)
}

#[cfg(target_os = "macos")]
fn publish(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let from = std::ffi::CString::new(from.as_os_str().as_bytes())?;
    let to = std::ffi::CString::new(to.as_os_str().as_bytes())?;
    // Both pointers refer to live, NUL-terminated filesystem paths.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_EXCL) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(windows)]
fn publish(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let (from, to) = (wide(from), wide(to));
    // Both buffers hold live, NUL-terminated paths. Flags of zero disallow replacement.
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } != 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::DemoClient;
    use std::sync::Arc;

    #[test]
    fn demo_transfers_replace_by_version_and_never_clobber_a_local_file() {
        crate::net::transport::runtime().block_on(async {
            let access = Access {
                client: Arc::new(DemoClient::new(false)),
                project: "demo".into(),
                sandbox: "demo-ui".into(),
                progress: Arc::new(|_| {}),
            };
            let local = tempfile::tempdir().unwrap();
            let destination = tempfile::tempdir().unwrap();
            let source = local.path().join("README.md");
            let downloaded = destination.path().join("README.md");
            let remote = "/workspace/discobox";
            std::fs::write(&source, "Replacement").unwrap();
            assert!(access.upload(vec![source.clone()], remote, false).await.is_err());
            assert_eq!(access.upload(vec![source], remote, true).await.unwrap(), 1);
            let rows = access.list(remote).await.unwrap().entries;
            let selection = rows.into_iter().filter(|e| e.name == "README.md").collect::<Vec<_>>();
            assert_eq!(access.save(selection.clone(), destination.path()).await.unwrap(), 1);
            assert_eq!(std::fs::read_to_string(&downloaded).unwrap(), "Replacement");
            std::fs::write(&downloaded, "Keep this copy").unwrap();
            assert!(access.save(selection, destination.path()).await.is_err());
            assert_eq!(std::fs::read_to_string(&downloaded).unwrap(), "Keep this copy");
        });
    }

    #[test]
    fn remote_names_cannot_move_downloads_outside_the_destination() {
        for invalid in ["", ".", "..", "../report", "a/b", "a\\b", "\0"] {
            assert!(safe_name(invalid).is_err(), "{invalid:?}");
        }
        assert_eq!(safe_name("report.txt").unwrap(), "report.txt");
    }
}
