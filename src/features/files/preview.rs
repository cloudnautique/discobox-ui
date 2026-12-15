//! A file preview is a cancelable, read-only operation scoped to a Files session.

use super::transfer::Access;
use super::{Bound, Browser, FilesUpdate};
use crate::app::Msg;
use crate::client::files::{Entry, FileOp, FileReply};
use crate::client::{ClientError, Result};
use crate::cx::Cx;
use crate::jobs::Task;
use rune::{Image, ImageCache, ImageLimits, TextEdit};
use rune_kit::image_zoom::StageZoom;
use std::ops::Range;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

const SAMPLE: usize = 16 * 1024;
const TEXT_LIMIT: usize = 5_000_000;
const IMAGE_LIMIT: usize = 25_000_000;
pub const FIRST_KB: usize = 256;
const FIRST_BYTES: usize = FIRST_KB * 1000;
pub const MARKDOWN_KB: usize = 128;

pub struct Preview {
    pub entry: Entry,
    pub loaded: Option<Result<Loaded>>,
    pub source: bool,
    pub page: usize,
    pub find: Option<TextEdit>,
    pub matches: Vec<(usize, Range<usize>)>,
    pub active_match: usize,
    pub zoom: StageZoom,
    query: String,
    ticket: u64,
    task: Option<Task>,
}

pub struct Loaded {
    pub size: u64,
    pub body: Body,
}

