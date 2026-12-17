//! The conversation as the chat shows it (SPEC §3, board 24): your messages and what answered
//! them, tool calls as one line per run, the manager's tasks where it started them, its reports,
//! and every background update between two of your messages folded into one line.
//!
//! Never folded: your messages and the replies to them, a new report, a failed task. Those that
//! fall among the updates show after the fold, in their order.

use super::thread::{self, Call, End, Kind, Piece, Turn};

/// A task the manager started, placed at its start.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskMark {
    /// Its box id on the manager's computer.
    pub id: String,
    pub second: i64,
}

/// A report the manager wrote, placed when it was written.
#[derive(Clone, Debug, PartialEq)]
pub struct ReportMark {
    pub path: String,
    pub title: String,
    pub second: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UpdateRow {
    pub key: String,
    pub second: i64,
    /// The first line of what the manager's agent answered it, else its summary.
    pub text: String,
}

/// One line of the chat.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    /// A time over what follows: the first item, a new day, or your message after an hour's quiet.
    Day {
        key: String,
        second: i64,
    },
    Mine {
        key: String,
        text: String,
        second: i64,
    },
    Reply {
        key: String,
        text: String,
        live: bool,
        second: i64,
    },
    Tools {
        key: String,
        summary: String,
        calls: Vec<Call>,
        running: bool,
    },
    /// The turn ended without its reply: it was interrupted.
    Stopped {
        key: String,
    },
    /// Background updates, oldest first.
    Updates {
        key: String,
        rows: Vec<UpdateRow>,
    },
    /// Tasks started together, in one card.
    Tasks {
        key: String,
        ids: Vec<String>,
    },
    Report {
        key: String,
        path: String,
        title: String,
        second: i64,
    },
}

impl Item {
    pub fn key(&self) -> &str {
        match self {
            Item::Day { key, .. }
            | Item::Mine { key, .. }
            | Item::Reply { key, .. }
            | Item::Tools { key, .. }
            | Item::Stopped { key }
            | Item::Updates { key, .. }
            | Item::Tasks { key, .. }
            | Item::Report { key, .. } => key,
        }
    }
}

/// The most characters of an update's line.
const ROW_CHARS: usize = 120;

/// Your message after this long a quiet gets a time over it.
const QUIET: i64 = 3_600;

/// A turn's lines, before folding.
enum Line {
    Item(Item, i64),
    Update(UpdateRow),
}

fn first_line(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    Some(thread::cut(line, ROW_CHARS))
}

fn lines(turn: &Turn) -> Vec<Line> {
    match turn.kind {
        Kind::Internal => Vec::new(),
        Kind::Background => {
            let text = turn
                .last_reply()
                .and_then(|(text, _)| first_line(&text))
                .or_else(|| turn.summary().and_then(|s| first_line(&s)))
                .unwrap_or_else(|| "An update".to_owned());
            vec![Line::Update(UpdateRow { key: turn.key.clone(), second: turn.second, text })]
        }
        Kind::Mine => {
            let mut out = vec![Line::Item(
                Item::Mine { key: turn.key.clone(), text: turn.prompt.clone(), second: turn.second },
                turn.second,
            )];
            let mut replies = turn.replies().into_iter().peekable();
            for piece in &turn.pieces {
                match piece {
                    Piece::Tools { key, second, calls } => out.push(Line::Item(
                        Item::Tools {
                            key: key.clone(),
                            summary: thread::tools_summary(calls),
                            calls: calls.clone(),
                            running: calls.iter().any(|c| c.output.is_none()) && turn.end == End::Open,
                        },
                        *second,
                    )),
                    Piece::Message(m) => {
                        if let Some((key, text, live, second)) = replies.next_if(|r| r.0 == m.id) {
                            out.push(Line::Item(Item::Reply { key, text, live, second }, second));
                        }
                    }
                }
            }
            // What only Stop said (Codex's reply, or a last message never shown in pieces).
            for (key, text, live, second) in replies {
                out.push(Line::Item(Item::Reply { key, text, live, second }, second));
            }
            if turn.end == End::Stopped {
                let at = turn.end_second.unwrap_or(turn.second);
                out.push(Line::Item(Item::Stopped { key: format!("{}-stopped", turn.key) }, at));
            }
            out
        }
    }
}

