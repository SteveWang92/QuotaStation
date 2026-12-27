//! Claude Code's session log as a conversation.

use std::collections::HashSet;

use serde_json::Value;

use super::timing::TimingReader;
use crate::session_log::{LogBuilder, SessionTiming, content_text, median};

pub fn read(lines: impl Iterator<Item = String>, log: &mut LogBuilder) -> SessionTiming {
    let mut timings = TimingReader::default();
    let mut seen = HashSet::new();
    for line in lines {
        timings.read(&line);
        // Requests and their bookkeeping make up most of a log, so only the lines that can
        // hold a message are decoded.
        let candidate = !line.starts_with(r#"{"type":"api-request"#)
            && [
                r#""type":"user""#,
                r#""type":"assistant""#,
                r#""type":"queued_command""#,
                r#""subtype":"compact_boundary""#,
            ]
            .iter()
            .any(|marker| line.contains(marker));
        if candidate && let Ok(record) = serde_json::from_str::<Value>(&line) {
            // Claude Code can write a stretch of its log again, under the same ids.
            if record["uuid"].as_str().is_none_or(|id| seen.insert(id.to_string())) {
                read_record(&record, log);
            }
        }
    }
    let timings = timings.finish();
    SessionTiming {
        first_token_ms: median(timings.iter().map(|timing| timing.first_token_ms).collect()),
        tokens_per_second: median(timings.iter().map(|timing| timing.tokens_per_second).collect()),
    }
}

fn read_record(record: &Value, log: &mut LogBuilder) {
    let at = record["timestamp"].as_str();
    let hidden = ["isSidechain", "isMeta", "isCompactSummary", "isVisibleInTranscriptOnly"]
        .iter()
        .any(|flag| record[flag] == true);
    match record["type"].as_str() {
        Some("system") => log.note("The conversation was compacted here."),
        _ if hidden => {}
        Some("assistant") => {
            for block in blocks(&record["message"]["content"]) {
                match block["type"].as_str() {
                    Some("text") => log.reply(block["text"].as_str().unwrap_or_default()),
                    Some("thinking") => {
                        log.thinking(block["thinking"].as_str().unwrap_or_default());
                    }
                    Some("tool_use") => log.tool(
                        block["id"].as_str().unwrap_or_default(),
                        block["name"].as_str().unwrap_or_default(),
                        &block["input"],
                    ),
                    _ => {}
                }
            }
        }
        Some("user") => {
            let content = &record["message"]["content"];
            for block in blocks(content).iter().filter(|block| block["type"] == "tool_result") {
                log.tool_output(
                    block["tool_use_id"].as_str().unwrap_or_default(),
                    &content_text(&block["content"]),
                    block["is_error"] == true,
                );
            }
            said(&content_text(content), &record["origin"], at, log);
        }
        // A message sent while Claude was still working is logged as an attachment.
        Some("attachment") => {
            let command = &record["attachment"];
            if command["type"] == "queued_command" && command["isMeta"] != true {
                said(&content_text(&command["prompt"]), &command["origin"], at, log);
            }
        }
        _ => {}
    }
}

fn blocks(content: &Value) -> &[Value] {
    content.as_array().map_or(&[], Vec::as_slice)
}

/// Files what arrived in the user's place: their own words as a prompt, and what Claude Code
/// put there itself as a note.
fn said(text: &str, origin: &Value, at: Option<&str>, log: &mut LogBuilder) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    let origin = origin["kind"].as_str();
    // Markup counts only where it opens the message: a user can quote any of it.
    if text.starts_with("<command-")
        && let Some(command) = tagged(text, "command-name")
    {
        let arguments = tagged(text, "command-args").unwrap_or_default();
        log.prompt(format!("{command} {arguments}").trim(), at);
    } else if text.starts_with("<bash-input>")
        && let Some(command) = tagged(text, "bash-input")
    {
        log.prompt(&format!("! {command}"), at);
    } else if text.starts_with("<bash-stdout>") {
        let output =
            ["bash-stdout", "bash-stderr"].map(|tag| tagged(text, tag).unwrap_or_default());
        log.note(&output.join("\n"));
    } else if text.starts_with("<local-command-stdout>")
        && let Some(output) = tagged(text, "local-command-stdout")
    {
        log.note(output);
    } else if origin.is_none() && text.starts_with("[Request interrupted by user") {
        log.note(text);
    } else if origin != Some("human")
        && text.starts_with("<task-notification>")
        && let Some(task) = tagged(text, "task-notification")
    {
        log.note(tagged(task, "summary").unwrap_or(task));
    } else if origin.is_none_or(|kind| kind == "human") {
        log.prompt(text, at);
    } else {
        log.note(text);
    }
}

/// What a tag holds, for the messages Claude Code writes as markup.
fn tagged<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{tag}>"))?;
    Some(rest.split_once(&format!("</{tag}>"))?.0.trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::EntryKind;

    #[test]
    fn a_log_reads_as_prompts_and_the_work_that_answered_them() {
        let lines = [
            r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"Fix it"},{"type":"image"}]},"origin":{"kind":"human"},"timestamp":"2026-12-27T10:00:00Z"}"#,
            r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"injected"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"","signature":"s"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Read","input":{"file_path":"a.rs"}}]}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"missing","is_error":true}]}}"#,
            r#"{"type":"user","message":{"role":"user","content":"<task-notification><summary>Build finished</summary></task-notification>"},"origin":{"kind":"task-notification"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Done"}]},"uuid":"u1"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Done"}]},"uuid":"u1"}"#,
            r#"{"type":"user","message":{"role":"user","content":"[Request interrupted by user]"}}"#,
            r#"{"type":"attachment","attachment":{"type":"queued_command","prompt":"Why <task-notification>x</task-notification>?","origin":{"kind":"human"}}}"#,
        ];
        let mut log = LogBuilder::default();
        read(lines.into_iter().map(str::to_string), &mut log);
        let turns = log.into_turns();
        let read: Vec<Vec<(EntryKind, &str)>> = turns
            .iter()
            .map(|turn| turn.entries.iter().map(|e| (e.kind, e.text.as_str())).collect())
            .collect();
        assert_eq!(
            read,
            [
                vec![
                    (EntryKind::Prompt, "Fix it\n[image]"),
                    (EntryKind::Tool, "file_path: a.rs"),
                    (EntryKind::Note, "Build finished"),
                    (EntryKind::Reply, "Done"),
                    (EntryKind::Note, "[Request interrupted by user]"),
                ],
                vec![(EntryKind::Prompt, "Why <task-notification>x</task-notification>?")],
            ]
        );
        assert_eq!(turns[0].entries[1].output.as_deref(), Some("missing"));
        assert!(turns[0].entries[1].failed);
    }
}