pub enum Body {
    Text(Document),
    Image { image: Image, kind: &'static str },
    Unavailable { kind: &'static str, can_read_first: bool },
}

pub struct Document {
    pub text: String,
    pub pages: Vec<Page>,
    pub markdown: bool,
    pub partial: bool,
    pub language: Option<String>,
}

pub struct Page {
    pub range: Range<usize>,
    pub first_line: usize,
}

impl Document {
    fn new(text: String, name: &str, partial: bool) -> Self {
        let mut pages = Vec::new();
        let mut start = 0;
        let mut line = 1;
        // Shape only one page at a time, including for a single enormous line.
        while start < text.len() {
            let cap = text.floor_char_boundary((start + 24 * 1024).min(text.len()));
            let slice = &text[start..cap];
            let end = slice
                .match_indices('\n')
                .nth(239)
                .map(|(at, _)| start + at + 1)
                .or_else(|| (cap < text.len()).then(|| slice.rfind('\n').map(|at| start + at + 1)).flatten())
                .unwrap_or(cap);
            let visible_end = if text.as_bytes()[end - 1] == b'\n' { end - 1 } else { end };
            pages.push(Page { range: start..visible_end, first_line: line });
            line += text.as_bytes()[start..end].iter().filter(|&&b| b == b'\n').count();
            start = end;
        }
        if pages.is_empty() {
            pages.push(Page { range: 0..0, first_line: 1 });
        }
        let ext = extension(name);
        let markdown = is_markdown(&ext);
        let language = match name.to_ascii_lowercase().as_str() {
            "dockerfile" | "containerfile" => "dockerfile".into(),
            "makefile" | "gnumakefile" => "makefile".into(),
            _ => ext,
        };
        let language = rune_kit::syntax::known(&language).then_some(language);
        Self { text, pages, markdown, partial, language }
    }

    pub fn rendered_markdown(&self) -> &str {
        &self.text[..self.text.floor_char_boundary(self.text.len().min(MARKDOWN_KB * 1000))]
    }
}

impl Preview {
    fn new(entry: Entry, ticket: u64) -> Self {
        Self {
            entry,
            loaded: None,
            source: false,
            page: 0,
            find: None,
            matches: Vec::new(),
            active_match: 0,
            zoom: StageZoom::default(),
            query: String::new(),
            ticket,
            task: None,
        }
    }

    pub fn document(&self) -> Option<&Document> {
        match &self.loaded.as_ref()?.as_ref().ok()?.body {
            Body::Text(doc) => Some(doc),
            _ => None,
        }
    }

    pub fn move_page(&mut self, step: isize) {
        if let Some(doc) = self.document() {
            self.page = self.page.saturating_add_signed(step).min(doc.pages.len() - 1);
        }
    }

    pub fn search(&mut self, step: isize) -> Option<usize> {
        let query = self.find.as_ref()?.text.trim();
        if self.query != query {
            const MAX_MATCHES: usize = 10_000;
            let doc = self.document()?;
            let fold = rune_kit::search::Fold::default();
            let matches = doc
                .pages
                .iter()
                .enumerate()
                .flat_map(|(index, page)| {
                    fold.find(&doc.text[page.range.clone()], query).into_iter().map(move |r| (index, r))
                })
                .take(MAX_MATCHES + 1)
                .collect();
            self.matches = matches;
            self.query = query.to_string();
            self.active_match = 0;
        } else if !self.matches.is_empty() {
            self.active_match = (self.active_match as isize + step).rem_euclid(self.matches.len() as isize) as usize;
        }
        let (page, _) = self.matches.get(self.active_match)?;
        self.page = *page;
        Some(self.active_match)
    }

    pub fn searched(&self) -> bool {
        self.find.as_ref().is_some_and(|query| {
            let text = query.text.trim();
            !text.is_empty() && self.query == text
        })
    }

    pub fn clear_find(&mut self) {
        self.find = None;
        self.query.clear();
        self.matches.clear();
        self.active_match = 0;
    }
}

impl Browser {
    pub fn preview_selection(&self) -> Option<&Entry> {
        if self.selected.len() != 1 || !self.can_transfer() {
            return None;
        }
        self.entries.iter().find(|entry| !entry.directory() && self.selected.contains(&entry.path))
    }

    pub fn preview_neighbor(&self, step: i32) -> Option<&Entry> {
        let current = &self.preview.as_ref()?.entry.path;
        let index = self.entries.iter().position(|entry| entry.path == *current)?;
        if step < 0 {
            self.entries[..index].iter().rev().find(|entry| !entry.directory())
        } else {
            self.entries[index + 1..].iter().find(|entry| !entry.directory())
        }
    }
}

impl Browser {
    pub fn show_preview(&mut self, cx: &mut Cx, bound: &Bound, path: &str) {
        self.begin_preview(cx, bound, path, false);
    }

    pub fn close_preview(&mut self) {
        self.preview = None;
    }

    pub fn step_preview(&mut self, cx: &mut Cx, bound: &Bound, step: i32) {
        if let Some(path) = self.preview_neighbor(step).map(|e| e.path.clone()) {
            self.show_preview(cx, bound, &path);
        }
    }

    pub fn preview_first_bytes(&mut self, cx: &mut Cx, bound: &Bound) {
        let Some(path) = self.preview.as_ref().and_then(|preview| {
            matches!(preview.loaded.as_ref()?.as_ref().ok()?.body, Body::Unavailable { can_read_first: true, .. })
                .then(|| preview.entry.path.clone())
        }) else {
            return;
        };
        self.begin_preview(cx, bound, &path, true);
    }

    fn begin_preview(&mut self, cx: &mut Cx, bound: &Bound, path: &str, partial: bool) {
        if !self.can_transfer() {
            return;
        }
        let Some(entry) = self.entries.iter().find(|e| e.path == path && !e.directory()).cloned() else { return };
        let Some(identity) = self.identity.clone() else { return };
        let Some(access) = self.access(cx, bound, &identity, Arc::new(|_| {})) else { return };
        self.close_preview();
        self.selected.clear();
        self.selected.insert(entry.path.clone());
        self.preview_ticket = self.preview_ticket.wrapping_add(1);
        let ticket = self.preview_ticket;
        let sequence = self.sequence;
        let mut preview = Preview::new(entry.clone(), ticket);
        preview.task = cx.spawn_cancellable(async move {
            let result = read(access, entry, partial).await;
            Msg::Files { identity, sequence, update: FilesUpdate::Previewed { ticket, result: Box::new(result) } }
        });
        self.preview = Some(preview);
    }

    pub(super) fn apply_preview(&mut self, ticket: u64, result: Result<Loaded>) {
        if let Some(preview) = self.preview.as_mut().filter(|preview| preview.ticket == ticket) {
            preview.task = None;
            preview.loaded = Some(result);
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Image(&'static str),
    Other(&'static str),
}

fn is_markdown(ext: &str) -> bool {
    matches!(ext, "md" | "markdown" | "mdown" | "mkd")
}

fn extension(name: &str) -> String {
    name.rsplit_once('.').map_or_else(String::new, |(_, ext)| ext.to_ascii_lowercase())
}

fn sniff(bytes: &[u8], complete: bool, name: &str) -> Kind {
    let raster = match bytes {
        [0x89, b'P', b'N', b'G', 13, 10, 26, 10, ..] => Some("PNG image"),
        [0xff, 0xd8, 0xff, ..] => Some("JPEG image"),
        bytes if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") => Some("GIF image"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("WebP image"),
        _ => None,
    };
    if let Some(kind) = raster {
        return Kind::Image(kind);
    }
    if bytes.starts_with(b"%PDF-") {
        return Kind::Other("PDF document");
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        return Kind::Other("ZIP archive");
    }
    if extension(name) == "svg"
        && let Ok(markup) = utf8_prefix(bytes, complete)
        && let Some((_, rest)) = markup.split_once("<svg")
        && rest.starts_with(|ch: char| ch.is_ascii_whitespace() || ch == '>')
    {
        return Kind::Image("SVG image");
    }
    if decoded_text(bytes, complete).is_some() { Kind::Text } else { Kind::Other("Binary file") }
}

fn utf8_prefix(bytes: &[u8], complete: bool) -> std::result::Result<&str, std::str::Utf8Error> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    match std::str::from_utf8(bytes) {
        Err(error) if !complete && error.error_len().is_none() => std::str::from_utf8(&bytes[..error.valid_up_to()]),
        result => result,
    }
}

fn decoded_text(bytes: &[u8], complete: bool) -> Option<String> {
    let mut text = if let Some([bom @ (0xfe | 0xff), second @ (0xfe | 0xff), rest @ ..]) = bytes.get(..)
        && bom != second
    {
        let (pairs, tail) = rest.as_chunks::<2>();
        if complete && !tail.is_empty() {
            return None;
        }
        let mut units: Vec<_> = pairs
            .iter()
            .map(|p| if *bom == 0xff { u16::from_le_bytes([p[0], p[1]]) } else { u16::from_be_bytes([p[0], p[1]]) })
            .collect();
        if !complete && units.last().is_some_and(|u| (0xd800..=0xdbff).contains(u)) {
            units.pop();
        }
        String::from_utf16(&units).ok()?
    } else {
        utf8_prefix(bytes, complete).ok()?.to_string()
    };
    if text.chars().any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t' | '\u{000c}')) {
        return None;
    }
    if text.contains('\r') {
        text = text.replace("\r\n", "\n").replace('\r', "\n");
    }
    Some(text)
}

async fn prefix(access: &Access, path: &str, limit: usize) -> Result<(Vec<u8>, bool)> {
    match access.request(path, FileOp::ReadPrefix(limit)).await? {
        FileReply::Prefix { bytes, complete } => Ok((bytes, complete)),
        _ => Err(ClientError::new("Missing file preview")),
    }
}

fn unavailable(size: u64, kind: &'static str, can_read_first: bool) -> Loaded {
    Loaded { size, body: Body::Unavailable { kind, can_read_first } }
}

async fn read(access: Access, entry: Entry, partial: bool) -> Result<Loaded> {
    if entry.kind != "file" {
        let kind = match entry.kind.as_str() {
            "symlink" => "Symbolic link",
            _ => "Special file",
        };
        return Ok(unavailable(entry.size, kind, false));
    }
    let (before, kind, bytes, complete) = tokio::time::timeout(Duration::from_secs(45), async {
        let before = access.stat(&entry.path).await?.ok_or_else(|| ClientError::new("File no longer exists."))?;
        if before.kind != "file" {
            return Err(ClientError::new("The file changed. Refresh the folder and try again."));
        }
        let (mut bytes, mut complete) =
            prefix(&access, &entry.path, if partial { FIRST_BYTES } else { SAMPLE }).await?;
        let kind = sniff(&bytes, complete, &entry.name);
        let limit = match kind {
            Kind::Text if partial => FIRST_BYTES,
            Kind::Text => TEXT_LIMIT,
            Kind::Image(_) => IMAGE_LIMIT,
            Kind::Other(_) => SAMPLE,
        };
        if !complete && bytes.len() < limit && before.size <= limit as u64 {
            (bytes, complete) = prefix(&access, &entry.path, limit).await?;
        }
        let unchanged = access.stat(&entry.path).await?.is_some_and(|after| {
            after.kind == before.kind && after.version == before.version && after.size == before.size
        });
        if !unchanged || (complete && bytes.len() as u64 != before.size) {
            return Err(ClientError::new("The file changed during preview. Try again."));
        }
        Ok((before, kind, bytes, complete))
    })
    .await
    .map_err(|_| ClientError::new("The file preview timed out."))??;
    let size = before.size;
    match kind {
        Kind::Other(kind) => Ok(unavailable(size, kind, false)),
        Kind::Text if !complete && !partial => {
            let kind = if is_markdown(&extension(&entry.name)) { "Markdown" } else { "Text file" };
            Ok(unavailable(size, kind, true))
        }
        Kind::Text => {
            let Some(text) = decoded_text(&bytes, complete) else { return Ok(unavailable(size, "Binary file", false)) };
            Ok(Loaded { size, body: Body::Text(Document::new(text, &entry.name, !complete)) })
        }
        Kind::Image(kind) if complete => {
            let image = tokio::task::spawn_blocking(move || {
                static IMAGES: OnceLock<ImageCache> = OnceLock::new();
                let cache = IMAGES.get_or_init(|| ImageCache::new(Arc::new(|| {})));
                let limits =
                    ImageLimits::new().with_max_alloc(64 * 1024 * 1024).with_stream_animations_over(16 * 1024 * 1024);
                let image = cache.load_with_limits(bytes, limits);
                image.wait().is_ok().then_some(image)
            })
            .await
            .map_err(|_| ClientError::new("The image preview could not be read."))?;
            Ok(image.map_or_else(
                || unavailable(size, kind, false),
                |image| Loaded { size, body: Body::Image { image, kind } },
            ))
        }
        Kind::Image(kind) => Ok(unavailable(size, kind, false)),
    }
}
