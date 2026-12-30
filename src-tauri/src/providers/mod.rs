pub mod claude;
pub mod codex;
pub mod hours;

use std::{
    collections::BTreeMap,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use anyhow::Result;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use claude::Account;

use crate::session_log::{LogBuilder, SessionTiming};
use crate::{
    domain::{HistorySnapshot, LiveSnapshot, SessionCost, WindowSource},
    resets::WindowObservation,
};

/// Every provider QuotaStation can monitor, a Claude account being one of its own: each has
/// its own quota, history and settings. The key doubles as the renderer's identifier and as
/// the `provider_instances.provider` value, so the three layers never disagree about what a
/// provider is called.
///
/// Declaration order is display order on every surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProviderKind {
    Codex,
    Claude(Account),
}

impl Serialize for ProviderKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.key())
    }
}

impl<'de> Deserialize<'de> for ProviderKind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let key = String::deserialize(deserializer)?;
        Self::parse(&key).ok_or_else(|| serde::de::Error::custom("unknown provider"))
    }
}

impl ProviderKind {
    /// Claude Code's default account.
    pub const CLAUDE: ProviderKind = ProviderKind::Claude(Account::DEFAULT);

    /// One provider for each client, whatever accounts are signed in to it.
    pub const CLIENTS: [ProviderKind; 2] = [ProviderKind::Codex, ProviderKind::CLAUDE];

    /// The provider a key names, or `None` for one this build does not know.
    pub fn parse(key: &str) -> Option<Self> {
        match key {
            "codex" => Some(ProviderKind::Codex),
            _ => Account::parse(key).map(ProviderKind::Claude),
        }
    }

    /// This provider's entry in [`Self::CLIENTS`].
    pub fn client(self) -> Self {
        match self {
            ProviderKind::Codex => ProviderKind::Codex,
            ProviderKind::Claude(_) => ProviderKind::CLAUDE,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            ProviderKind::Codex => "codex",
            ProviderKind::Claude(account) => account.key(),
        }
    }

    /// The client's name. Where several accounts are signed in to it,
    /// [`crate::settings::AppSettings::names_of`] tells them apart.
    pub fn display_name(self) -> &'static str {
        match self {
            ProviderKind::Codex => "Codex",
            ProviderKind::Claude(_) => "Claude Code",
        }
    }

    /// The one source per provider whose readings a window restart may be inferred from.
    ///
    /// A restart is recognised by comparing two consecutive readings of the same window, so
    /// both have to describe the window the same way. That holds only where the provider's
    /// own server published the percentage and the restart time: Codex's app-server and the
    /// quota Claude Code hands its status line. A window recovered from local session logs
    /// is derived from request times instead, and comparing one of those against a server
    /// reading — or against the next log-derived guess — would manufacture restarts that
    /// never happened.
    pub fn authoritative_window_source(self) -> WindowSource {
        match self {
            ProviderKind::Codex => WindowSource::AppServer,
            ProviderKind::Claude(_) => WindowSource::StatusLine,
        }
    }

    /// The name for a row that has to fit several readings beside it — the taskbar widget
    /// and the status line. Three characters, so two providers stay distinguishable where
    /// a full name would not fit at all.
    pub fn short_name(self) -> &'static str {
        match self {
            ProviderKind::Codex => "CDX",
            ProviderKind::Claude(_) => "CLD",
        }
    }

    /// How often live quota may be read. Codex answers from a local process; Claude is
    /// read from its session logs, which means parsing them, and a five-hour window that
    /// only moves when a new one opens does not repay doing that every five minutes.
    pub fn live_refresh_interval(self) -> Duration {
        match self {
            ProviderKind::Codex => Duration::from_secs(300),
            ProviderKind::Claude(_) => Duration::from_secs(600),
        }
    }

    /// The acquisition-path identifiers recorded against refresh runs.
    pub fn live_path(self) -> String {
        format!("{}_live", self.key())
    }

    pub fn history_path(self) -> String {
        format!("{}_history", self.key())
    }

    /// Whether this provider's live quota comes from the same session files the history
    /// is parsed from, so a change to them is worth re-reading the quota as well.
    pub fn live_follows_logs(self) -> bool {
        matches!(self, ProviderKind::Claude(_))
    }

    /// Whether this provider's client has left usage records on this machine. A provider
    /// nobody uses is not shown at all, so the display never carries a column that can
    /// only ever say "unavailable".
    pub fn is_installed(self) -> bool {
        match self {
            ProviderKind::Codex => {
                ccusage_adapter_codex::has_codex_usage_records().unwrap_or(false)
            }
            ProviderKind::Claude(account) => account
                .log_homes()
                .is_ok_and(|homes| !ccusage_adapter_claude::usage_files(&homes, None).is_empty()),
        }
    }

    /// Directories holding this provider's usage records, for filesystem watching.
    pub fn usage_paths(self) -> Result<Vec<PathBuf>> {
        match self {
            ProviderKind::Codex => ccusage_adapter_codex::codex_usage_paths()
                .map_err(|error| anyhow::anyhow!(error.to_string())),
            ProviderKind::Claude(account) => {
                let homes = account.log_homes()?;
                Ok(homes.into_iter().map(|home| home.join("projects")).collect())
            }
        }
    }
}

