//! Usage aggregates shared between this user's own machines.
//!
//! Quota percentages are account-wide and come from the provider's server, but token
//! totals are parsed from one machine's session logs — so on a second machine every figure
//! built from them under-counts by whatever the other one did. Each machine writes its own
//! normalized aggregates into a folder the user already keeps in sync and reads every other
//! machine's out of it. Both machines run the same code in both directions: there is no
//! server, no primary machine, and no merge conflict, because a machine only ever writes
//! its own file.
//!
//! What travels is the aggregate vocabulary and nothing else — a device name, the zone the
//! buckets were keyed in, and per-hour and per-day per-model token counts and costs. No
//! project names, no paths, no session identifiers, no prompts, no account identity. That
//! is the whole reason aggregates are exported rather than the session logs themselves,
//! which would work with no code at all and would put prompts in a sync folder.

use std::{path::Path, str::FromStr, sync::Arc};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::{
    AppState,
    domain::{
        CCUSAGE_REVISION, DeviceUsageRow, MAX_USED_PERCENT, SharedFolderDiagnostics,
        SharedResetEvent,
    },
    resets::MAX_WINDOW_DURATION_MINS,
    sanitize::sanitize_error,
    storage::DeviceImport,
};

/// The version of the file this build writes. It moves whenever a field is added whose
/// absence an older file could not be told apart from, or whose meaning changes, so a
/// reader knows what a file can be trusted to say. A reader accepts every version up to
/// its own; a newer file is left alone, and reported, rather than read as though this build
/// understood it.
const FORMAT_VERSION: u32 = 1;

/// The version of what this build takes from a file, stored with each import. It moves
/// whenever the build starts to read content an earlier one passed over, such as the rows of
/// a named Claude account, so a file read at a lower version is read again however unchanged
/// it is. The file's own format does not move for that: a build that does not know a row
/// skips it and still reads the rest.
pub(crate) const READER_VERSION: u32 = 2;

const FILE_PREFIX: &str = "usage-";
const FILE_SUFFIX: &str = ".json";
const MAX_DEVICE_ID_LEN: usize = 32;

/// One machine's whole record, as the shared folder carries it.
///
/// There is deliberately no export timestamp: the file's own modification time is when it
/// was written, and a field that changed on every export would make every refresh rewrite
/// a file whose numbers had not moved — and every sync client upload it again.
#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportFile {
    format_version: u32,
    device_id: String,
    device_name: String,
    /// The time zone the buckets below are keyed in. Local hour and day keys from two
    /// zones describe different spans of time and cannot be added together, so the rows of
    /// a machine on another zone are refused rather than shifted. Its restarts are still
    /// read: each is a set of instants no zone affects.
    timezone: String,
    parser_revision: String,
    daily: Vec<DeviceUsageRow>,
    hourly: Vec<DeviceUsageRow>,
    /// Every restart detection the writing machine knows, its own and those relayed from
    /// other devices. Optional so an upgraded machine still imports a pre-reset-sharing file.
    #[serde(default)]
    resets: Vec<SharedResetEvent>,
}

fn file_name(device_id: &str) -> String {
    format!("{FILE_PREFIX}{device_id}{FILE_SUFFIX}")
}

fn valid_device_id(device_id: &str) -> bool {
    !device_id.is_empty()
        && device_id.len() <= MAX_DEVICE_ID_LEN
        && device_id.chars().all(|character| character.is_ascii_hexdigit())
}

/// Publishes this machine's aggregates and reads in whatever the others have published.
///
/// Runs after every refresh rather than behind a button: a machine used for a fortnight and
/// then opened once must not need anyone to remember anything. A failure at either end is
/// reported and nothing else — a shared folder that is unreachable is not a reason to fail
/// the refresh that produced the numbers.
pub async fn run(state: &Arc<AppState>) -> SharedFolderDiagnostics {
    let settings = state.settings();
    let (Some(folder), Some(device_id)) = (settings.shared_usage_folder, settings.device_id) else {
        return SharedFolderDiagnostics::default();
    };
    let folder = Path::new(&folder);
    let device_name = settings.device_name.unwrap_or_else(crate::settings::default_device_name);

    let mut failures = Vec::new();
    if let Err(error) = export(state, folder, &device_id, &device_name).await {
        failures.push(sanitize_error(&error.to_string(), "Export failed"));
    }
    failures.extend(import_others(state, folder, &device_id).await);

    let completed_at = crate::clock::now().to_string();
    // The folder itself is never named here: the whole point of the shared folder is that
    // it lives wherever the user's sync client keeps it.
    crate::log::write(if failures.is_empty() {
        "shared usage folder exchanged".to_string()
    } else {
        format!("shared usage folder: {}", failures.join(" · "))
    });
    if failures.is_empty() {
        SharedFolderDiagnostics {
            status: "succeeded".to_string(),
            last_completed_at: Some(completed_at),
            error: None,
        }
    } else {
        SharedFolderDiagnostics {
            status: "failed".to_string(),
            last_completed_at: Some(completed_at),
            error: Some(failures.join(" · ")),
        }
    }
}

