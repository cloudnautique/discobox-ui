//! The chat lane's area (Act 6, SPEC §3, boards 18 and 24): a manager's conversation, read only.
//! The thread is drawn by `psycho/chat/view.tsx`; each reply's Markdown is Rust's (the renderer
//! Reports use), handed to the script as a slot. The message box is `composer`'s.

use super::boxes::{self, BoxItem, BoxKey};
use crate::app::{BoxRef, Host, State};
use crate::features::chat::{Conversation, Item, ReportMark, TaskMark, UpdateRow, fold};
use crate::model::Sandbox;
use serde::{Deserialize, Serialize};

/// What the chat may show.
#[derive(Clone, Debug, Default, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ChatModel {
    /// The manager's name.
    pub name: String,
    /// Its avatar, beside its replies.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub manager: Option<BoxItem>,
    /// The first read has landed.
    pub loaded: bool,
    /// The last read failed (shown only when there is nothing to show instead).
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// More above what was read, and whether it is being read.
    pub older: bool,
    pub reading_older: bool,
    pub items: Vec<ChatItem>,
    /// *Handling an update from {name}*: the update being handled, while it is.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handling: Option<String>,
    /// Your last message is still being answered.
    pub working: bool,
    /// The manager's box is stopped.
    pub stopped: bool,
    pub animate: bool,
}

/// One line of the chat (SPEC §6 `ChatItem`; *asked* comes with asks, slice 5).
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(tag = "is", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ChatItem {
    Mine {
        key: String,
        text: String,
        when: String,
        /// *About {name}*: the task it was sent about (its first line, shown as a chip).
        #[cfg_attr(test, ts(optional))]
        #[serde(skip_serializing_if = "Option::is_none")]
        about: Option<String>,
        sent: super::composer::Arrival,
        /// The message this window sent, for *Send again*.
        #[cfg_attr(test, ts(optional))]
        #[serde(skip_serializing_if = "Option::is_none")]
        send: Option<u32>,
        /// *It'll read this at its next step*: sent while it worked, and not yet answered.
        next: bool,
    },
    /// Its Markdown is the slot `chat-reply-{key}`.
    Reply {
        key: String,
        live: bool,
        when: String,
        /// Here so the script draws again when it changes.
        text: String,
    },
    Tools {
        key: String,
        text: String,
        calls: Vec<ToolCall>,
        open: bool,
        running: bool,
    },
    /// Tasks it started together.
    Tasks {
        key: String,
        tasks: Vec<TaskRow>,
    },
    Updates {
        key: String,
        /// *38 updates overnight*.
        text: String,
        /// *18:24 to 07:52*.
        span: String,
        /// Newest first, as many as show.
        rows: Vec<UpdateLine>,
        open: bool,
        /// How many more there are below the shown rows.
        earlier: u32,
    },
    Report {
        key: String,
        path: String,
        title: String,
        when: String,
    },
    /// The turn ended with no reply: it was interrupted.
    Stopped {
        key: String,
    },
    Day {
        key: String,
        text: String,
    },
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ToolCall {
    pub tool: String,
    /// What it was given, cut at 2,000 characters.
    pub input: String,
    /// What it gave back, cut the same; none while it runs.
    #[cfg_attr(test, ts(optional))]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TaskRow {
    pub item: BoxItem,
    /// How long it has been going: *4 min*; *stopped* when it isn't running.
    pub when: String,
}

#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub struct UpdateLine {
    pub key: String,
    /// *07:52*.
    pub when: String,
    pub text: String,
}

/// A manager's sidebar line: what it last said to you, and when.
#[derive(Clone, Debug, Hash, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SaidLine {
    pub text: String,
    /// *now*, *5 min*, *Mon*, *9 Dec*.
    pub when: String,
}

/// The most characters of a sidebar line.
const SAID_CHARS: usize = 120;

/// The first sentence of `text`, cleaned: no Markdown marks at its start, no control characters,
/// one space between words, and cut.
pub fn first_sentence(text: &str) -> String {
    let line = text
        .lines()
        .map(|l| l.trim().trim_start_matches(['#', '-', '*', '>', ' ']).trim())
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    let clean: String = line.chars().filter(|c| !c.is_control()).filter(|c| !matches!(c, '`' | '*')).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = clean.char_indices().find_map(|(i, c)| {
        let next = clean[i + c.len_utf8()..].chars().next();
        (matches!(c, '.' | '!' | '?') && next.is_none_or(char::is_whitespace)).then_some(i + c.len_utf8())
    });
    let sentence = end.map_or(clean.as_str(), |end| &clean[..end]);
    crate::features::chat::thread::cut(sentence, SAID_CHARS)
}