/// The provider answered, and its answer was that this machine is no longer signed in.
///
/// This is a state to report rather than a failure to retry into: every read gives the same
/// answer until someone signs in with the provider's own client, so the surfaces say so
/// plainly instead of showing a read failure, and the scheduler asks far less often.
#[derive(Debug)]
pub struct SignInRequired(pub ProviderKind);

impl std::fmt::Display for SignInRequired {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} is signed out or its sign-in has expired", self.0.display_name())
    }
}

impl std::error::Error for SignInRequired {}

/// Whether a failed live read was the provider reporting an expired sign-in.
pub fn is_sign_in_required(error: &anyhow::Error) -> bool {
    error.downcast_ref::<SignInRequired>().is_some()
}

/// How often a signed-out provider is asked again. The answer cannot change until someone
/// signs in, and an hour finds that soon enough without starting a client process every
/// five minutes for a reply already known.
pub const SIGNED_OUT_REFRESH_INTERVAL: Duration = Duration::from_secs(3600);

/// Two providers is not enough to justify an async trait and the dependency it needs, so
/// acquisition dispatches on the kind instead.
pub async fn read_live(kind: ProviderKind) -> Result<LiveSnapshot> {
    match kind {
        ProviderKind::Codex => codex::read_live().await,
        ProviderKind::Claude(account) => claude::read_live(account).await,
    }
}

/// A provider's history, its timezone, and its sessions, all from the same parse.
pub async fn read_history(
    kind: ProviderKind,
) -> Result<(HistorySnapshot, String, Vec<SessionCost>)> {
    let before = usage_file_state(kind)?;
    let timezone = crate::clock::zone_name();
    let (history, sessions) = match kind {
        ProviderKind::Codex => codex::read_history(&timezone).await,
        ProviderKind::Claude(account) => claude::read_history(account, &timezone).await,
    }?;
    let quality = inspect_history_quality(kind, recent_quality_files(&before))?;
    let after = usage_file_state(kind)?;
    anyhow::ensure!(
        only_appended(&before, &after),
        "Provider session files were rewritten during parsing; retrying after they settle"
    );
    ensure_history_quality(quality)?;
    anyhow::ensure!(
        before.is_empty() || !history.days.is_empty(),
        "Provider session files exist but no usage records could be parsed"
    );
    Ok((history, timezone, sessions))
}

const QUALITY_TAIL_BYTES: u64 = 256 * 1024;
const MAX_QUALITY_FILES: usize = 16;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct HistoryParseQuality {
    scanned_files: usize,
    candidate_records: usize,
    parsed: usize,
    failed: usize,
}

