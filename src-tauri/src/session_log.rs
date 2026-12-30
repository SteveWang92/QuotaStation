//! What was said and done in one session, read from its client's own log when it is opened.
//!
//! Nothing here is stored, logged or exported: a page of turns goes to the window that asked
//! for it and is gone when the window lets go of it. Each provider's reader turns its own
//! records into the calls on [`LogBuilder`], so both read as one conversation.

use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader},
    path::PathBuf,
};

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;

use crate::providers::{self, ProviderKind};

/// How much of a message, and of a tool's input or output, is sent before it is asked for in
/// full. A single tool output can run to megabytes.
const MESSAGE_LIMIT: usize = 20_000;
const TOOL_LIMIT: usize = 1_500;
const SUMMARY_LIMIT: usize = 160;

/// One page of a session's conversation, oldest turn first.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionLog {
    pub turns: Vec<Turn>,
    pub total_turns: usize,
    pub timing: SessionTiming,
}

/// The middle value over the session's replies, `None` where the log does not say.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionTiming {
    pub first_token_ms: Option<i64>,
    pub tokens_per_second: Option<f64>,
}

/// A prompt and everything done to answer it. A log can open with work no prompt asked for.
#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    /// Its place in the session, counted from nought.
    pub index: usize,
    pub started_at: Option<String>,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryKind {
    Prompt,
    Reply,
    Thinking,
    Tool,
    /// Something the client put into the conversation, such as a finished background task.
    Note,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    /// The entry's place in the log, which asks for it again in full.
    pub id: usize,
    pub kind: EntryKind,
    /// A tool's name and the one line that says what it was used for.
    pub name: Option<String>,
    pub summary: Option<String>,
    pub text: String,
    pub output: Option<String>,
    pub failed: bool,
    /// Whether any of the text was left out.
    pub clipped: bool,
}

/// Gathers a log's records into turns.
#[derive(Default)]
pub struct LogBuilder {
    turns: Vec<Turn>,
    /// Where each tool call was filed, by the client's id for it, until its output arrives.
    calls: HashMap<String, (usize, usize)>,
    entries: usize,
    /// The one entry to keep whole.
    whole: Option<usize>,
}

impl LogBuilder {
    pub fn into_turns(self) -> Vec<Turn> {
        self.turns
    }

    pub fn prompt(&mut self, text: &str, at: Option<&str>) {
        self.turns.push(Turn {
            index: self.turns.len(),
            started_at: at.map(str::to_string),
            entries: Vec::new(),
        });
        self.push(EntryKind::Prompt, text, MESSAGE_LIMIT);
    }

    pub fn reply(&mut self, text: &str) {
        self.push(EntryKind::Reply, text, MESSAGE_LIMIT);
    }

    pub fn thinking(&mut self, text: &str) {
        self.push(EntryKind::Thinking, text, MESSAGE_LIMIT);
    }

    pub fn note(&mut self, text: &str) {
        self.push(EntryKind::Note, text, MESSAGE_LIMIT);
    }

    pub fn tool(&mut self, call: &str, name: &str, input: &Value) {
        let Some(place) = self.push(EntryKind::Tool, &input_text(input), TOOL_LIMIT) else {
            return;
        };
        let entry = &mut self.turns[place.0].entries[place.1];
        entry.name = Some(name.to_string());
        entry.summary = summary_of(input);
        self.calls.insert(call.to_string(), place);
    }

    pub fn tool_output(&mut self, call: &str, text: &str, failed: bool) {
        let Some((turn, entry)) = self.calls.remove(call) else { return };
        let entry = &mut self.turns[turn].entries[entry];
        let (output, clipped) = clip(text, TOOL_LIMIT, self.whole == Some(entry.id));
        entry.output = Some(output);
        entry.clipped |= clipped;
        entry.failed = failed;
    }

    /// Files an entry under the turn in progress and says where. A tool call is filed even
    /// when it has no input; anything else with no text says nothing.
    fn push(&mut self, kind: EntryKind, text: &str, limit: usize) -> Option<(usize, usize)> {
        let text = text.trim();
        if text.is_empty() && kind != EntryKind::Tool {
            return None;
        }
        if self.turns.is_empty() {
            self.turns.push(Turn::default());
        }
        let id = self.entries;
        self.entries += 1;
        let (text, clipped) = clip(text, limit, self.whole == Some(id));
        let turn = self.turns.len() - 1;
        let entries = &mut self.turns[turn].entries;
        entries.push(Entry {
            id,
            kind,
            name: None,
            summary: None,
            text,
            output: None,
            failed: false,
            clipped,
        });
        Some((turn, entries.len() - 1))
    }
}

fn clip(text: &str, limit: usize, whole: bool) -> (String, bool) {
    match text.char_indices().nth(limit) {
        Some((end, _)) if !whole => (text[..end].to_string(), true),
        _ => (text.to_string(), false),
    }
}

