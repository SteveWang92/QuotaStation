//! Codex's rollout log as a conversation.

use serde_json::Value;

use crate::session_log::{LogBuilder, SessionTiming, content_text, median};

/// Codex states each turn's time to first token itself. It says nothing its output speed
/// could be worked out from, because it does not log when hidden reasoning began.
pub fn read(lines: impl Iterator<Item = String>, log: &mut LogBuilder) -> SessionTiming {
    let mut first_tokens = Vec::new();
    for line in lines {
        let candidate =
            [r#""type":"response_item""#, r#""type":"task_complete""#, r#""type":"compacted""#]
                .iter()
                .any(|marker| line.contains(marker));
        if !candidate {
            continue;
        }
        let Ok(record) = serde_json::from_str::<Value>(&line) else { continue };
        let payload = &record["payload"];
        match record["type"].as_str() {
            Some("event_msg") => first_tokens.extend(payload["time_to_first_token_ms"].as_i64()),
            Some("compacted") => log.note("The conversation was compacted here."),
            Some("response_item") => read_item(payload, record["timestamp"].as_str(), log),
            _ => {}
        }
    }
    SessionTiming { first_token_ms: median(first_tokens), tokens_per_second: None }
}

fn read_item(item: &Value, at: Option<&str>, log: &mut LogBuilder) {
    let call = item["call_id"].as_str().unwrap_or_default();
    let name = item["name"].as_str().unwrap_or_default();
    match item["type"].as_str() {
        Some("message") => {
            let text = content_text(&item["content"]);
            match item["role"].as_str() {
                Some("assistant") => log.reply(&text),
                Some("user") if !is_injected(&text) => log.prompt(&text, at),
                _ => {}
            }
        }
        Some("agent_message") => log.note(&content_text(&item["content"])),
        Some("reasoning") => log.thinking(&content_text(&item["summary"])),
        Some("function_call") => {
            let arguments = item["arguments"].as_str().unwrap_or_default();
            let input = serde_json::from_str(arguments)
                .unwrap_or_else(|_| Value::String(arguments.to_string()));
            log.tool(call, name, &input);
        }
        Some("custom_tool_call") => log.tool(call, name, &item["input"]),
        Some("web_search_call") => log.tool(call, "web_search", &item["action"]),
        Some("function_call_output" | "custom_tool_call_output") => {
            log.tool_output(call, &content_text(&item["output"]), false);
        }
        _ => {}
    }
}

/// Whether Codex wrote a message in the user's place: the repository's instructions, or a
/// block of context named by the tag it opens with.
fn is_injected(text: &str) -> bool {
    text.starts_with("# AGENTS.md")
        || text.strip_prefix('<').is_some_and(|rest| {
            let tag = rest.split(['>', ' ']).next().unwrap_or_default();
            tag != "image" && tag.contains('_')
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session_log::EntryKind;

    #[test]
    fn a_rollout_reads_as_prompts_and_the_work_that_answered_them() {
        let lines = [
            r##"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"# AGENTS.md instructions"}]}}"##,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]}}"#,
            r#"{"type":"response_item","timestamp":"2026-11-15T03:38:03Z","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"List them"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"shell","call_id":"c1","arguments":"{\"cmd\":\"ls\"}"}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call_output","call_id":"c1","output":[{"type":"input_text","text":"a.rs"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"One file"}]}}"#,
            r#"{"type":"event_msg","payload":{"type":"task_complete","time_to_first_token_ms":2689}}"#,
        ];
        let mut log = LogBuilder::default();
        let timing = read(lines.into_iter().map(str::to_string), &mut log);
        assert_eq!(timing.first_token_ms, Some(2_689));
        let turns = log.into_turns();
        assert_eq!(turns.len(), 1);
        let entries: Vec<(EntryKind, &str)> =
            turns[0].entries.iter().map(|e| (e.kind, e.text.as_str())).collect();
        assert_eq!(
            entries,
            [
                (EntryKind::Prompt, "List them"),
                (EntryKind::Tool, "cmd: ls"),
                (EntryKind::Reply, "One file"),
            ]
        );
        assert_eq!(turns[0].entries[1].output.as_deref(), Some("a.rs"));
    }
}