fn inspect_history_quality<'a>(
    kind: ProviderKind,
    files: impl Iterator<Item = &'a PathBuf>,
) -> Result<HistoryParseQuality> {
    let mut quality = HistoryParseQuality::default();
    for path in files {
        let content = read_quality_tail(path)?;
        quality.scanned_files += 1;
        for line in content.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
            let Some(valid) = candidate_line_is_compatible(kind, line) else { continue };
            quality.candidate_records += 1;
            if valid {
                quality.parsed += 1;
            } else {
                quality.failed += 1;
            }
        }
    }
    Ok(quality)
}

fn recent_quality_files(state: &BTreeMap<PathBuf, FileState>) -> impl Iterator<Item = &PathBuf> {
    let mut files = state.iter().collect::<Vec<_>>();
    files.sort_by_key(|(_, state)| std::cmp::Reverse(state.modified));
    files.into_iter().take(MAX_QUALITY_FILES).map(|(path, _)| path)
}

fn read_quality_tail(path: &Path) -> Result<Vec<u8>> {
    let mut file = std::fs::File::open(path)?;
    let len = file.metadata()?.len();
    let start = len.saturating_sub(QUALITY_TAIL_BYTES);
    file.seek(SeekFrom::Start(start))?;
    let mut content = Vec::with_capacity((len - start) as usize);
    file.read_to_end(&mut content)?;
    if start > 0 {
        let Some(first_newline) = content.iter().position(|byte| *byte == b'\n') else {
            return Ok(Vec::new());
        };
        content.drain(..=first_newline);
    }
    Ok(content)
}

fn candidate_line_is_compatible(kind: ProviderKind, line: &[u8]) -> Option<bool> {
    let has_marker = match kind {
        ProviderKind::Codex => {
            [b"\"usage\"".as_slice(), b"\"last_token_usage\"", b"\"total_token_usage\""]
                .into_iter()
                .any(|marker| contains_bytes(line, marker))
        }
        ProviderKind::Claude(_) => contains_bytes(line, b"\"usage\""),
    };
    if !has_marker {
        return None;
    }
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) else {
        return Some(false);
    };
    // Codex writes a `token_usage_record` beside each `token_count` event it already writes,
    // carrying the same usage. The parser reads the event, so the record is not a candidate.
    if !contains_token_usage(&value)
        || kind == ProviderKind::Codex
            && value.get("type").and_then(serde_json::Value::as_str) == Some("token_usage_record")
    {
        return None;
    }
    Some(match kind {
        ProviderKind::Codex => codex_usage_shape_is_known(&value),
        ProviderKind::Claude(_) => claude_usage_shape_is_known(&value),
    })
}

fn contains_bytes(content: &[u8], needle: &[u8]) -> bool {
    content.windows(needle.len()).any(|window| window == needle)
}

fn contains_token_usage(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(fields) => fields.iter().any(|(key, value)| {
            (key == "usage" || key.ends_with("token_usage")) && token_object_is_numeric(value)
                || contains_token_usage(value)
        }),
        serde_json::Value::Array(values) => values.iter().any(contains_token_usage),
        _ => false,
    }
}

fn token_object_is_numeric(value: &serde_json::Value) -> bool {
    let Some(fields) = value.as_object() else { return false };
    [
        "input_tokens",
        "prompt_tokens",
        "output_tokens",
        "completion_tokens",
        "cached_input_tokens",
        "cache_read_input_tokens",
    ]
    .into_iter()
    .any(|key| fields.get(key).is_some_and(serde_json::Value::is_number))
}

fn codex_usage_shape_is_known(value: &serde_json::Value) -> bool {
    [
        "/payload/info/last_token_usage",
        "/payload/info/total_token_usage",
        "/usage",
        "/data/usage",
        "/result/usage",
        "/response/usage",
    ]
    .into_iter()
    .any(|pointer| value.pointer(pointer).is_some_and(token_object_is_numeric))
}