/// *now*, *5 min*, *3 hr* within a day; then *Mon* within the week; then *9 Dec*, and the year
/// when it isn't this one.
pub fn sidebar_when(second: i64, now: f64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let ago = now as i64 - second;
    if (0..86_400).contains(&ago) {
        return super::home::short_ago(ago);
    }
    let (Some(at), Some(today)) =
        (Local.timestamp_opt(second, 0).single(), Local.timestamp_opt(now as i64, 0).single())
    else {
        return String::new();
    };
    match (today.date_naive() - at.date_naive()).num_days() {
        0..=6 => at.format("%a").to_string(),
        _ if at.year() == today.year() => format!("{} {}", at.day(), at.format("%b")),
        _ => format!("{} {} {}", at.day(), at.format("%b"), at.year()),
    }
}

/// What manager `b` last said to you, for its sidebar row.
pub fn said(s: &State, h: &Host, b: &Sandbox) -> Option<SaidLine> {
    let c = s.chat_conversation(&BoxRef::new(h.id(), &b.id))?;
    let (text, second) = fold::last_said(c.turns())?;
    let now = crate::features::usage::unix_now() as f64;
    Some(SaidLine { text: first_sentence(&text), when: sidebar_when(second, now) })
}

/// What a script may ask of the chat (`Action::Chat`). Each acts on the manager whose chat is
/// open, and names what it was drawn for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "../psycho/model/chat.ts"))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum ChatAction {
    /// Opens or closes a tool run or a fold of updates, by its key.
    Toggle { key: String },
    /// *Show N earlier* in an open fold.
    ShowEarlier { key: String },
    /// *Load earlier messages*.
    Older {},
    /// *Open terminal*, *Check the terminal*, *Answer in terminal*.
    OpenTerminal {},
    /// Enter, or the send button: what is in the manager's message box.
    Send { manager: BoxKey },
    /// *Send again* on a message that may not have arrived: the person's choice.
    SendAgain { manager: BoxKey, id: u32 },
    /// *Stop*: Escape to its agent, once.
    Stop { manager: BoxKey },
    /// ✕ on the *About* chip.
    LeaveTaskOff { manager: BoxKey },
    /// *Start*, for a stopped manager.
    Start { manager: BoxKey },
    /// *Sign in again*: the Harnesses flow for its harness.
    SignIn { manager: BoxKey },
    /// A task row: the task, when it is one of this manager's.
    OpenTask { key: BoxKey },
    /// A report row: the Reports tab on it.
    OpenReport { path: String },
}

/// The chat of the selected manager, when its Chat tab is open.
pub fn shown(s: &State) -> Option<(&Host, &Sandbox)> {
    let open = s.selected_manager().is_some() && s.manager_tab() == crate::features::shell::ManagerTab::Chat;
    open.then(|| s.selected_box()).flatten()
}

/// *Today, 14:02*, *Yesterday, 18:20*, *Monday, 09:00*, *2 December, 09:00*, and the year when it
/// isn't this one; in this computer's time.
pub fn day_text(second: i64, now: f64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let (Some(at), Some(today)) =
        (Local.timestamp_opt(second, 0).single(), Local.timestamp_opt(now as i64, 0).single())
    else {
        return String::new();
    };
    let days = (today.date_naive() - at.date_naive()).num_days();
    let day = match days {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        2..=6 => at.format("%A").to_string(),
        _ if at.year() == today.year() => format!("{} {}", at.day(), at.format("%B")),
        _ => format!("{} {} {}", at.day(), at.format("%B"), at.year()),
    };
    format!("{day}, {}", at.format("%H:%M"))
}

/// *14:02* in this computer's time.
pub fn clock(second: i64) -> String {
    use chrono::{Local, TimeZone};
    Local.timestamp_opt(second, 0).single().map(|t| t.format("%H:%M").to_string()).unwrap_or_default()
}

/// The fold's line: *38 updates*, or *38 updates overnight* when it runs past midnight.
pub fn updates_text(rows: &[UpdateRow]) -> (String, String) {
    use chrono::{Local, TimeZone};
    let n = rows.len();
    let (first, last) = (rows.first().map_or(0, |r| r.second), rows.last().map_or(0, |r| r.second));
    let day = |s: i64| Local.timestamp_opt(s, 0).single().map(|t| t.date_naive());
    let overnight = day(first) != day(last);
    let words = if n == 1 { "1 update".to_owned() } else { format!("{n} updates") };
    let text = if overnight { format!("{words} overnight") } else { words };
    let span = if clock(first) == clock(last) || n == 1 {
        clock(first)
    } else {
        format!("{} to {}", clock(first), clock(last))
    };
    (text, span)
}