/// Writes this machine's whole hourly and daily set, as one file that replaces its
/// predecessor. A full replacement rather than an append is what lets a re-export repair a
/// file that was written wrong.
async fn export(
    state: &Arc<AppState>,
    folder: &Path,
    device_id: &str,
    device_name: &str,
) -> Result<()> {
    // The folder is not created: a chosen folder that is not there is a folder no sync
    // client is keeping in step, and silently making a local one would leave this machine
    // exporting into nowhere for as long as it took someone to notice.
    anyhow::ensure!(folder.is_dir(), "The shared usage folder was not found.");
    let (daily, hourly) = state.storage.load_local_export().await?;
    let resets = state.storage.load_reset_export(device_id, device_name).await?;
    let content = serde_json::to_vec(&ExportFile {
        format_version: FORMAT_VERSION,
        device_id: device_id.to_string(),
        device_name: device_name.to_string(),
        timezone: crate::clock::zone_name(),
        parser_revision: CCUSAGE_REVISION.to_string(),
        daily,
        hourly,
        resets,
    })?;

    let path = folder.join(file_name(device_id));
    // A sync client can keep a file online-only, and reading it then waits on a download, so
    // the file work runs off the async workers.
    tokio::task::spawn_blocking(move || {
        if std::fs::read(&path).is_ok_and(|published| published == content) {
            return Ok(());
        }
        // A sync client watching the folder must never pick up half a document.
        crate::fs_atomic::write(&path, &content).context("write the exported aggregates")
    })
    .await
    .context("the export stopped unexpectedly")?
}

/// Reads every other machine's file that has moved since it was last read, or that was last
/// read at an older [`READER_VERSION`] than this build's.
///
/// A file that cannot be read is skipped with a diagnostic and nothing more: a sync client
/// halfway through replacing one is an ordinary event, and the next refresh finds it whole.
async fn import_others(state: &Arc<AppState>, folder: &Path, device_id: &str) -> Vec<String> {
    let known = match state.storage.load_devices().await {
        Ok(devices) => devices,
        Err(error) => return vec![sanitize_error(&error.to_string(), "Import failed")],
    };
    let entries = match std::fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => return vec![sanitize_error(&error.to_string(), "Import failed")],
    };

    let mut failures = Vec::new();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else { continue };
        let Some(file_device) =
            name.strip_prefix(FILE_PREFIX).and_then(|rest| rest.strip_suffix(FILE_SUFFIX))
        else {
            continue;
        };
        // A device identifier is hexadecimal, so anything else between the prefix and the
        // suffix belongs to the sync client rather than to a machine: Proton Drive and
        // Dropbox both name their conflict copies by decorating the original file name.
        // Such a copy is a duplicate of a file already read, and reporting it as an
        // unreadable device would leave the shared-folder status failing until someone
        // deleted a file the sync client is entitled to create.
        if !valid_device_id(file_device) {
            continue;
        }
        if file_device == device_id {
            continue;
        }
        let Some(modified) = entry.metadata().ok().and_then(|metadata| modified_second(&metadata))
        else {
            continue;
        };
        if known.iter().any(|device| device.id == file_device && device.read_current(modified)) {
            continue;
        }
        if let Err(error) = import_one(state, &entry.path(), file_device, device_id, modified).await
        {
            failures.push(format!("{name}: {}", sanitize_error(&error.to_string(), "unreadable")));
        }
    }
    failures
}

/// A file's modification time, in the whole seconds a device's marker stores.
fn modified_second(metadata: &std::fs::Metadata) -> Option<i64> {
    metadata
        .modified()
        .ok()
        .and_then(|modified| jiff::Timestamp::try_from(modified).ok())
        .map(|modified| modified.as_second())
}