fn claude_usage_shape_is_known(value: &serde_json::Value) -> bool {
    let direct = value.pointer("/message/usage");
    let agent = value.pointer("/data/message/message/usage");
    (direct.or(agent).is_some_and(token_object_is_numeric))
        && direct
            .and_then(|_| value.get("timestamp"))
            .or_else(|| value.pointer("/data/message/timestamp"))
            .is_some_and(serde_json::Value::is_string)
}

fn ensure_history_quality(quality: HistoryParseQuality) -> Result<()> {
    let incompatible = quality.candidate_records >= 3
        && (quality.parsed == 0 || quality.failed * 4 >= quality.candidate_records);
    anyhow::ensure!(
        !incompatible,
        "schema_incompatible: history parser quality degraded \
         (scanned_files={}, candidate_records={}, parsed={}, failed={})",
        quality.scanned_files,
        quality.candidate_records,
        quality.parsed,
        quality.failed
    );
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileState {
    len: u64,
    modified: Option<SystemTime>,
}

/// Whether the session files changed during a parse only by growing or by new ones
/// appearing. The clients append to their logs, so every record such a parse read is still
/// there and the next parse reads the rest. A file that shrank, went away, or changed at the
/// same length may have handed the parse records that no longer exist.
fn only_appended(
    before: &BTreeMap<PathBuf, FileState>,
    after: &BTreeMap<PathBuf, FileState>,
) -> bool {
    before
        .iter()
        .all(|(path, was)| after.get(path).is_some_and(|now| now == was || now.len > was.len))
}

fn usage_file_state(kind: ProviderKind) -> Result<BTreeMap<PathBuf, FileState>> {
    let mut state = BTreeMap::new();
    for path in usage_files(kind)? {
        let metadata = path.metadata()?;
        state.insert(path, FileState { len: metadata.len(), modified: metadata.modified().ok() });
    }
    Ok(state)
}

/// Every session file of one provider, for a reader that needs the records themselves
/// rather than the parser's view of them.
pub fn usage_files(kind: ProviderKind) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for root in kind.usage_paths()? {
        collect_usage_files(&root, &mut files)?;
    }
    Ok(files)
}

/// One session's log as a conversation, and how fast its replies came.
pub fn read_session_log(
    kind: ProviderKind,
    lines: impl Iterator<Item = String>,
    log: &mut LogBuilder,
) -> SessionTiming {
    match kind {
        ProviderKind::Codex => codex::conversation::read(lines, log),
        ProviderKind::Claude(_) => claude::conversation::read(lines, log),
    }
}

/// The last name in a folder's path, which is as much of it as is kept.
fn folder_name(path: &str) -> Option<String> {
    path.rsplit(['/', '\\']).find(|name| !name.is_empty()).map(str::to_string)
}

fn collect_usage_files(path: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    if !path.is_dir() {
        return Ok(());
    }
    for entry in std::fs::read_dir(path)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_usage_files(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("jsonl"))
        {
            files.push(path);
        }
    }
    Ok(())
}