/// How long a task has been going: *4 min*, *2 hr*, *3 days*; its start date after a week.
pub fn task_when(b: &Sandbox, started: Option<i64>, now: f64) -> String {
    if !b.has_running_runtime() {
        return b.lifecycle().title().to_lowercase();
    }
    let Some(started) = started else { return String::new() };
    let seconds = (now as i64 - started).max(0);
    match seconds {
        ..3_600 => format!("{} min", (seconds / 60).max(1)),
        3_600..86_400 => format!("{} hr", seconds / 3_600),
        86_400..172_800 => "1 day".to_owned(),
        172_800..604_800 => format!("{} days", seconds / 86_400),
        _ => {
            use chrono::{Local, TimeZone};
            Local.timestamp_opt(started, 0).single().map(|t| t.format("%-d %b").to_string()).unwrap_or_default()
        }
    }
}

/// When a box was made, in whole seconds.
pub fn created(b: &Sandbox) -> Option<i64> {
    let at = b.created_at.as_deref()?;
    chrono::DateTime::parse_from_rfc3339(at).ok().map(|t| t.timestamp())
}

/// The manager's tasks, placed where it started them: by parent, and start time.
pub fn task_marks(h: &Host, b: &Sandbox) -> Vec<TaskMark> {
    h.boxes()
        .iter()
        .filter(|t| t.parent_sandbox_id.as_deref() == Some(b.id.as_str()) && !t.is_archived())
        .filter_map(|t| Some(TaskMark { id: t.id.clone(), second: created(t)? }))
        .collect()
}

/// Its reports, placed when they were written.
pub fn report_marks(s: &State, h: &Host, b: &Sandbox) -> Vec<ReportMark> {
    let Some(files) = s.manager_files(&BoxRef::new(h.id(), &b.id)) else { return Vec::new() };
    files
        .reports
        .iter()
        .filter_map(|r| {
            let second = r.modified? as i64;
            Some(ReportMark { path: r.path.clone(), title: r.name.clone(), second })
        })
        .collect()
}

fn item(s: &State, h: &Host, b: &Sandbox, c: &Conversation, line: Item, now: f64) -> Option<ChatItem> {
    Some(match line {
        Item::Day { key, second } => ChatItem::Day { key, text: day_text(second, now) },
        Item::Mine { key, text, second } => {
            let (about, text) = match crate::features::chat::About::read(&text) {
                Some((name, rest)) => (Some(name), rest),
                None => (None, text),
            };
            let target = BoxRef::new(h.id(), &b.id);
            let answered = c.turns().iter().find(|t| t.key == key).is_none_or(|t| !t.replies().is_empty());
            let next = !answered && c.working() && s.chat_outbox(&target).is_some_and(|o| o.sent_while_working(&key));
            let sent = super::composer::Arrival::Sent;
            ChatItem::Mine { key, text, when: clock(second), about, sent, send: None, next }
        }
        Item::Reply { key, text, live, second } => ChatItem::Reply { key, live, when: clock(second), text },
        Item::Tools { key, summary, calls, running } => ChatItem::Tools {
            open: c.is_open(&key),
            key,
            text: summary,
            calls: calls.into_iter().map(|c| ToolCall { tool: c.tool, input: c.input, output: c.output }).collect(),
            running,
        },
        Item::Stopped { key } => ChatItem::Stopped { key },
        Item::Updates { key, rows } => {
            let (text, span) = updates_text(&rows);
            let shown = c.shown(&key);
            let lines: Vec<UpdateLine> = rows
                .iter()
                .rev()
                .take(shown)
                .map(|r| UpdateLine { key: r.key.clone(), when: clock(r.second), text: r.text.clone() })
                .collect();
            let earlier = rows.len().saturating_sub(lines.len()) as u32;
            ChatItem::Updates { open: c.is_open(&key), key, text, span, rows: lines, earlier }
        }
        Item::Tasks { key, ids } => {
            let tasks: Vec<TaskRow> = ids
                .iter()
                .filter_map(|id| h.find(id))
                .map(|t| TaskRow { item: boxes::item(s, h, t), when: task_when(t, created(t), now) })
                .collect();
            if tasks.is_empty() {
                return None;
            }
            ChatItem::Tasks { key, tasks }
        }
        Item::Report { key, path, title, second } => {
            ChatItem::Report { key, path, title, when: format!("Report \u{b7} {}", clock(second)) }
        }
    })
}

