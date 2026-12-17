//! The Files preview sheet and its keyboard controls.

use super::files::size;
use super::icons;
use super::widgets::{button, field, hairline_h, icon_button, segmented, sheet, spinner};
use crate::app::State;
use crate::features::files::preview::{Body, Document, FIRST_KB, Loaded, MARKDOWN_KB, Preview};
use crate::theme::{Palette, font};
use rune::{El, Key, KeyEvent, ScrollSpec, TextEdit, TextHighlight, Tx, col, el, rich, row, text};
use rune_kit::{Kit, Markdown, MarkdownStyle, image_zoom::Stage, syntax};

const CONTENT: &str = "file-preview-content";
const FIND: &str = "file-preview-find-field";

pub fn open(s: &mut State, path: &str, tx: &mut Tx) {
    s.show_file_preview(path);
    if s.files.preview.is_some() {
        tx.focus_when_shown(CONTENT, false);
    }
}

fn open_find(s: &mut State, tx: &mut Tx) {
    if let Some(preview) = s.files.preview.as_mut().filter(|preview| preview.document().is_some()) {
        preview.source = true;
        preview.find.get_or_insert_with(|| TextEdit::new(""));
        tx.focus_when_shown(FIND, false);
    }
}

fn search(s: &mut State, step: isize, tx: &mut Tx) {
    if let Some(index) = s.files.preview.as_mut().and_then(|preview| preview.search(step)) {
        tx.scroll_into_view(format!("file-match-{index}"));
    }
}

pub fn key(s: &mut State, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(preview) = s.files.preview.as_ref() else { return false };
    if ev.is_command('f') && !ev.mods.shift && !ev.mods.alt && preview.document().is_some() {
        open_find(s, tx);
        return true;
    }
    if ev.mods != rune::Mods::default() || tx.text_focused() {
        return false;
    }
    match &ev.key {
        Key::Left | Key::Up | Key::Right | Key::Down => {
            let step = if matches!(ev.key, Key::Left | Key::Up) { -1 } else { 1 };
            s.step_file_preview(step);
            tx.focus_when_shown(CONTENT, false);
            true
        }
        Key::Text(value) if value == " " && tx.focused() == Some(CONTENT) => {
            s.close_file_preview();
            true
        }
        _ => false,
    }
}

fn metadata(preview: &Preview) -> String {
    let loaded = preview.loaded.as_ref().and_then(|result| result.as_ref().ok());
    let kind = loaded.map_or("File", |loaded| match &loaded.body {
        Body::Text(doc) if doc.markdown => "Markdown",
        Body::Text(doc) if doc.language.is_some() => "Source code",
        Body::Text(_) => "Text file",
        Body::Image { kind, .. } | Body::Unavailable { kind, .. } => *kind,
    });
    format!("{kind} · {}", size(loaded.map_or(preview.entry.size, |loaded| loaded.size)))
}