/// A tool's input as `name: value` lines, with text values written out rather than escaped.
fn input_text(input: &Value) -> String {
    match input {
        Value::String(text) => text.clone(),
        Value::Object(fields) => fields
            .iter()
            .map(|(name, value)| match value {
                Value::String(text) if text.contains('\n') => format!("{name}:\n{text}"),
                Value::String(text) => format!("{name}: {text}"),
                other => format!("{name}: {other}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        other => other.to_string(),
    }
}

/// The input that says most about what a call was for, on one line.
fn summary_of(input: &Value) -> Option<String> {
    const TELLING: [&str; 10] = [
        "description",
        "file_path",
        "command",
        "cmd",
        "path",
        "pattern",
        "query",
        "url",
        "title",
        "prompt",
    ];
    let text = match input {
        Value::String(text) => text.as_str(),
        _ => TELLING.iter().find_map(|name| input.get(name)?.as_str())?,
    };
    let line = text.lines().find(|line| !line.trim().is_empty())?.trim();
    Some(clip(line, SUMMARY_LIMIT, false).0)
}

/// The text of a content value, which both clients write as a string or as a list of parts.
pub fn content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| match part["type"].as_str() {
                Some("image" | "input_image") => Some("[image]"),
                _ => part["text"].as_str(),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

pub fn median<T: Copy + PartialOrd>(mut values: Vec<T>) -> Option<T> {
    values.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    values.get(values.len() / 2).copied()
}

/// `count` turns of a session's conversation from the one at `start`, or `None` when the client no
/// longer has its log.
pub async fn read(
    provider: ProviderKind,
    session_id: String,
    start: usize,
    count: usize,
) -> Result<Option<SessionLog>> {
    Ok(build(provider, session_id, None).await?.map(|(log, timing)| {
        let turns = log.into_turns();
        SessionLog {
            total_turns: turns.len(),
            turns: turns.into_iter().skip(start).take(count).collect(),
            timing,
        }
    }))
}

/// One entry with nothing left out.
pub async fn read_entry(provider: ProviderKind, session_id: String, id: usize) -> Result<Entry> {
    build(provider, session_id, Some(id))
        .await?
        .and_then(|(log, _)| {
            log.into_turns().into_iter().flat_map(|turn| turn.entries).find(|entry| entry.id == id)
        })
        .context("This session's log is no longer on this computer")
}

async fn build(
    provider: ProviderKind,
    session_id: String,
    whole: Option<usize>,
) -> Result<Option<(LogBuilder, SessionTiming)>> {
    tokio::task::spawn_blocking(move || {
        let Some(path) = log_file(provider, &session_id)? else { return Ok(None) };
        let file = File::open(path).context("open the session log")?;
        let mut log = LogBuilder { whole, ..LogBuilder::default() };
        // A log is read as bytes, so one damaged line costs that line alone.
        let lines = BufReader::new(file)
            .split(b'\n')
            .map_while(std::io::Result::ok)
            .map(|line| String::from_utf8_lossy(&line).into_owned());
        let timing = providers::read_session_log(provider, lines, &mut log);
        Ok(Some((log, timing)))
    })
    .await
    .context("the session log reader stopped unexpectedly")?
}

/// The log a session is named by: Claude Code calls the file by the session's id, and Codex
/// ends its name with it.
fn log_file(provider: ProviderKind, session_id: &str) -> Result<Option<PathBuf>> {
    Ok(providers::usage_files(provider)?.into_iter().find(|path| {
        path.file_stem().and_then(|stem| stem.to_str()).is_some_and(|stem| match provider {
            ProviderKind::Claude(_) => stem == session_id,
            ProviderKind::Codex => stem.ends_with(session_id),
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_long_output_is_cut_until_its_entry_is_asked_for() {
        let build = |whole| {
            let mut log = LogBuilder { whole, ..LogBuilder::default() };
            log.prompt("Run it", None);
            log.tool("call", "Bash", &json!({"command": "ls", "description": "List files"}));
            log.tool_output("call", &"x".repeat(TOOL_LIMIT + 1), true);
            log.into_turns().remove(0).entries.remove(1)
        };
        let cut = build(None);
        assert_eq!(cut.output.as_ref().map(String::len), Some(TOOL_LIMIT));
        assert!(cut.clipped && cut.failed);
        assert_eq!(cut.summary.as_deref(), Some("List files"));
        assert_eq!(cut.text, "command: ls\ndescription: List files");

        let whole = build(Some(cut.id));
        assert_eq!(whole.output.map(|text| text.len()), Some(TOOL_LIMIT + 1));
        assert!(!whole.clipped);
    }

    /// Reads the longest log this machine has from each client. Ignored by default because it
    /// needs local sessions; run it with
    /// `cargo test --release longest_local_logs -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "requires local session history"]
    async fn the_longest_local_logs_open() {
        for provider in ProviderKind::CLIENTS {
            let mut files = providers::usage_files(provider).expect("list logs");
            files.sort_by_key(|path| std::cmp::Reverse(path.metadata().map_or(0, |m| m.len())));
            for path in
                files.iter().filter(|path| !path.to_string_lossy().contains("subagents")).take(3)
            {
                let stem = path.file_stem().unwrap().to_string_lossy();
                let id = match provider {
                    ProviderKind::Claude(_) => stem.to_string(),
                    ProviderKind::Codex => stem[stem.len() - 36..].to_string(),
                };
                let began = std::time::Instant::now();
                let log = read(provider, id, 0, 20).await.expect("read").expect("a log");
                let mut kinds = [0; 5];
                for entry in log.turns.iter().flat_map(|turn| &turn.entries) {
                    kinds[entry.kind as usize] += 1;
                }
                println!(
                    "{} {} MB in {:?}: {} turns, first page [prompt, reply, thinking, tool, note] \
                     {kinds:?}, {:?}, {} KB",
                    provider.key(),
                    path.metadata().unwrap().len() / 1_000_000,
                    began.elapsed(),
                    log.total_turns,
                    log.timing,
                    serde_json::to_string(&log).unwrap().len() / 1_000,
                );
            }
        }
    }
}
