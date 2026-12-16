use super::files::{Entry, FileOp, FileReply, Listing, Progress, file_error};
use super::{ClientError, Result};
use std::collections::BTreeMap;
use std::io::Read as _;

/// A demo box's home: `~` in a path.
const HOME: &str = "/home/demo";

/// A demo file's modification time, relative to now.
#[derive(Clone, Copy)]
enum Change {
    /// This many seconds from now (negative: ago).
    From(i64),
    /// At this local time, this many days from today: a wake lands on a clean time.
    At { days: i64, hour: u32, minute: u32 },
}

impl Change {
    fn epoch(self) -> i64 {
        use chrono::{Duration, Local, TimeZone};
        let now = crate::features::usage::unix_now();
        match self {
            Self::From(seconds) => now + seconds,
            Self::At { days, hour, minute } => {
                let day = Local::now().date_naive() + Duration::days(days);
                day.and_hms_opt(hour, minute, 0)
                    .and_then(|t| Local.from_local_datetime(&t).earliest())
                    .map_or(now, |t| t.timestamp())
            }
        }
    }
}

pub(super) struct DemoFiles {
    data: BTreeMap<String, (Option<Vec<u8>>, u64)>,
    version: u64,
    /// When a file changed, so a listing is always current.
    changed: BTreeMap<String, Change>,
}

impl DemoFiles {
    pub(super) fn new(workdir: &str, sandbox: &str) -> Self {
        let mut data = BTreeMap::new();
        let mut changed = BTreeMap::new();
        for path in ["/", "/workspace", workdir] {
            data.insert(path.into(), (None, 1));
        }
        data.insert(format!("{workdir}/src"), (None, 1));
        for (path, contents) in [
            ("README.md", "# Discobox\n\nDemo repository.\n"),
            ("Cargo.toml", "[package]\nname = \"demo\"\n"),
            ("src/main.rs", "fn main() { println!(\"Hello from a box\"); }\n"),
        ] {
            data.insert(format!("{workdir}/{path}"), (Some(contents.as_bytes().to_vec()), 1));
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
            data.insert(format!("{workdir}/{name}"), (Some(bytes.to_vec()), 1));
        }
        data.insert(
            format!("{workdir}/large.log"),
            (Some(b"Build output: waiting for the next job.\n".repeat(140_000)), 1),
        );
        if let Some(files) = manager_files(sandbox) {
            // What a manager leaves in its box: reports it wrote, and the wakes it set.
            let home = |path: &str| format!("{HOME}/{path}");
            for dir in ["", "reports", ".discobox", ".discobox/wake", ".discobox/wake/.done"] {
                data.insert(home(dir).trim_end_matches('/').to_owned(), (None, 1));
            }
            for (path, text, at) in files {
                data.insert(home(path), (Some(text.as_bytes().to_vec()), 1));
                changed.insert(home(path), at);
            }
        }
        Self { data, version: 1, changed }
    }

    /// The proposal an onboarding agent writes: one manager, for the demo's repository.
    pub(super) fn ensure_proposal(&mut self) {
        let dir = format!("{HOME}/.discobox/proposals");
        if self.data.contains_key(&dir) {
            return;
        }
        for path in [HOME.to_owned(), format!("{HOME}/.discobox"), dir.clone()] {
            self.data.entry(path).or_insert((None, 1));
        }
        let proposal = r#"{"name":"terraform-manager","repo":"acme/terraform-provider-acme","watch":["acme/terraform-provider-acme","acme/terraform-docs"],"fork":"you/terraform-provider-acme","self":"you/terraform-manager","source":"discobox-ai/factory-demo","job":"Triage new issues every morning","policies":26}"#;
        self.data.insert(format!("{dir}/terraform-manager.json"), (Some(proposal.as_bytes().to_vec()), 1));
        self.changed.insert(format!("{dir}/terraform-manager.json"), Change::From(-60));
    }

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
                    .map(|(child, data)| {
                        let mut entry = metadata(child, data);
                        entry.modified = self.changed.get(child).map(|at| at.epoch() as f64);
                        entry
                    })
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
        modified: None,
    }
}

fn canonical(path: &str) -> Result<String> {
    let mut parts = Vec::new();
    let home;
    let path = match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            home = format!("{HOME}{rest}");
            home.as_str()
        }
        _ => path,
    };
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

/// A manager a snap scene adds (`src/scenes/home.rs`): not in the demo's list, but with files.
pub(super) fn scene_manager(sandbox: &str) -> bool {
    sandbox.starts_with("snap-") && manager_files(sandbox).is_some()
}

/// The files in a manager's box: the demo's own manager, and the managers the snap scenes add
/// (`src/scenes/home.rs`), so their lines read *Last report …* and *nothing to do until …*.
fn manager_files(sandbox: &str) -> Option<Vec<(&'static str, &'static str, Change)>> {
    Some(match sandbox {
        "demo-manager" => vec![
            (
                "reports/first-assessment.md",
                include_str!("../../assets/demo/manager/first-assessment.md"),
                Change::From(-3 * 86_400 - 7_200),
            ),
            (
                "reports/2026-w50-review-queue.md",
                include_str!("../../assets/demo/manager/review-queue.md"),
                Change::From(-5_400),
            ),
            (
                ".discobox/wake/triage-new-issues",
                "Triage new issues\nLabel what came in overnight and start a worker for each.\n",
                Change::At { days: 1, hour: 9, minute: 0 },
            ),
            (
                ".discobox/wake/nudge-reviews",
                "Nudge reviews that have waited over 7 days\nAsk the author or a maintainer, once.\n",
                Change::At { days: 3, hour: 9, minute: 0 },
            ),
            (".discobox/wake/.done/triage-last-week", "Triage new issues\n", Change::From(-86_400)),
        ],
        "snap-web" => vec![(
            "reports/hourly-2027-2130.md",
            "# Hourly, 20:27\u{2013}21:30\n\nThe new shell builds; two screens left to port.\n",
            Change::From(-18 * 60),
        )],
        "snap-docs" => vec![
            ("reports/docs-weekly.md", "# Docs, weekly\n\nTwo pages updated.\n", Change::From(-2 * 86_400)),
            (".discobox/wake/docs-weekly", "Check the docs\n", Change::At { days: 4, hour: 9, minute: 0 }),
        ],
        "snap-qa" => {
            vec![(".discobox/wake/qa-nightly", "Run the nightly suite\n", Change::At { days: 1, hour: 18, minute: 0 })]
        }
        _ => return None,
    })
}