/// Historical rate-limit readings kept locally, for recognising restarts that happened while
/// QuotaStation was closed. Codex writes its server's answers into its session logs; Claude
/// Code's logs carry no usage percentage, so its readings come from the history the
/// status-line bridge records.
pub async fn read_observations(
    kind: ProviderKind,
    since: Option<i64>,
) -> Result<Vec<WindowObservation>> {
    match kind {
        ProviderKind::Codex => codex::read_observations(since).await,
        ProviderKind::Claude(account) => claude::read_observations(account, since),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_check_accepts_known_provider_shapes() {
        let codex = br#"{"timestamp":"2026-08-15T00:00:00Z","type":"event_msg","payload":{"type":"token_count","info":{"last_token_usage":{"input_tokens":10,"output_tokens":2}}}}"#;
        let claude = br#"{"timestamp":"2026-08-15T00:00:00Z","message":{"usage":{"input_tokens":10,"output_tokens":2}}}"#;
        assert_eq!(candidate_line_is_compatible(ProviderKind::Codex, codex), Some(true));
        assert_eq!(candidate_line_is_compatible(ProviderKind::CLAUDE, claude), Some(true));
    }

    #[test]
    fn quality_check_ignores_the_codex_usage_record_beside_each_token_count() {
        let record = br#"{"timestamp":"2026-11-15T00:00:00Z","type":"token_usage_record","payload":{"usage":{"input_tokens":10,"output_tokens":2},"turn_token_usage":{"input_tokens":10,"output_tokens":2}}}"#;
        assert_eq!(candidate_line_is_compatible(ProviderKind::Codex, record), None);
    }

    #[test]
    fn quality_check_rejects_moved_or_malformed_candidate_records() {
        let moved =
            br#"{"timestamp":"2026-08-15T00:00:00Z","record":{"usage":{"input_tokens":10}}}"#;
        let malformed = br#"{"message":{"usage":{"input_tokens":10}"#;
        assert_eq!(candidate_line_is_compatible(ProviderKind::CLAUDE, moved), Some(false));
        assert_eq!(candidate_line_is_compatible(ProviderKind::CLAUDE, malformed), Some(false));
    }

    #[test]
    fn quality_threshold_tolerates_noise_but_rejects_format_drift() {
        assert!(
            ensure_history_quality(HistoryParseQuality {
                scanned_files: 1,
                candidate_records: 1,
                parsed: 0,
                failed: 1,
            })
            .is_ok()
        );
        assert!(
            ensure_history_quality(HistoryParseQuality {
                scanned_files: 2,
                candidate_records: 20,
                parsed: 18,
                failed: 2,
            })
            .is_ok()
        );
        let error = ensure_history_quality(HistoryParseQuality {
            scanned_files: 2,
            candidate_records: 12,
            parsed: 8,
            failed: 4,
        })
        .expect_err("one quarter failed candidates must reject the refresh");
        assert!(error.to_string().contains("scanned_files=2"));
        assert!(error.to_string().contains("failed=4"));
    }

    #[test]
    fn a_parse_stands_when_its_files_were_only_appended_to() {
        let file = |len, seconds| FileState {
            len,
            modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)),
        };
        let state = |files: &[(&str, FileState)]| {
            files.iter().map(|(name, state)| (PathBuf::from(name), *state)).collect()
        };
        let before = state(&[("a.jsonl", file(10, 1)), ("b.jsonl", file(20, 1))]);

        let appended =
            state(&[("a.jsonl", file(15, 2)), ("b.jsonl", file(20, 1)), ("new.jsonl", file(5, 2))]);
        assert!(only_appended(&before, &appended));

        let shrunk = state(&[("a.jsonl", file(5, 2)), ("b.jsonl", file(20, 1))]);
        let removed = state(&[("a.jsonl", file(10, 1))]);
        let rewritten = state(&[("a.jsonl", file(10, 2)), ("b.jsonl", file(20, 1))]);
        for changed in [shrunk, removed, rewritten] {
            assert!(!only_appended(&before, &changed));
        }
    }

    #[test]
    fn quality_sampling_is_bounded_to_the_most_recent_files() {
        let mut state = BTreeMap::new();
        for index in 0..20 {
            state.insert(
                PathBuf::from(format!("session-{index}.jsonl")),
                FileState {
                    len: 1,
                    modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(index)),
                },
            );
        }
        let files = recent_quality_files(&state).cloned().collect::<Vec<_>>();
        assert_eq!(files.len(), MAX_QUALITY_FILES);
        assert_eq!(files.first(), Some(&PathBuf::from("session-19.jsonl")));
        assert_eq!(files.last(), Some(&PathBuf::from("session-4.jsonl")));
    }
}