pub fn view(s: &State, preview: &Preview, window: (f32, f32), p: &Palette) -> El {
    let width = (window.0 - 72.0).clamp(360.0, 1050.0);
    let height = (window.1 - 100.0).clamp(300.0, 760.0);
    let header = row()
        .h(55.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(preview.entry.name.clone()).font(font::HEADLINE).color(p.text).truncate())
                .child(text(metadata(preview)).font(font::CAPTION).color(p.text_secondary)),
        )
        .child(
            button("file-preview-previous", "Previous", false, p)
                .disabled(s.files.preview_neighbor(-1).is_none())
                .on_press(|s: &mut State| s.step_file_preview(-1)),
        )
        .child(
            button("file-preview-next", "Next", false, p)
                .disabled(s.files.preview_neighbor(1).is_none())
                .on_press(|s: &mut State| s.step_file_preview(1)),
        )
        .child(
            button("file-preview-download", "Download", false, p)
                .disabled(!preview.entry.transferable() || !s.files.can_transfer())
                .on_press(|s: &mut State, tx: &mut Tx| {
                    if let Some(entry) = s.files.preview.as_ref().map(|preview| preview.entry.clone()) {
                        s.close_file_preview();
                        s.choose_file_download(vec![entry], tx);
                    }
                }),
        )
        .child(icon_button("file-preview-close", &icons::X, "Close Preview", p).on_press(State::close_file_preview));
    let body = match preview.loaded.as_ref() {
        None => col()
            .grow(1.0)
            .center()
            .gap(8.0)
            .child(spinner(18.0, p))
            .child(text("Opening preview…").font(font::CALLOUT).color(p.text_secondary)),
        Some(Err(error)) => unavailable(Some(&error.message), false, p),
        Some(Ok(Loaded { body: Body::Unavailable { can_read_first, .. }, .. })) => {
            unavailable(None, *can_read_first, p)
        }
        Some(Ok(Loaded { body: Body::Text(doc), .. })) => document(preview, doc, p),
        Some(Ok(Loaded { body: Body::Image { image, kind }, .. })) => {
            let natural = image.intrinsic_size().unwrap_or([1.0, 1.0]);
            let picture = el().pixels(image.pixels()).role("img").label(preview.entry.name.clone());
            Stage::new(|s: &mut State| &mut s.files.preview.as_mut().unwrap().zoom, natural, picture)
                .grows(*kind == "SVG image")
                .build(&preview.zoom, &Kit::neutral(p.dark), [width - 2.0, height - 58.0])
        }
    };
    let content = col()
        .key(CONTENT)
        .h(height)
        .w_full()
        .min_h(0.0)
        .clip_soft(12.0)
        .focusable(true)
        .label(format!("Preview of {}", preview.entry.name))
        .on_key_preview(key)
        .child(header)
        .child(hairline_h(p))
        .child(body);
    sheet("file-preview", width, content, p, State::close_file_preview)
}

fn unavailable(error: Option<&str>, can_read_first: bool, p: &Palette) -> El {
    col()
        .grow(1.0)
        .center()
        .gap(8.0)
        .padding(16.0)
        .child(text("No preview available").font(font::HEADLINE).color(p.text))
        .children(error.map(|detail| text(detail.to_string()).font(font::CALLOUT).color(p.text_secondary).wrap()))
        .children(can_read_first.then(|| {
            button("file-preview-prefix", &format!("Show first {FIRST_KB} KB"), false, p)
                .on_press(State::preview_first_bytes)
        }))
}

fn document(preview: &Preview, doc: &Document, p: &Palette) -> El {
    let render = doc.markdown && !preview.source;
    let controls = row()
        .h(34.0)
        .px(14.0)
        .gap(8.0)
        .center_y()
        .children(doc.markdown.then(|| {
            segmented(
                "file-preview-mode",
                &[(false, "Rendered"), (true, "Source")],
                preview.source,
                p,
                |s: &mut State, source| {
                    if let Some(preview) = s.files.preview.as_mut() {
                        preview.source = source;
                        if !source {
                            preview.clear_find();
                        }
                    }
                },
            )
            .w(160.0)
        }))
        .children(doc.partial.then(|| caption(format!("Showing first {FIRST_KB} KB"), p)))
        .children(
            (render && doc.rendered_markdown().len() < doc.text.len())
                .then(|| caption(format!("Showing first {MARKDOWN_KB} KB in Rendered"), p)),
        )
        .child(el().grow(1.0))
        .children((!render && doc.pages.len() > 1).then(|| page_controls(preview, doc.pages.len(), p)))
        .child(icon_button("file-preview-find", &icons::SEARCH, "Find in file", p).on_press(open_find));
    let body = if render { markdown(doc.rendered_markdown(), p) } else { source(preview, doc, p) };
    col()
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .fill(p.canvas)
        .child(controls)
        .child(hairline_h(p))
        .children(preview.find.as_ref().map(|q| find_bar(preview, q, p)))
        .child(body)
}

/// Markdown as the file preview draws it, in a scrolling column.
pub fn markdown(text: &str, p: &Palette) -> El {
    markdown_body(text, p).scroll(ScrollSpec::default()).grow(1.0).min_h(0.0)
}

/// The same, without its own scroll: for a page that scrolls.
pub fn markdown_body(text: &str, p: &Palette) -> El {
    col().w_full().padding(18.0).child(markdown_text(text, p))
}