/// The chat's model for manager `b`.
pub fn model(s: &State, h: &Host, b: &Sandbox, animate: bool) -> ChatModel {
    let now = crate::features::usage::unix_now() as f64;
    let manager = Some(boxes::item(s, h, b));
    let stopped = !b.has_running_runtime();
    let target = BoxRef::new(h.id(), &b.id);
    // Your messages on their way, after what was read.
    let outgoing = s.chat_outbox(&target).map(|o| o.items.iter().map(super::composer::outgoing).collect::<Vec<_>>());
    let Some(c) = s.chat_conversation(&target) else {
        let items = outgoing.unwrap_or_default();
        return ChatModel { name: b.title().into_owned(), manager, stopped, animate, items, ..ChatModel::default() };
    };
    let lines = fold::items(c.turns(), &task_marks(h, b), &report_marks(s, h, b));
    let mut items: Vec<ChatItem> = lines.into_iter().filter_map(|line| item(s, h, b, c, line, now)).collect();
    items.extend(outgoing.unwrap_or_default());
    ChatModel {
        name: b.title().into_owned(),
        manager,
        loaded: c.loaded(),
        error: c.error().map(str::to_owned),
        older: c.older(),
        reading_older: c.reading_older(),
        items,
        handling: fold::handling(c.turns()),
        working: c.working() && !stopped,
        stopped,
        animate,
    }
}

/// The replies' Markdown, as slots for the script.
pub fn reply_slots(m: &ChatModel, p: &crate::theme::Palette) -> Vec<(String, rune::El)> {
    m.items
        .iter()
        .filter_map(|i| match i {
            ChatItem::Reply { key, text, .. } => {
                Some((format!("chat-reply-{key}"), crate::ui::file_preview::markdown_text(text, p)))
            }
            _ => None,
        })
        .collect()
}

pub fn apply(s: &mut State, action: ChatAction) {
    let Some(target) = shown(s).map(|(h, b)| BoxRef::new(h.id(), &b.id)) else { return };
    // A press acts on the manager it was drawn for, and only while its chat is the one open.
    let drawn_for = match &action {
        ChatAction::Send { manager }
        | ChatAction::SendAgain { manager, .. }
        | ChatAction::Stop { manager }
        | ChatAction::LeaveTaskOff { manager }
        | ChatAction::Start { manager }
        | ChatAction::SignIn { manager } => Some(manager.as_ref()),
        _ => None,
    };
    if drawn_for.is_some_and(|m| m != target) {
        return;
    }
    match action {
        ChatAction::Send { .. } => s.send_chat(&target),
        ChatAction::SendAgain { id, .. } => s.send_chat_again(&target, u64::from(id)),
        ChatAction::Stop { .. } => s.stop_chat(&target),
        ChatAction::LeaveTaskOff { .. } => s.leave_task_off_chat(&target),
        ChatAction::Start { .. } => {
            if s.find_box(&target).is_some_and(|b| !b.has_running_runtime()) {
                s.box_action(&target, "start", None);
            }
        }
        ChatAction::SignIn { .. } => {
            let harness = s.find_box(&target).and_then(|b| b.config.harness_config_id.clone());
            if let Some(harness) = harness {
                s.open_harnesses(crate::features::shell::HarnessTab::Harnesses);
                s.start_sign_in(&target.host, &harness);
            }
        }
        ChatAction::Toggle { key } => s.toggle_chat_item(&target, &key),
        ChatAction::ShowEarlier { key } => s.show_earlier_updates(&target, &key),
        ChatAction::Older {} => s.read_older_chat(&target),
        ChatAction::OpenTerminal {} => s.show_manager_in_pane(crate::features::shell::ManagerPaneTab::Terminal),
        ChatAction::OpenTask { key } => {
            // Only a task of the manager whose chat this is.
            let ours = s
                .host(&key.host)
                .filter(|h| h.id() == target.host)
                .and_then(|h| h.find(&key.id))
                .is_some_and(|t| t.parent_sandbox_id.as_deref() == Some(target.id.as_str()));
            if ours {
                s.open_task_in_pane(key.as_ref());
            }
        }
        ChatAction::OpenReport { path } => {
            let known = s.manager_files(&target).is_some_and(|f| f.reports.iter().any(|r| r.path == path));
            if known {
                s.set_manager_tab(crate::features::shell::ManagerTab::Reports);
                s.select_manager_report(&path);
            }
        }
    }
}
