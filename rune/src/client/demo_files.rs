use super::files::{Entry, FileOp, FileReply, Listing, Progress, file_error};
use super::{ClientError, Result};
use std::collections::BTreeMap;
use std::io::Read as _;

pub(super) struct DemoFiles {
    data: BTreeMap<String, (Option<Vec<u8>>, u64)>,
    version: u64,
}

impl Default for DemoFiles {
    fn default() -> Self {
        let mut data = BTreeMap::new();
        for path in ["/", "/workspace", "/workspace/discobox", "/workspace/discobox/src", "/workspace/source"] {
            data.insert(path.into(), (None, 1));
        }
        for (path, contents) in [
            ("/workspace/discobox/README.md", "# Discobox\n\nDemo repository.\n"),
            ("/workspace/discobox/Cargo.toml", "[package]\nname = \"demo\"\n"),
            ("/workspace/discobox/src/main.rs", "fn main() { println!(\"Hello from a box\"); }\n"),
        ] {
            data.insert(path.into(), (Some(contents.as_bytes().to_vec()), 1));
        }
        for (name, bytes) in [
            ("Preview.md", include_bytes!("../../assets/demo/file-preview/Preview.md").as_slice()),
            ("preview.rs", include_bytes!("../../assets/demo/file-preview/preview.rs").as_slice()),
            ("Notes.txt", b"Local demo notes.\nSelect a file and press Space to preview it.\n".as_slice()),
            ("Discobox.gif", include_bytes!("../../assets/demo/file-preview/Discobox.gif").as_slice()),
            ("Discobox.jpg", include_bytes!("../../assets/demo/file-preview/Discobox.jpg").as_slice()),
            ("Discobox.webp", include_bytes!("../../assets/demo/file-preview/Discobox.webp").as_slice()),
            ("Discobox.png", crate::app_icon::PNG),
            ("Preview.svg", include_bytes!("../../assets/brand/favicon.svg").as_slice()),
            ("preview.bin", b"DBOX\0\xff\x81\x01".as_slice()),
        ] {
            data.insert(format!("/workspace/discobox/{name}"), (Some(bytes.to_vec()), 1));
        }
        data.insert(
            "/workspace/discobox/large.log".into(),
            (Some(b"Build output: waiting for the next job.\n".repeat(140_000)), 1),
        );
        Self { data, version: 1 }
    }
}

impl DemoFiles {
    pub(super) fn request(&mut self, path: &str, op: FileOp, progress: Progress) -> Result<FileReply> {
        let path = canonical(path)?;
        let entry = self.data.get(&path).map(|data| metadata(&path, data));
        match op {
            FileOp::List => {
                if !entry.is_some_and(|entry| entry.directory()) {
                    return Err(ClientError::new("Folder not found"));
                }
                let entries = self
                    .data
                    .iter()
                    .filter(|(child, _)| **child != path && parent(child) == path)
                    .map(|(child, data)| metadata(child, data))
                    .collect();
                Ok(FileReply::Listing(Listing { path, entries }))
            }
            FileOp::Stat => Ok(FileReply::Metadata(entry)),
            FileOp::Mkdir => {
                if entry.is_some_and(|entry| !entry.directory()) || !self.data.contains_key(parent(&path)) {
                    return Err(ClientError::new("Couldn’t create folder"));
                }
                self.data.entry(path).or_insert((None, 1));
                Ok(FileReply::Bytes(0))
            }
            FileOp::ReadPrefix(limit) => {
                let bytes = self
                    .data
                    .get(&path)
                    .and_then(|data| data.0.as_deref())
                    .ok_or_else(|| ClientError::new("File not found"))?;
                Ok(FileReply::Prefix {
                    bytes: bytes[..bytes.len().min(limit)].to_vec(),
                    complete: bytes.len() <= limit,
                })
            }
            FileOp::Download { dest, limit } => {
                let bytes = self
                    .data
                    .get(&path)
                    .and_then(|data| data.0.as_deref())
                    .ok_or_else(|| ClientError::new("File not found"))?;
                if let Some(limit) = limit {
                    limit.check(bytes.len() as u64)?;
                }
                std::io::Write::write_all(&mut std::fs::File::create_new(dest).map_err(file_error)?, bytes)
                    .map_err(file_error)?;
                progress(bytes.len() as u64);
                Ok(FileReply::Bytes(bytes.len() as u64))
            }
            FileOp::Upload { source, size, version } => {
                if entry.as_ref().map(|entry| &entry.version) != version.as_ref()
                    || !self.data.get(parent(&path)).is_some_and(|root| root.0.is_none())
                {
                    return Err(ClientError::new("File exists or changed before upload"));
                }
                const MAX_DEMO: u64 = 8 << 20;
                if size > MAX_DEMO {
                    return Err(ClientError::new("Demo uploads are limited to 8 MiB per file."));
                }
                let mut bytes = Vec::new();
                source.take(MAX_DEMO + 1).read_to_end(&mut bytes).map_err(file_error)?;
                if bytes.len() as u64 != size {
                    return Err(ClientError::new("Local file changed during upload"));
                }
                self.version += 1;
                self.data.insert(path, (Some(bytes), self.version));
                progress(size);
                Ok(FileReply::Bytes(size))
            }
        }
    }
}

fn metadata(path: &str, data: &(Option<Vec<u8>>, u64)) -> Entry {
    Entry {
        path: path.into(),
        name: path.rsplit('/').next().unwrap_or_default().into(),
        kind: if data.0.is_some() { "file".into() } else { "directory".into() },
        size: data.0.as_ref().map_or(0, |b| b.len() as u64),
        version: data.1.to_string(),
    }
}

fn canonical(path: &str) -> Result<String> {
    let mut parts = Vec::new();
    if !path.starts_with('/') {
        return Err(ClientError::new("Enter an absolute folder path."));
    }
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    Ok(format!("/{}", parts.join("/")))
}

fn parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("/", |(parent, _)| if parent.is_empty() { "/" } else { parent })
}
