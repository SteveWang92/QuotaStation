//! How fast Claude answered, estimated from the timestamps in a session's own log.
//!
//! Claude Code publishes neither figure. Its log dates the moment a request was sent and the
//! moment each block of the reply was finished, and says how long a thinking or tool-call
//! block took to stream, so the first block's start is when the first token arrived. A reply
//! that opens with text has no such duration, and is left out rather than guessed at.

use std::{
    collections::HashMap,
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

use serde::Deserialize;

/// How much of the end of a log the status line reads. It renders after every reply, so
/// the request it wants is among the last records, and a long log is never read whole.
const TAIL_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RequestTiming {
    pub first_token_ms: i64,
    /// Output tokens over the time from the first one to the end of the reply.
    pub tokens_per_second: f64,
}

#[derive(Deserialize)]
struct RequestRecord {
    id: String,
    timestamp: jiff::Timestamp,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReplyRecord {
    timestamp: jiff::Timestamp,
    request_ref: Option<String>,
    api_block_index: Option<u64>,
    thinking_duration_ms: Option<i64>,
    tool_input_stream_ms: Option<i64>,
    message: ReplyMessage,
}

#[derive(Deserialize)]
struct ReplyMessage {
    id: String,
    usage: ReplyUsage,
}

#[derive(Deserialize)]
struct ReplyUsage {
    output_tokens: u64,
}

struct Reply {
    sent_ms: i64,
    first_output_ms: i64,
    ended_ms: i64,
    output_tokens: u64,
}

impl Reply {
    fn timing(&self) -> Option<RequestTiming> {
        let first_token_ms = self.first_output_ms - self.sent_ms;
        let streamed_ms = self.ended_ms - self.first_output_ms;
        (first_token_ms > 0 && streamed_ms > 0).then(|| RequestTiming {
            first_token_ms,
            tokens_per_second: self.output_tokens as f64 * 1_000.0 / streamed_ms as f64,
        })
    }
}

/// Collects timings from a log's lines, handed over in the order they were written.
#[derive(Default)]
pub struct TimingReader {
    requests: HashMap<String, i64>,
    /// Each reply by message id, `None` for one whose first token cannot be placed.
    replies: HashMap<String, Option<Reply>>,
    order: Vec<String>,
}

impl TimingReader {
    pub fn read(&mut self, line: &str) {
        if line.starts_with(r#"{"type":"api-request","#) {
            if let Ok(request) = serde_json::from_str::<RequestRecord>(line) {
                self.requests.insert(request.id, request.timestamp.as_millisecond());
            }
        } else if line.contains(r#""type":"assistant""#)
            && let Ok(record) = serde_json::from_str::<ReplyRecord>(line)
        {
            self.read_reply(record);
        }
    }

    fn read_reply(&mut self, record: ReplyRecord) {
        let ended_ms = record.timestamp.as_millisecond();
        let output_tokens = record.message.usage.output_tokens;
        if let Some(reply) = self.replies.get_mut(&record.message.id) {
            if let Some(reply) = reply {
                reply.ended_ms = reply.ended_ms.max(ended_ms);
                reply.output_tokens = output_tokens;
            }
            return;
        }
        let sent_ms = record.request_ref.and_then(|id| self.requests.get(&id).copied());
        let streamed_ms = record
            .thinking_duration_ms
            .or(record.tool_input_stream_ms)
            .filter(|_| record.api_block_index == Some(0));
        let reply = sent_ms.zip(streamed_ms).map(|(sent_ms, streamed_ms)| Reply {
            sent_ms,
            first_output_ms: ended_ms - streamed_ms,
            ended_ms,
            output_tokens,
        });
        self.order.push(record.message.id.clone());
        self.replies.insert(record.message.id, reply);
    }

    /// The timings that could be worked out, oldest first.
    pub fn finish(self) -> Vec<RequestTiming> {
        self.order.iter().filter_map(|id| self.replies.get(id)?.as_ref()?.timing()).collect()
    }
}

fn tail_lines(log: &Path) -> Option<impl Iterator<Item = String>> {
    let mut file = File::open(log).ok()?;
    let length = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(length.saturating_sub(TAIL_BYTES))).ok()?;
    // Split as bytes, because the tail can open in the middle of a character.
    let lines = BufReader::new(file.take(TAIL_BYTES)).split(b'\n').map_while(Result::ok);
    Some(lines.map(|line| String::from_utf8_lossy(&line).into_owned()))
}

/// The most recent reply in a log whose timing can be worked out.
pub fn latest(log: &Path) -> Option<RequestTiming> {
    let mut reader = TimingReader::default();
    for line in tail_lines(log)? {
        reader.read(&line);
    }
    reader.finish().pop()
}

/// When the server last answered the session a log belongs to, in epoch seconds.
pub fn last_reply_at(log: &Path) -> Option<i64> {
    tail_lines(log)?
        .filter(|line| line.contains(r#""type":"assistant""#))
        .filter_map(|line| serde_json::from_str::<ReplyRecord>(&line).ok())
        // Claude Code writes its own error messages as replies, with no tokens in them.
        .filter(|reply| reply.message.usage.output_tokens > 0)
        .map(|reply| reply.timestamp.as_second())
        .last()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_is_timed_from_its_request_to_its_last_block() {
        let mut reader = TimingReader::default();
        for line in [
            r#"{"type":"api-request","sessionId":"s","id":"r1","timestamp":"2026-12-27T10:00:00.000Z"}"#,
            r#"{"type":"assistant","requestRef":"r1","apiBlockIndex":0,"thinkingDurationMs":2000,"timestamp":"2026-12-27T10:00:03.200Z","message":{"id":"m1","usage":{"output_tokens":600}}}"#,
            r#"{"type":"assistant","requestRef":"r1","apiBlockIndex":1,"timestamp":"2026-12-27T10:00:06.200Z","message":{"id":"m1","usage":{"output_tokens":600}}}"#,
            // Opens with text, whose start the log does not say.
            r#"{"type":"api-request","sessionId":"s","id":"r2","timestamp":"2026-12-27T10:01:00.000Z"}"#,
            r#"{"type":"assistant","requestRef":"r2","apiBlockIndex":0,"timestamp":"2026-12-27T10:01:09.000Z","message":{"id":"m2","usage":{"output_tokens":900}}}"#,
        ] {
            reader.read(line);
        }
        assert_eq!(
            reader.finish(),
            [RequestTiming { first_token_ms: 1_200, tokens_per_second: 120.0 }]
        );
    }
}