/// Forgets another device: its usage leaves every total, and its file is not read again
/// until it changes. A computer that lost its settings publishes under a new identifier and
/// leaves its old file behind, which would otherwise count its usage twice for good.
pub async fn forget(state: &Arc<AppState>, device_id: &str) -> Result<()> {
    anyhow::ensure!(valid_device_id(device_id), "That is not another device.");
    // No folder, or no file in it, leaves nothing to hold back: whatever appears later is new.
    let file_modified_at = state.settings().shared_usage_folder.and_then(|folder| {
        std::fs::metadata(Path::new(&folder).join(file_name(device_id)))
            .ok()
            .and_then(|metadata| modified_second(&metadata))
    });
    anyhow::ensure!(
        state.storage.forget_device(device_id, file_modified_at).await?,
        "That device is not known here."
    );
    crate::log::write("a shared-folder device was forgotten");
    Ok(())
}

/// The length of a local day key (`2026-08-24`) and of a local hour key (`2026-08-24T09:00`).
const DAY_KEY_LEN: usize = 10;
const HOUR_KEY_LEN: usize = 16;

/// Refuses rows that cannot have been produced by this build before SQLite sees them.
fn check_rows(rows: &[DeviceUsageRow], hourly: bool) -> Result<()> {
    for row in rows {
        let date = row.bucket.get(..DAY_KEY_LEN).unwrap_or_default();
        anyhow::ensure!(
            jiff::civil::Date::from_str(date).is_ok_and(|parsed| parsed.to_string() == date)
                && if hourly {
                    row.bucket.len() == HOUR_KEY_LEN
                        && row.bucket.as_bytes().get(10) == Some(&b'T')
                        && row.bucket.as_bytes().get(13) == Some(&b':')
                        && row.bucket.get(14..) == Some("00")
                        && row
                            .bucket
                            .get(11..13)
                            .and_then(|hour| hour.parse::<u8>().ok())
                            .is_some_and(|hour| hour < 24)
                } else {
                    row.bucket.len() == DAY_KEY_LEN
                },
            "carries an unreadable bucket key"
        );
        anyhow::ensure!(
            [row.input, row.cache_read, row.output, row.reasoning, row.total]
                .into_iter()
                .all(|tokens| i64::try_from(tokens).is_ok()),
            "carries a token total outside the supported range"
        );
        anyhow::ensure!(
            row.cost_usd.is_none_or(|cost| cost.is_finite() && cost >= 0.0),
            "carries an invalid cost"
        );
    }
    Ok(())
}

fn check_resets(resets: &[SharedResetEvent]) -> Result<()> {
    for reset in resets {
        anyhow::ensure!(
            reset.device_id.as_deref().is_none_or(valid_device_id),
            "carries an invalid reset device"
        );
        anyhow::ensure!(
            match (reset.bracket_start, reset.bracket_end) {
                (Some(start), Some(end)) => start <= end,
                (None, None) => true,
                _ => false,
            },
            "carries an invalid reset bracket"
        );
        anyhow::ensure!(
            matches!(reset.source.as_str(), "live" | "backfill"),
            "carries an invalid reset source"
        );
        anyhow::ensure!(
            (1..=MAX_WINDOW_DURATION_MINS).contains(&reset.window_duration_mins)
                && (0.0..=MAX_USED_PERCENT).contains(&reset.used_percent_before),
            "carries invalid reset values"
        );
        let duration_seconds = reset.window_duration_mins.checked_mul(60);
        anyhow::ensure!(
            duration_seconds.and_then(|duration| reset.anchored_at.checked_add(duration))
                == Some(reset.new_resets_at)
                && reset.previous_resets_at.checked_sub(reset.anchored_at)
                    == Some(reset.early_by_seconds),
            "carries an inconsistent reset window"
        );
        // The classification is imported as the writing machine recorded it, and deliberately
        // not re-derived from `UNPLANNED_THRESHOLD_SECONDS`. That threshold is a local
        // constant rather than part of the exported format, so checking against it would
        // reject every file another machine had written under the old value the day it
        // moves — the whole device reading as failing over a judgement that was correct
        // when it was made. The arithmetic above is checkable because the identities it
        // asserts are part of the format; this is not. Serde already limits the field to
        // the two variants the enum defines.
        anyhow::ensure!(
            jiff::Timestamp::from_str(&reset.detected_at).is_ok(),
            "carries an unreadable reset timestamp"
        );
    }
    Ok(())
}