/// The chat's lines from its turns, its tasks and its reports.
pub fn items(turns: &[Turn], tasks: &[TaskMark], reports: &[ReportMark]) -> Vec<Item> {
    let mut lines: Vec<Line> = turns.iter().flat_map(lines).collect();
    // Tasks and reports go after everything said up to their second.
    let mut marks: Vec<(i64, Item)> = tasks
        .iter()
        .map(|t| (t.second, Item::Tasks { key: format!("task-{}", t.id), ids: vec![t.id.clone()] }))
        .chain(reports.iter().map(|r| {
            let item = Item::Report {
                key: format!("report-{}", r.path),
                path: r.path.clone(),
                title: r.title.clone(),
                second: r.second,
            };
            (r.second, item)
        }))
        .collect();
    marks.sort_by_key(|(second, _)| *second);
    for (second, item) in marks {
        let at = lines.iter().position(|l| line_second(l) > second).unwrap_or(lines.len());
        lines.insert(at, Line::Item(item, second));
    }
    let mut out: Vec<(Item, i64)> = Vec::new();
    // Where this stretch's fold sits, and its rows.
    let mut fold: Option<usize> = None;
    for line in lines {
        match line {
            Line::Update(row) => match fold {
                Some(at) => {
                    if let (Item::Updates { rows, .. }, _) = &mut out[at] {
                        rows.push(row);
                    }
                }
                None => {
                    let second = row.second;
                    fold = Some(out.len());
                    out.push((Item::Updates { key: format!("updates-{}", row.key), rows: vec![row] }, second));
                }
            },
            Line::Item(item, second) => {
                if matches!(item, Item::Mine { .. }) {
                    fold = None;
                }
                // Tasks started together share a card.
                if let (Item::Tasks { ids, .. }, Some((Item::Tasks { ids: before, .. }, _))) = (&item, out.last_mut()) {
                    before.extend(ids.iter().cloned());
                    continue;
                }
                out.push((item, second));
            }
        }
    }
    with_days(out)
}

fn line_second(line: &Line) -> i64 {
    match line {
        Line::Item(_, second) => *second,
        Line::Update(row) => row.second,
    }
}

/// A time over the first line, over a new day's first, and over your message after a quiet hour.
fn with_days(items: Vec<(Item, i64)>) -> Vec<Item> {
    let mut out = Vec::with_capacity(items.len() + 4);
    let mut previous: Option<i64> = None;
    for (item, second) in items {
        let day = |s: i64| chrono::DateTime::from_timestamp(s, 0).map(|t| t.with_timezone(&chrono::Local).date_naive());
        let marked = match previous {
            None => true,
            Some(before) => {
                day(before) != day(second) || (matches!(item, Item::Mine { .. }) && second - before >= QUIET)
            }
        };
        if marked {
            out.push(Item::Day { key: format!("day-{}", item.key()), second });
        }
        previous = Some(second);
        out.push(item);
    }
    out
}

/// While an update is being handled: whose it is (*Handling an update from {name}*). `Some("")`
/// when its summary names no one.
pub fn handling(turns: &[Turn]) -> Option<String> {
    let last = turns.iter().rev().find(|t| t.kind != Kind::Internal)?;
    (last.kind == Kind::Background && last.end == End::Open).then(|| last.update_name().unwrap_or_default())
}

/// Your last message is still being answered.
pub fn working(turns: &[Turn]) -> bool {
    turns.iter().rev().find(|t| t.kind != Kind::Internal).is_some_and(|t| t.end == End::Open)
}

/// The last reply to you, and when: never one to a background update.
pub fn last_said(turns: &[Turn]) -> Option<(String, i64)> {
    turns.iter().rev().filter(|t| t.kind == Kind::Mine).find_map(Turn::last_answer)
}