/// Markdown in the same style, with no padding or scroll of its own: a manager's reply in its chat.
pub fn markdown_text(text: &str, p: &Palette) -> El {
    let style = MarkdownStyle::neutral(p.dark)
        .text(p.text)
        .muted(p.text_secondary)
        .link(p.accent)
        .body_font(font::CALLOUT)
        .code_block_font(font::MONO)
        .code_block(p.surface, p.border)
        .prose_width(720.0);
    Markdown::new(text)
        .tasks_read_only()
        .selectable(true)
        .link_menu(false)
        .autolink(false)
        .scroll_wide(true)
        .render(&style)
}

fn caption(label: String, p: &Palette) -> El {
    text(label).font(font::CAPTION).color(p.text_secondary)
}

fn page_controls(preview: &Preview, count: usize, p: &Palette) -> El {
    row()
        .gap(6.0)
        .center_y()
        .child(
            button("file-page-back", "‹", false, p)
                .label("Previous page")
                .disabled(preview.page == 0)
                .on_press(|s: &mut State| s.files.preview.as_mut().unwrap().move_page(-1)),
        )
        .child(caption(format!("Page {} of {count}", preview.page + 1), p))
        .child(
            button("file-page-forward", "›", false, p)
                .label("Next page")
                .disabled(preview.page + 1 == count)
                .on_press(|s: &mut State| s.files.preview.as_mut().unwrap().move_page(1)),
        )
}

fn find_bar(preview: &Preview, query: &TextEdit, p: &Palette) -> El {
    let count = preview.matches.len();
    let summary = if !preview.searched() {
        String::new()
    } else if count == 0 {
        "No matches".into()
    } else if count > 10_000 {
        format!("{} of 10,000+", preview.active_match + 1)
    } else {
        format!("{} of {count}", preview.active_match + 1)
    };
    row()
        .gap(8.0)
        .px(14.0)
        .py(8.0)
        .center_y()
        .child(
            field(FIND, query, "Find in file", true, p)
                .grow(1.0)
                .on_edit(|s: &mut State| s.files.preview.as_mut().unwrap().find.as_mut().unwrap())
                .on_submit(|s: &mut State, tx: &mut Tx| search(s, 1, tx)),
        )
        .child(caption(summary, p))
        .child(
            button("file-find-prev", "Previous match", false, p)
                .on_press(|s: &mut State, tx: &mut Tx| search(s, -1, tx)),
        )
        .child(button("file-find-next", "Next match", false, p).on_press(|s: &mut State, tx: &mut Tx| search(s, 1, tx)))
        .child(icon_button("file-find-close", &icons::X, "Close Find", p).on_press(|s: &mut State, tx: &mut Tx| {
            s.files.preview.as_mut().unwrap().clear_find();
            tx.focus_when_shown(CONTENT, false);
        }))
}

fn source(preview: &Preview, doc: &Document, p: &Palette) -> El {
    let page = &doc.pages[preview.page];
    let code = &doc.text[page.range.clone()];
    let mut gutter = String::new();
    let lines = code.split('\n').count();
    for line in page.first_line..page.first_line + lines {
        if !gutter.is_empty() {
            gutter.push('\n');
        }
        gutter.push_str(&format!("{line:>5}"));
    }
    let theme = syntax::SyntaxTheme::neutral(p.dark);
    let spans = theme.spans(&syntax::Highlighter::builtin().highlight(doc.language.as_deref(), code), 0);
    let matches =
        preview.matches.iter().enumerate().filter(|(_, (page, _))| *page == preview.page).map(|(index, (_, hit))| {
            let bg = if index == preview.active_match { p.accent.alpha(0.45) } else { p.accent.alpha(0.23) };
            TextHighlight::new(hit.clone(), bg).key(format!("file-match-{index}"))
        });
    row()
        .key(format!("file-source-page-{}-{}", preview.entry.path, preview.page))
        .padding(14.0)
        .gap(13.0)
        .child(text(gutter).font(font::MONO).color(p.text_tertiary).a11y_hidden())
        .child(rich(code.to_string(), spans).font(font::MONO).color(p.text).selectable(true).text_highlights(matches))
        .scroll(ScrollSpec::default())
        .scroll_xy()
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
}