async fn import_one(
    state: &Arc<AppState>,
    path: &Path,
    file_device: &str,
    local_id: &str,
    modified: i64,
) -> Result<()> {
    let content = tokio::task::spawn_blocking({
        let path = path.to_owned();
        move || std::fs::read(path)
    })
    .await
    .context("the import stopped unexpectedly")??;
    let published: ExportFile = serde_json::from_slice(&content)?;
    anyhow::ensure!(
        published.format_version <= FORMAT_VERSION,
        "written by a newer QuotaStation; update this computer to read it"
    );
    anyhow::ensure!(published.device_id == file_device, "names a different device inside");
    anyhow::ensure!(valid_device_id(&published.device_id), "names an invalid device");
    // The imported values are bound directly into SQLite and later read as signed integers,
    // dates and reset facts, so the external document has to fit those exact representations.
    check_rows(&published.daily, false)?;
    check_rows(&published.hourly, true)?;
    check_resets(&published.resets)?;
    let timezone = crate::clock::zone_name();
    let same_zone = published.timezone == timezone;

    state
        .storage
        .import_device(
            &DeviceImport {
                id: &published.device_id,
                display_name: &published.device_name,
                parser_revision: &published.parser_revision,
                source_modified_at: modified,
                usage: same_zone
                    .then_some((published.daily.as_slice(), published.hourly.as_slice())),
                resets: &published.resets,
                local_id,
            },
            &crate::clock::now().to_string(),
        )
        .await?;
    anyhow::ensure!(same_zone, "usage aggregated in {} rather than {timezone}", published.timezone);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(bucket: &str) -> DeviceUsageRow {
        DeviceUsageRow {
            provider: "codex".into(),
            bucket: bucket.into(),
            model: "gpt-5".into(),
            service_tier: "default".into(),
            input: 1,
            cache_read: 2,
            output: 3,
            reasoning: 4,
            total: 10,
            cost_usd: Some(0.25),
        }
    }

    #[test]
    fn shared_rows_require_real_canonical_bucket_keys() {
        assert!(check_rows(&[row("2026-08-29")], false).is_ok());
        assert!(check_rows(&[row("2026-08-29T23:00")], true).is_ok());
        assert!(check_rows(&[row("2026-02-29")], false).is_err());
        assert!(check_rows(&[row("2026-08-29T24:00")], true).is_err());
        assert!(check_rows(&[row("2026-08-29T23:30")], true).is_err());
    }

    #[test]
    fn shared_rows_fit_the_database_number_types() {
        let mut invalid_tokens = row("2026-08-29");
        invalid_tokens.total = i64::MAX as u64 + 1;
        assert!(check_rows(&[invalid_tokens], false).is_err());

        let mut invalid_cost = row("2026-08-29");
        invalid_cost.cost_usd = Some(-0.01);
        assert!(check_rows(&[invalid_cost], false).is_err());
    }

    #[test]
    fn device_ids_cannot_be_empty_or_unbounded() {
        assert!(valid_device_id("18dc7f42a1"));
        assert!(!valid_device_id(""));
        assert!(!valid_device_id("not-hex"));
        assert!(!valid_device_id(&"a".repeat(MAX_DEVICE_ID_LEN + 1)));
    }

    #[test]
    fn shared_resets_must_describe_one_consistent_window() {
        let mut reset = SharedResetEvent {
            provider: "codex".into(),
            window_kind: crate::domain::LimitKind::Primary,
            window_duration_mins: 300,
            anchored_at: 1_800_000_000,
            new_resets_at: 1_800_018_000,
            previous_resets_at: 1_800_003_600,
            used_percent_before: 82.0,
            early_by_seconds: 3_600,
            classification: crate::domain::ResetClassification::Scheduled,
            source: "live".into(),
            detected_at: "2027-01-15T08:00:00Z".into(),
            device_id: None,
            device_name: None,
            bracket_start: None,
            bracket_end: None,
        };
        assert!(check_resets(&[reset.clone()]).is_ok());

        reset.new_resets_at += 1;
        assert!(check_resets(&[reset]).is_err());
    }

    #[tokio::test]
    async fn a_file_from_another_time_zone_gives_its_restarts_but_not_its_usage() {
        let (storage, _database) = crate::storage::test_support::open_storage().await;
        let state = Arc::new(AppState::for_tests(storage));
        let other_zone = if crate::clock::zone_name() == "Pacific/Auckland" {
            "Europe/London"
        } else {
            "Pacific/Auckland"
        };
        let file = ExportFile {
            format_version: FORMAT_VERSION,
            device_id: "bb02".into(),
            device_name: "Laptop".into(),
            timezone: other_zone.into(),
            parser_revision: "test".into(),
            daily: vec![row("2026-08-29")],
            hourly: vec![row("2026-08-29T09:00")],
            resets: vec![SharedResetEvent {
                provider: "codex".into(),
                window_kind: crate::domain::LimitKind::Primary,
                window_duration_mins: 300,
                anchored_at: 1_800_000_000,
                new_resets_at: 1_800_018_000,
                previous_resets_at: 1_800_003_600,
                used_percent_before: 82.0,
                early_by_seconds: 3_600,
                classification: crate::domain::ResetClassification::Scheduled,
                source: "live".into(),
                detected_at: "2027-01-15T08:00:00Z".into(),
                device_id: None,
                device_name: None,
                bracket_start: None,
                bracket_end: None,
            }],
        };
        let path = std::env::temp_dir().join(format!(
            "quotastation-sync-{}-{}",
            std::process::id(),
            file_name("bb02")
        ));
        std::fs::write(&path, serde_json::to_vec(&file).expect("serialize")).expect("write file");

        let result = import_one(&state, &path, "bb02", "0a0a", 1).await;
        let _ = std::fs::remove_file(&path);

        assert!(result.is_err(), "the refused rows are still reported");
        let resets = state
            .storage
            .load_reset_history(crate::providers::ProviderKind::Codex)
            .await
            .expect("load resets");
        assert_eq!(resets.len(), 1, "the restart is imported whatever the zone");
        assert_eq!(resets[0].detections[0].device_name.as_deref(), Some("Laptop"));
        let usage = state
            .storage
            .load_usage_range(None, Some("bb02"), "2026-08-29", "2026-08-29")
            .await
            .expect("load usage");
        assert_eq!(usage.usage.total, 0, "rows keyed in another zone are not added");
    }

    #[tokio::test]
    async fn a_file_from_a_newer_build_asks_for_an_update_and_is_not_read() {
        let (storage, _database) = crate::storage::test_support::open_storage().await;
        let state = Arc::new(AppState::for_tests(storage));
        let file = ExportFile {
            format_version: FORMAT_VERSION + 1,
            device_id: "cc03".into(),
            device_name: "Laptop".into(),
            timezone: crate::clock::zone_name(),
            parser_revision: "test".into(),
            daily: vec![row("2026-08-29")],
            hourly: Vec::new(),
            resets: Vec::new(),
        };
        let path = std::env::temp_dir().join(format!(
            "quotastation-sync-{}-{}",
            std::process::id(),
            file_name("cc03")
        ));
        std::fs::write(&path, serde_json::to_vec(&file).expect("serialize")).expect("write file");

        let result = import_one(&state, &path, "cc03", "0a0a", 1).await;
        let _ = std::fs::remove_file(&path);

        assert!(result.expect_err("a newer file is refused").to_string().contains("update"));
        let usage = state
            .storage
            .load_usage_range(None, Some("cc03"), "2026-08-29", "2026-08-29")
            .await
            .expect("load usage");
        assert_eq!(usage.usage.total, 0);
    }

    #[tokio::test]
    async fn an_unchanged_file_an_older_build_read_is_read_again_after_an_upgrade() {
        let (storage, database) = crate::storage::test_support::open_storage().await;
        let state = Arc::new(AppState::for_tests(storage));
        let folder =
            std::env::temp_dir().join(format!("quotastation-sync-upgrade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("create folder");
        let file = ExportFile {
            format_version: FORMAT_VERSION,
            device_id: "dd04".into(),
            device_name: "Laptop".into(),
            timezone: crate::clock::zone_name(),
            parser_revision: "test".into(),
            daily: vec![DeviceUsageRow { provider: "claude:work".into(), ..row("2026-08-29") }],
            hourly: Vec::new(),
            resets: vec![SharedResetEvent {
                provider: "claude:work".into(),
                window_kind: crate::domain::LimitKind::Primary,
                window_duration_mins: 300,
                anchored_at: 1_800_000_000,
                new_resets_at: 1_800_018_000,
                previous_resets_at: 1_800_003_600,
                used_percent_before: 82.0,
                early_by_seconds: 3_600,
                classification: crate::domain::ResetClassification::Scheduled,
                source: "live".into(),
                detected_at: "2027-01-15T08:00:00Z".into(),
                device_id: None,
                device_name: None,
                bracket_start: None,
                bracket_end: None,
            }],
        };
        let path = folder.join(file_name("dd04"));
        std::fs::write(&path, serde_json::to_vec(&file).expect("serialize")).expect("write file");
        let modified = jiff::Timestamp::try_from(
            std::fs::metadata(&path).and_then(|metadata| metadata.modified()).expect("mtime"),
        )
        .expect("timestamp")
        .as_second();

        // What an earlier build leaves behind once it has read this exact file and passed
        // over the account it did not know.
        let raw = sqlx::SqlitePool::connect(&format!("sqlite:{}", database.path.display()))
            .await
            .expect("open the database");
        sqlx::query(
            "INSERT INTO devices \
             (id, display_name, last_import_at, source_modified_at, import_format_version) \
             VALUES ('dd04', 'Laptop', '2026-09-01T00:00:00Z', ?, ?)",
        )
        .bind(modified)
        .bind(READER_VERSION - 1)
        .execute(&raw)
        .await
        .expect("record the earlier read");
        raw.close().await;

        let failures = import_others(&state, &folder, "0a0a").await;
        let _ = std::fs::remove_dir_all(&folder);

        assert!(failures.is_empty(), "{failures:?}");
        let work = crate::providers::ProviderKind::parse("claude:work").expect("an account");
        let resets = state.storage.load_reset_history(work).await.expect("load resets");
        assert_eq!(resets.len(), 1, "the restart the earlier build passed over is imported");
        assert_eq!(
            state.storage.load_usage_providers().await.expect("load providers"),
            [work],
            "the account has a history of its own"
        );
        let devices = state.storage.load_devices().await.expect("load devices");
        let device = devices.iter().find(|device| device.id == "dd04").expect("the device");
        assert!(device.read_current(modified), "the file is now read at this build's version");
    }

    #[tokio::test]
    async fn a_forgotten_device_stays_out_of_the_totals_until_its_file_changes() {
        let folder =
            std::env::temp_dir().join(format!("quotastation-sync-forget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("create folder");
        let (storage, _database) = crate::storage::test_support::open_storage().await;
        let settings = crate::settings::AppSettings {
            shared_usage_folder: Some(folder.display().to_string()),
            ..Default::default()
        };
        let state = Arc::new(AppState::new(
            storage,
            settings,
            std::path::PathBuf::new(),
            Default::default(),
            Vec::new(),
        ));
        let write = |day: &str| {
            let file = ExportFile {
                format_version: FORMAT_VERSION,
                device_id: "ee05".into(),
                device_name: "Old laptop".into(),
                timezone: crate::clock::zone_name(),
                parser_revision: "test".into(),
                daily: vec![row(day)],
                hourly: Vec::new(),
                resets: Vec::new(),
            };
            std::fs::write(folder.join(file_name("ee05")), serde_json::to_vec(&file).unwrap())
                .expect("write file");
        };
        let total = || async {
            state
                .storage
                .load_usage_range(None, Some("ee05"), "2026-08-01", "2026-08-31")
                .await
                .expect("load usage")
                .usage
                .total
        };

        write("2026-08-29");
        assert!(import_others(&state, &folder, "0a0a").await.is_empty());
        assert_eq!(total().await, 10);

        forget(&state, "ee05").await.expect("forget the device");
        assert_eq!(total().await, 0, "its usage leaves the totals");
        assert!(import_others(&state, &folder, "0a0a").await.is_empty());
        assert_eq!(total().await, 0, "the unchanged file is not read back in");

        // A later write is the device still in use, whatever it was forgotten for.
        std::thread::sleep(std::time::Duration::from_millis(1_100));
        write("2026-08-30");
        assert!(import_others(&state, &folder, "0a0a").await.is_empty());
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(total().await, 10, "a changed file is read again");
        assert!(forget(&state, "local").await.is_err(), "this machine cannot be forgotten");
    }

    #[test]
    fn shared_resets_keep_the_classification_the_writing_machine_recorded() {
        // An hour early is Scheduled under the current threshold. A machine that had
        // recorded it as Unplanned still imports, because the threshold behind that call
        // is local to whichever machine made it.
        let reset = SharedResetEvent {
            provider: "codex".into(),
            window_kind: crate::domain::LimitKind::Primary,
            window_duration_mins: 300,
            anchored_at: 1_800_000_000,
            new_resets_at: 1_800_018_000,
            previous_resets_at: 1_800_003_600,
            used_percent_before: 82.0,
            early_by_seconds: 3_600,
            classification: crate::domain::ResetClassification::Unplanned,
            source: "live".into(),
            detected_at: "2027-01-15T08:00:00Z".into(),
            device_id: None,
            device_name: None,
            bracket_start: None,
            bracket_end: None,
        };
        assert!(check_resets(&[reset]).is_ok());
    }
}
