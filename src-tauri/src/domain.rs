use serde::{Deserialize, Serialize};

use crate::providers::ProviderKind;

pub const CCUSAGE_REVISION: &str = "033c1f7631f603fc939fdc85163e8203f0084f83";
/// How the vendored parsers turn tokens into a cost. Raised when an audited ccusage update
/// changes the cost of the same tokens; a row priced under a lower one is priced again in
/// full, and an update that leaves costs alone keeps every settled price.
pub const COST_REVISION: i64 = 1;
pub const PRICING_CATALOG_REVISION: &str = env!("QUOTASTATION_PRICING_REVISION");

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Freshness {
    Fresh,
    Stale,
    Unavailable,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CompactStatusLevel {
    Healthy,
    Warning,
    Critical,
    Stale,
    Unavailable,
}

/// The shares of a window that earn each level. Every surface reads them from here, so a
/// percentage never means one thing on the dashboard and another in the tray.
pub const WARNING_PERCENT: f64 = 70.0;
pub const CRITICAL_PERCENT: f64 = 90.0;

/// The largest share a provider may report for a window. Claude Code's low-priority mode
/// keeps a session working past the limit, so a reading above 100 is real usage rather
/// than a broken payload; this ceiling only rejects a figure no provider would publish.
pub const MAX_USED_PERCENT: f64 = 200.0;

/// How loud one window's own reading is.
///
/// The core says which of the three a reading has earned and stops there. What each level
/// looks like belongs to whichever surface is drawing it: the same 95% is a red the eye
/// finds on a near-black dashboard and a different red on a white one, and the core has no
/// business knowing which theme the window it is being read in happens to be wearing.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QuotaLevel {
    /// Also where a window with no published percentage lands: it is tracked rather than
    /// in trouble.
    #[default]
    Healthy,
    Warning,
    Critical,
}

pub fn quota_level(used_percent: Option<f64>) -> QuotaLevel {
    match used_percent {
        Some(value) if value >= CRITICAL_PERCENT => QuotaLevel::Critical,
        Some(value) if value >= WARNING_PERCENT => QuotaLevel::Warning,
        _ => QuotaLevel::Healthy,
    }
}

/// How wide a lead or a lag has to be before the pace is worth marking. A burst of work
/// early in a window is ordinary, and a marker that appears constantly says nothing.
const PACE_BAND: f64 = 10.0;

/// Whether a window is being spent faster or slower than it is elapsing.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum PaceLevel {
    /// Inside the band, and also where a window is missing the percentage, the restart
    /// time or the duration the comparison needs: nothing to say rather than on the line.
    #[default]
    OnTrack,
    Ahead,
    Behind,
}

/// The share consumed against the share of the window that has passed.
///
/// This is deliberately the cheap comparison: it needs no history and no rate estimate, and
/// it answers the one question a bar and a countdown together still cannot — at this pace,
/// does the allowance outlast the window? Every surface reads the answer from here, so the
/// status line and the panel never mark the same window differently.
pub fn pace_level(
    used_percent: Option<f64>,
    resets_at: Option<i64>,
    window_duration_mins: Option<i64>,
    now: i64,
) -> PaceLevel {
    let Some(used) = used_percent else { return PaceLevel::OnTrack };
    let Some(minutes) = window_duration_mins.filter(|minutes| *minutes > 0) else {
        return PaceLevel::OnTrack;
    };
    let Some(resets_at) = resets_at else { return PaceLevel::OnTrack };
    let minutes = minutes as f64;
    let remaining = (resets_at - now) as f64 / 60.0;
    let elapsed = (minutes - remaining).clamp(0.0, minutes);
    match used.clamp(0.0, 100.0) - elapsed / minutes * 100.0 {
        difference if difference > PACE_BAND => PaceLevel::Ahead,
        difference if difference < -PACE_BAND => PaceLevel::Behind,
        _ => PaceLevel::OnTrack,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactStatus {
    pub level: CompactStatusLevel,
    pub label: String,
}

impl CompactStatus {
    fn unavailable() -> Self {
        Self { level: CompactStatusLevel::Unavailable, label: "Provider unavailable".to_string() }
    }
}

impl CompactStatusLevel {
    /// How loudly a level asks to be looked at, so one aggregate status can stand in for
    /// several providers. A provider that cannot be read at all outranks one that is
    /// merely running low, because only the first needs the user to go and fix something.
    fn severity(self) -> u8 {
        match self {
            CompactStatusLevel::Healthy => 0,
            CompactStatusLevel::Stale => 1,
            CompactStatusLevel::Warning => 2,
            CompactStatusLevel::Unavailable => 3,
            CompactStatusLevel::Critical => 4,
        }
    }
}

/// The single status the tray icon, the taskbar accent, and the panel header show when
/// several providers are on screen at once. It is the loudest provider's own status.
pub fn aggregate_status(snapshots: &[ProviderSnapshot]) -> CompactStatus {
    // A provider whose quota is switched off has no reading to contribute, and letting its
    // status stand in would make the tray report the loudest thing nobody is watching.
    let tracked = snapshots.iter().filter(|snapshot| !snapshot.quota_disabled);
    tracked
        .map(|snapshot| &snapshot.compact_status)
        .max_by_key(|status| status.level.severity())
        .cloned()
        .unwrap_or_else(|| {
            if snapshots.is_empty() {
                CompactStatus::unavailable()
            } else {
                CompactStatus {
                    level: CompactStatusLevel::Unavailable,
                    label: "Quota tracking off".to_string(),
                }
            }
        })
}

/// Declaration order is display order, and the ordering derives make it so wherever windows
/// are collected by kind rather than listed in the order they were read.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum LimitKind {
    Primary,
    Secondary,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WindowSource {
    AppServer,
    SessionLog,
    StatusLine,
}

impl WindowSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AppServer => "app_server",
            Self::SessionLog => "session_log",
            Self::StatusLine => "status_line",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "app_server" => Some(Self::AppServer),
            "session_log" => Some(Self::SessionLog),
            "status_line" => Some(Self::StatusLine),
            _ => None,
        }
    }
}

impl LimitKind {
    /// Live acquisition and restored snapshots share this naming so every surface
    /// describes the same quota window identically.
    pub fn window_label(self, window_duration_mins: Option<i64>) -> String {
        match window_duration_mins {
            Some(300) => "5-hour window".to_string(),
            Some(10_080) => "Weekly window".to_string(),
            Some(value) if value % 1_440 == 0 => format!("{}-day window", value / 1_440),
            Some(value) if value % 60 == 0 => format!("{}-hour window", value / 60),
            _ => match self {
                LimitKind::Primary => "Primary window",
                LimitKind::Secondary => "Secondary window",
            }
            .to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitWindow {
    pub kind: LimitKind,
    pub label: String,
    pub used_percent: Option<f64>,
    pub window_duration_mins: Option<i64>,
    pub resets_at: Option<i64>,
    pub source: WindowSource,
    pub observed_at: i64,
    pub freshness: Freshness,
    /// This window's own level. A provider is as loud as its loudest window, but a window
    /// is only ever as loud as itself: a weekly allowance barely touched must not turn red
    /// because the five-hour one beside it ran out.
    ///
    /// Left at its default where windows are read, and filled by `resolve_derived_state`
    /// before any surface sees one — an acquisition path reports a reading, it does not
    /// decide how loud the reading is.
    #[serde(default)]
    pub status_level: QuotaLevel,
    /// Whether this window is being spent ahead of or behind the clock. Filled beside
    /// `status_level`, for the same reason: how a reading compares with its own window is
    /// one rule, and a surface that decided it for itself would be a second copy of it.
    #[serde(default)]
    pub pace: PaceLevel,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ResetClassification {
    /// The window restarted at, or close enough to, the expiry Codex had published.
    Scheduled,
    /// The server restarted the window well before its published expiry, discarding the
    /// unused remainder and moving the next expiry later.
    Unplanned,
}

impl ResetClassification {
    pub fn as_str(self) -> &'static str {
        match self {
            ResetClassification::Scheduled => "scheduled",
            ResetClassification::Unplanned => "unplanned",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitResetEvent {
    pub window_kind: LimitKind,
    pub window_label: String,
    pub window_duration_mins: i64,
    /// When the restarted window began, recovered from its new expiry.
    pub anchored_at: i64,
    pub new_resets_at: i64,
    pub previous_resets_at: i64,
    pub used_percent_before: f64,
    /// Tokens recorded against the window this restart closed, or `None` when no hourly
    /// row ever covered it. Stored on the event rather than summed on the way out, because
    /// the hourly rows behind it are pruned long before the event is — see
    /// `Storage::refresh_reset_tokens` for how it is built and when it stops moving.
    pub tokens_in_window: Option<u64>,
    pub early_by_seconds: i64,
    pub classification: ResetClassification,
    /// How far apart the detections below place the restart: the latest anchor minus the
    /// earliest.
    pub anchor_spread_seconds: i64,
    /// Every device's detection of this restart, the one the fields above come from first.
    pub detections: Vec<ResetDetection>,
}

/// One device's detection of a restart. Each device's own judgement is kept beside the
/// event's rather than folded into it, so a disagreement stays visible.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResetDetection {
    /// The device's name, or `None` for a restart recorded before detections were
    /// attributed to a device.
    pub device_name: Option<String>,
    pub local: bool,
    pub source: String,
    pub anchored_at: i64,
    pub classification: ResetClassification,
}

/// One device's detection of a restart, safe to exchange through the shared folder. The
/// token total is intentionally absent: each receiving machine derives it from the usage it
/// has imported.
///
/// A file carries every detection its machine knows, including ones relayed from other
/// devices, so a restart outlives the file of the device that saw it. The attribution and
/// bracket are absent from a file an earlier build wrote, whose detections are that file's
/// own device's.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedResetEvent {
    pub provider: String,
    pub window_kind: LimitKind,
    pub window_duration_mins: i64,
    pub anchored_at: i64,
    pub new_resets_at: i64,
    pub previous_resets_at: i64,
    pub used_percent_before: f64,
    pub early_by_seconds: i64,
    pub classification: ResetClassification,
    pub source: String,
    pub detected_at: String,
    #[serde(default)]
    pub device_id: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    /// When the two readings the detection compared were taken.
    #[serde(default)]
    pub bracket_start: Option<i64>,
    #[serde(default)]
    pub bracket_end: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub input: u64,
    pub cache_read: u64,
    pub output: u64,
    pub reasoning: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsage {
    pub model: String,
    pub tokens: u64,
    pub percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub provider: ProviderKind,
    pub display_name: String,
    /// The same name in the three characters a crowded row can spare.
    pub short_name: String,
    /// This machine has no local client for the provider, but another device contributed
    /// usage rows. Its history is complete enough to display; quota remains readable only
    /// on the machine that runs the provider.
    pub remote_usage_only: bool,
    pub plan_type: Option<String>,
    pub limits: Vec<LimitWindow>,
    pub earned_reset_count: Option<u64>,
    /// When the soonest of those credits expires. A count with no expiry beside it is the
    /// ordinary case for a provider that publishes only the total.
    pub earned_reset_expires_at: Option<i64>,
    /// Most recent restarts first, so a surface can both annotate the window currently
    /// running and list the ones before it.
    pub recent_resets: Vec<LimitResetEvent>,
    pub today: TokenUsage,
    pub api_equivalent_cost_usd: Option<f64>,
    pub models: Vec<ModelUsage>,
    /// The last seven local days of tokens, oldest first and today last, with the days
    /// nothing was recorded on carried as zeroes. One series answers both the trend and
    /// the comparison with yesterday, which is its last pair.
    pub daily_totals: Vec<u64>,
    pub freshness: Freshness,
    pub stale_age_seconds: Option<u64>,
    pub compact_status: CompactStatus,
    pub last_attempt_at: Option<String>,
    pub last_live_success_at: Option<String>,
    pub last_history_success_at: Option<String>,
    pub live_error: Option<String>,
    /// The provider is reachable and says this machine is signed out. It is not a read
    /// failure — nothing here is broken and nothing is worth retrying quickly — so it is
    /// carried separately from `live_error` and phrased as its own state everywhere.
    pub sign_in_required: bool,
    /// The user has switched this provider's quota off. Nothing reads it and no surface
    /// draws it; everything below — today's totals, the history, the charts — is untouched.
    pub quota_disabled: bool,
    pub history_error: Option<String>,
    pub parser_revision: String,
    pub pricing_catalog_revision: String,
}

impl ProviderSnapshot {
    pub fn new(provider: ProviderKind) -> Self {
        Self {
            provider,
            display_name: provider.display_name().to_string(),
            short_name: provider.short_name().to_string(),
            remote_usage_only: false,
            plan_type: None,
            limits: Vec::new(),
            earned_reset_count: None,
            earned_reset_expires_at: None,
            recent_resets: Vec::new(),
            today: TokenUsage::default(),
            api_equivalent_cost_usd: None,
            models: Vec::new(),
            daily_totals: Vec::new(),
            freshness: Freshness::Unavailable,
            stale_age_seconds: None,
            compact_status: CompactStatus::unavailable(),
            last_attempt_at: None,
            last_live_success_at: None,
            last_history_success_at: None,
            live_error: None,
            sign_in_required: false,
            quota_disabled: false,
            history_error: None,
            parser_revision: CCUSAGE_REVISION.to_string(),
            pricing_catalog_revision: crate::pricing::revision(),
        }
    }

    /// Drops everything this snapshot says about quota, for a provider whose quota this
    /// machine does not show: switched off, or known only through another device's usage.
    pub fn clear_quota(&mut self) {
        self.limits.clear();
        self.earned_reset_count = None;
        self.earned_reset_expires_at = None;
        self.recent_resets.clear();
        self.live_error = None;
        self.sign_in_required = false;
    }

    /// Quota freshness follows only from live acquisition and each window's own source
    /// timestamp. A successful history parse must never renew an older quota reading.
    pub fn resolve_derived_state(&mut self) {
        // Quota nobody asked for is not quota that failed. Everything the surfaces draw
        // from this snapshot below the quota block reads on unchanged.
        if self.quota_disabled {
            self.freshness = Freshness::Unavailable;
            self.stale_age_seconds = None;
            self.compact_status = CompactStatus {
                level: CompactStatusLevel::Unavailable,
                label: "Quota tracking off".to_string(),
            };
            return;
        }
        if self.remote_usage_only {
            self.freshness = Freshness::Fresh;
            self.stale_age_seconds = None;
            self.compact_status = CompactStatus {
                level: CompactStatusLevel::Healthy,
                label: "Usage from another device".to_string(),
            };
            return;
        }
        let now = crate::clock::now().as_second();
        for limit in &mut self.limits {
            let age = now.saturating_sub(limit.observed_at);
            let max_age = match limit.source {
                WindowSource::AppServer => {
                    self.provider.live_refresh_interval().as_secs() as i64 * 3
                }
                WindowSource::SessionLog => limit.window_duration_mins.unwrap_or(300) * 60,
                WindowSource::StatusLine => limit.window_duration_mins.unwrap_or(300) * 60 / 5,
            };
            limit.freshness = if age <= max_age { Freshness::Fresh } else { Freshness::Stale };
            limit.status_level = quota_level(limit.used_percent);
            limit.pace =
                pace_level(limit.used_percent, limit.resets_at, limit.window_duration_mins, now);
        }
        self.freshness = if self.last_live_success_at.is_none() || self.limits.is_empty() {
            Freshness::Unavailable
        } else if self.live_error.is_some()
            || self.limits.iter().any(|limit| limit.freshness == Freshness::Stale)
        {
            Freshness::Stale
        } else {
            Freshness::Fresh
        };
        self.update_compact_status();
    }

    pub fn update_compact_status(&mut self) {
        self.stale_age_seconds = self
            .limits
            .iter()
            .map(|limit| crate::clock::now().as_second().saturating_sub(limit.observed_at) as u64)
            .max()
            .or_else(|| self.last_live_success_at.as_deref().and_then(age_seconds));
        // A signed-out provider has an answer rather than a fault, and saying which one it
        // is stops every surface reading it as a source that broke.
        if self.sign_in_required {
            self.compact_status = CompactStatus {
                level: CompactStatusLevel::Unavailable,
                label: "Signed out".to_string(),
            };
            return;
        }
        self.compact_status = if self.freshness == Freshness::Unavailable || self.limits.is_empty()
        {
            CompactStatus::unavailable()
        } else if self.freshness == Freshness::Stale {
            CompactStatus { level: CompactStatusLevel::Stale, label: "Data stale".to_string() }
        } else {
            let peak = self.limits.iter().filter_map(|limit| limit.used_percent).reduce(f64::max);
            match peak {
                Some(value) if value >= CRITICAL_PERCENT => CompactStatus {
                    level: CompactStatusLevel::Critical,
                    label: "Quota critical".to_string(),
                },
                Some(value) if value >= WARNING_PERCENT => CompactStatus {
                    level: CompactStatusLevel::Warning,
                    label: "Quota running low".to_string(),
                },
                Some(_) => CompactStatus {
                    level: CompactStatusLevel::Healthy,
                    label: "Quota healthy".to_string(),
                },
                // A window can be known without its allowance being published, which is
                // the ordinary case for a provider read from its own logs. That is a
                // working provider with less to say, not a broken one.
                None => CompactStatus {
                    level: CompactStatusLevel::Healthy,
                    label: "Window tracked".to_string(),
                },
            }
        };
    }
}

/// Every provider in one payload. The surfaces show them side by side, so asking for
/// them together keeps a refresh to a single round trip and stops two providers being
/// drawn from different moments.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceSnapshot {
    pub providers: Vec<ProviderSnapshot>,
    pub aggregate: CompactStatus,
    /// How far the core's trusted time is ahead of this computer's clock, in milliseconds,
    /// so the renderer's countdowns run on the trusted time too: the measured offset after a
    /// check, the move itself during a hold, and zero otherwise.
    pub clock_offset_ms: i64,
    /// Present while nothing timestamped is recorded because the system clock moved.
    #[serde(default)]
    pub clock_hold: Option<ClockHold>,
}

/// Why nothing timestamped is being recorded, for the surfaces to say so.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockHold {
    /// When the system clock was found to have moved, by the trusted time.
    pub since: String,
    /// How far the system clock now sits ahead of the trusted time, in milliseconds.
    pub system_ahead_ms: i64,
    /// Whether a check against internet time can settle it.
    pub check_enabled: bool,
}

impl WorkspaceSnapshot {
    pub fn new(providers: Vec<ProviderSnapshot>, check_enabled: bool) -> Self {
        let aggregate = aggregate_status(&providers);
        let clock_hold = crate::clock::held().map(|hold| ClockHold {
            since: jiff::Timestamp::from_millisecond(hold.since_ms)
                .unwrap_or_else(|_| crate::clock::now())
                .to_string(),
            system_ahead_ms: hold.system_ahead_ms,
            check_enabled,
        });
        Self { providers, aggregate, clock_offset_ms: crate::clock::offset_ms(), clock_hold }
    }
}

fn age_seconds(value: &str) -> Option<u64> {
    let observed = value.parse::<jiff::Timestamp>().ok()?;
    let elapsed = crate::clock::now().duration_since(observed);
    Some(elapsed.as_secs().max(0) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh_snapshot(used_percent: f64) -> ProviderSnapshot {
        provider_snapshot(ProviderKind::Codex, used_percent)
    }

    fn provider_snapshot(provider: ProviderKind, used_percent: f64) -> ProviderSnapshot {
        let mut snapshot = ProviderSnapshot {
            freshness: Freshness::Fresh,
            limits: vec![LimitWindow {
                kind: LimitKind::Primary,
                label: "Primary window".to_string(),
                used_percent: Some(used_percent),
                window_duration_mins: Some(300),
                resets_at: None,
                source: WindowSource::AppServer,
                observed_at: jiff::Timestamp::now().as_second(),
                freshness: Freshness::Fresh,
                status_level: QuotaLevel::Healthy,
                pace: PaceLevel::OnTrack,
            }],
            ..ProviderSnapshot::new(provider)
        };
        snapshot.update_compact_status();
        snapshot
    }

    #[test]
    fn pace_compares_the_share_used_against_the_share_of_the_window_elapsed() {
        // Half of a five-hour window has passed.
        const NOW: i64 = 1_800_000_000;
        let halfway = Some(NOW + 150 * 60);
        assert_eq!(pace_level(Some(80.0), halfway, Some(300), NOW), PaceLevel::Ahead);
        assert_eq!(pace_level(Some(20.0), halfway, Some(300), NOW), PaceLevel::Behind);
        assert_eq!(pace_level(Some(55.0), halfway, Some(300), NOW), PaceLevel::OnTrack);
        assert_eq!(
            pace_level(None, halfway, Some(300), NOW),
            PaceLevel::OnTrack,
            "no percentage, nothing to compare"
        );
        assert_eq!(
            pace_level(Some(80.0), None, Some(300), NOW),
            PaceLevel::OnTrack,
            "no restart time, no elapsed share"
        );
        assert_eq!(
            pace_level(Some(80.0), halfway, None, NOW),
            PaceLevel::OnTrack,
            "no duration, no elapsed share"
        );
    }

    #[test]
    fn window_labels_describe_the_server_reported_duration() {
        assert_eq!(LimitKind::Primary.window_label(Some(300)), "5-hour window");
        assert_eq!(LimitKind::Secondary.window_label(Some(10_080)), "Weekly window");
        assert_eq!(LimitKind::Secondary.window_label(Some(2_880)), "2-day window");
        assert_eq!(LimitKind::Primary.window_label(None), "Primary window");
    }

    #[test]
    fn compact_status_uses_shared_quota_thresholds() {
        assert_eq!(fresh_snapshot(69.0).compact_status.level, CompactStatusLevel::Healthy);
        assert_eq!(fresh_snapshot(70.0).compact_status.level, CompactStatusLevel::Warning);
        assert_eq!(fresh_snapshot(90.0).compact_status.level, CompactStatusLevel::Critical);
    }

    #[test]
    fn history_success_does_not_renew_an_old_live_window() {
        let now = jiff::Timestamp::now();
        let mut snapshot = ProviderSnapshot {
            limits: vec![LimitWindow {
                kind: LimitKind::Primary,
                label: "5-hour window".to_string(),
                used_percent: Some(20.0),
                window_duration_mins: Some(300),
                resets_at: Some(now.as_second() + 3_600),
                source: WindowSource::AppServer,
                observed_at: now.as_second() - 901,
                freshness: Freshness::Fresh,
                status_level: QuotaLevel::Healthy,
                pace: PaceLevel::OnTrack,
            }],
            last_live_success_at: Some(now.to_string()),
            last_history_success_at: Some(now.to_string()),
            ..ProviderSnapshot::new(ProviderKind::Codex)
        };
        snapshot.resolve_derived_state();
        assert_eq!(snapshot.freshness, Freshness::Stale);
        assert_eq!(snapshot.limits[0].freshness, Freshness::Stale);
    }

    #[test]
    fn an_old_status_line_reading_is_stale_even_after_a_successful_refresh() {
        let now = jiff::Timestamp::now();
        let mut snapshot = ProviderSnapshot {
            limits: vec![LimitWindow {
                kind: LimitKind::Primary,
                label: "5-hour window".to_string(),
                used_percent: Some(20.0),
                window_duration_mins: Some(300),
                resets_at: Some(now.as_second() + 600),
                source: WindowSource::StatusLine,
                observed_at: now.as_second() - 3_601,
                freshness: Freshness::Fresh,
                status_level: QuotaLevel::Healthy,
                pace: PaceLevel::OnTrack,
            }],
            last_live_success_at: Some(now.to_string()),
            ..ProviderSnapshot::new(ProviderKind::Claude)
        };
        snapshot.resolve_derived_state();
        assert_eq!(snapshot.freshness, Freshness::Stale);
        assert_eq!(snapshot.limits[0].freshness, Freshness::Stale);
    }

    #[test]
    fn each_window_is_coloured_by_its_own_reading_not_the_providers() {
        let mut snapshot = provider_snapshot(ProviderKind::Claude, 92.0);
        snapshot.limits.push(LimitWindow {
            kind: LimitKind::Secondary,
            label: "Weekly window".to_string(),
            used_percent: Some(59.0),
            window_duration_mins: Some(10_080),
            resets_at: None,
            source: WindowSource::StatusLine,
            observed_at: jiff::Timestamp::now().as_second(),
            freshness: Freshness::Fresh,
            status_level: QuotaLevel::Healthy,
            pace: PaceLevel::OnTrack,
        });
        snapshot.last_live_success_at = Some(jiff::Timestamp::now().to_string());
        snapshot.resolve_derived_state();
        assert_eq!(snapshot.compact_status.level, CompactStatusLevel::Critical);
        assert_eq!(snapshot.limits[0].status_level, QuotaLevel::Critical);
        assert_eq!(
            snapshot.limits[1].status_level,
            QuotaLevel::Healthy,
            "a barely used window keeps its own level beside a spent one"
        );
    }

    #[test]
    fn stale_status_takes_priority_over_quota_thresholds() {
        let mut snapshot = fresh_snapshot(95.0);
        snapshot.freshness = Freshness::Stale;
        snapshot.update_compact_status();
        assert_eq!(snapshot.compact_status.level, CompactStatusLevel::Stale);
    }

    #[test]
    fn the_aggregate_reports_the_loudest_provider() {
        let healthy = provider_snapshot(ProviderKind::Codex, 20.0);
        let critical = provider_snapshot(ProviderKind::Codex, 95.0);
        let aggregate = aggregate_status(&[healthy.clone(), critical]);
        assert_eq!(aggregate.level, CompactStatusLevel::Critical);

        // An unreadable provider outranks one that is merely running low.
        let mut unavailable = provider_snapshot(ProviderKind::Codex, 20.0);
        unavailable.freshness = Freshness::Unavailable;
        unavailable.update_compact_status();
        let warning = provider_snapshot(ProviderKind::Codex, 80.0);
        assert_eq!(
            aggregate_status(&[warning, unavailable]).level,
            CompactStatusLevel::Unavailable
        );

        assert_eq!(aggregate_status(&[healthy]).level, CompactStatusLevel::Healthy);
    }

    #[test]
    fn an_empty_workspace_still_reports_a_status() {
        assert_eq!(
            WorkspaceSnapshot::new(Vec::new(), false).aggregate.level,
            CompactStatusLevel::Unavailable
        );
    }
}

#[derive(Debug, Clone)]
pub struct HistorySnapshot {
    pub days: Vec<HistoryDay>,
    /// The same usage bucketed by local hour, for the recent window an hourly chart can
    /// cover. A parse reaches back as far as the provider's own sessions go, but nothing
    /// is stored hourly past [`HOURLY_HISTORY_DAYS`], so the parser stops there too.
    pub hours: Vec<HistoryHour>,
}

/// One local hour of usage, as the per-model rows it is stored and summed from.
#[derive(Debug, Clone)]
pub struct HistoryHour {
    /// The local hour this bucket opened, as `YYYY-MM-DDTHH:00`.
    pub hour_start: String,
    pub model_rows: Vec<ModelUsageRow>,
}

/// How far back hourly usage is parsed and kept. Beyond this the daily rows are the whole
/// record, which is what every range longer than a few days is drawn from anyway.
pub const HOURLY_HISTORY_DAYS: i64 = 14;

#[derive(Debug, Clone)]
pub struct HistoryDay {
    pub date: String,
    pub usage: TokenUsage,
    pub models: Vec<ModelUsage>,
    pub cost_usd: f64,
    pub model_rows: Vec<ModelUsageRow>,
}

/// One session as the parser read it, with what the provider's own client said it cost
/// where the client said anything at all.
///
/// Every session the parser has entries for is here. Claude Code records a cost of its own
/// only in recent sessions and Codex records none, so the client's side is optional and
/// the parser's side is what every row carries.
///
/// Neither cost is a bill. Nothing is charged per token on a subscription, so both figures
/// are API-equivalent estimates, and the pair — where there is a pair — says whether the
/// local catalog still agrees with the vendor's accounting.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCost {
    /// The client's own identifier for the session. It stays on this machine: the shared
    /// folder export carries aggregates, and nothing that names a session goes into it.
    pub session_id: String,
    /// The first entry the parser read for this session, and the span to its last. Both
    /// are measured the same way for every session, whatever its client recorded.
    pub session_started_at: String,
    pub duration_ms: i64,
    /// What the pricing catalog makes of the session's tokens.
    pub computed_cost_usd: f64,
    /// Whether that figure was reached without the client's own numbers. The parser prices
    /// an entry from the catalog only while the entry carries no cost of its own; once one
    /// does, both sides are the same number and their agreement means nothing.
    pub independent: bool,
    /// What the client accounted the session to, and the rest of what only it can say.
    /// `None` throughout for a session whose client recorded nothing.
    pub reported_cost_usd: Option<f64>,
    /// Whether the client could price every model the session used. A client that met a
    /// model it has no price for reports a total that is short of the session.
    pub reported_complete: Option<bool>,
    /// How much of the session was spent waiting on the provider.
    pub api_duration_ms: Option<i64>,
    pub lines_added: Option<i64>,
    pub lines_removed: Option<i64>,
    /// The session's tokens as the parser deduplicated them, so a session agrees with the
    /// day it belongs to rather than with the client's own second count of the same work.
    pub usage: TokenUsage,
    /// The models the session used, most expensive first.
    pub models: Vec<String>,
    /// What each model cost and the tokens it was priced for, which is what lets a later
    /// parse keep a settled price. Only storage reads it.
    #[serde(skip)]
    pub model_costs: Vec<SessionModelCost>,
}

/// One model's share of a session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SessionModelCost {
    pub model: String,
    pub tokens: u64,
    pub cost_usd: f64,
}

/// Every session in a range, with the costs summed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCostSnapshot {
    pub sessions: Vec<SessionCost>,
    /// Both sums cover only the sessions whose client reported a cost, because a total
    /// that compared all of one side against some of the other would be a wrong number
    /// rather than a partial one.
    pub reported_cost_usd: f64,
    pub computed_cost_usd: f64,
}

/// How far the catalog's pricing is from the client's own, over the sessions that carry
/// both. `None` when a set holds nothing comparable, which is every Codex session and any
/// Claude Code session older than the record.
pub fn session_gap_percent(sessions: &[SessionCost]) -> Option<f64> {
    let compared = sessions.iter().filter(|session| session.reported_cost_usd.is_some());
    let reported: f64 = compared.clone().filter_map(|session| session.reported_cost_usd).sum();
    let computed: f64 = compared.map(|session| session.computed_cost_usd).sum();
    (reported > 0.0).then(|| (computed - reported) / reported * 100.0)
}

#[derive(Debug, Clone)]
pub struct ModelUsageRow {
    pub model: String,
    pub input: u64,
    pub cache_read: u64,
    pub output: u64,
    pub reasoning: u64,
    pub total: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyUsagePoint {
    pub date: String,
    pub usage: TokenUsage,
    pub api_equivalent_cost_usd: Option<f64>,
    /// This day's own model mix, largest first. The daily rows are already stored per
    /// model, so a day can say which models made it up without a second query and without
    /// the renderer reparsing anything.
    pub models: Vec<ModelUsage>,
}

/// The highest share of a quota window this machine observed on one day.
///
/// A day is summarised by its peak rather than its last reading: a window that filled and
/// restarted inside the same day is described by how full it got, and the restart itself is
/// carried separately by the reset events.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaHistoryPoint {
    pub date: String,
    pub peak_used_percent: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaHistoryWindow {
    pub kind: LimitKind,
    pub label: String,
    pub points: Vec<QuotaHistoryPoint>,
}

/// What a provider's quota did across a date range, and every restart recorded inside it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaHistorySnapshot {
    pub start_date: String,
    pub end_date: String,
    pub windows: Vec<QuotaHistoryWindow>,
    /// Restarts anchored inside the range, oldest first, so they can be drawn along the
    /// same axis as the windows above them.
    pub resets: Vec<LimitResetEvent>,
}

/// One hour of usage, the hourly counterpart of [`DailyUsagePoint`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HourlyUsagePoint {
    /// The local hour this bucket opened, as `YYYY-MM-DDTHH:00`.
    pub hour_start: String,
    pub usage: TokenUsage,
    pub api_equivalent_cost_usd: Option<f64>,
    pub models: Vec<ModelUsage>,
}

/// What a range looks like at hourly resolution.
///
/// Short ranges are read hour by hour rather than day by day: three columns say nothing
/// about when a day's work happened. Only the hours with usage are returned; the renderer
/// draws the empty ones from the range itself.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageHoursSnapshot {
    pub start_date: String,
    pub end_date: String,
    pub hours: Vec<HourlyUsagePoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageRangeSnapshot {
    pub start_date: String,
    pub end_date: String,
    pub usage: TokenUsage,
    pub api_equivalent_cost_usd: Option<f64>,
    pub models: Vec<ModelUsage>,
    pub days: Vec<DailyUsagePoint>,
    /// Which machines the range's tokens were parsed on, largest first. One entry is the
    /// ordinary case and says nothing worth drawing; the split matters once a second
    /// machine's aggregates are being read in.
    pub devices: Vec<DeviceUsage>,
}

/// A rolling window of hours, answered as both the totals and the hours behind them.
///
/// A calendar range is two dates and the day rows under it; a window of the last so many
/// hours is not, because the days at its two ends are partial. Both halves are summed from
/// the same hourly rows so nothing on the surface disagrees with anything else on it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindowSnapshot {
    pub range: UsageRangeSnapshot,
    pub hours: UsageHoursSnapshot,
}

/// One machine's share of a range.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceUsage {
    pub device_id: String,
    pub display_name: String,
    pub local: bool,
    pub tokens: u64,
    pub percent: f64,
}

/// One aggregated bucket as it travels between machines: a day or an hour of one model's
/// tokens, named by the provider it belongs to rather than by a local row id.
///
/// This is the whole vocabulary of the exported file. Nothing here can identify a project,
/// a session, a path or an account — the numbers, the model name, and when.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceUsageRow {
    pub provider: String,
    /// The local date (`2026-08-24`) for a daily row, the local hour (`2026-08-24T09:00`)
    /// for an hourly one. Which of the two it is comes from the list it arrived in.
    pub bucket: String,
    pub model: String,
    pub service_tier: String,
    pub input: u64,
    pub cache_read: u64,
    pub output: u64,
    pub reasoning: u64,
    pub total: u64,
    pub cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AcquisitionDiagnostics {
    pub acquisition_path: String,
    pub label: String,
    pub status: String,
    pub last_attempt_at: Option<String>,
    pub last_success_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatcherDiagnostics {
    pub status: String,
    pub watched_location_count: usize,
    pub last_event_at: Option<String>,
    pub error: Option<String>,
}

impl Default for WatcherDiagnostics {
    fn default() -> Self {
        Self {
            status: "starting".to_string(),
            watched_location_count: 0,
            last_event_at: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsSnapshot {
    pub watcher: WatcherDiagnostics,
    pub acquisitions: Vec<AcquisitionDiagnostics>,
    pub retention: RetentionDiagnostics,
    pub shared_folder: SharedFolderDiagnostics,
    pub clock: ClockDiagnostics,
    /// Every machine contributing to the totals, this one first. A machine that stopped
    /// exporting still appears, with the time its aggregates were last read: totals that
    /// quietly lost a contributor are worse than totals that say so.
    pub devices: Vec<DeviceDiagnostics>,
    pub parser_revision: String,
    pub pricing_catalog_revision: String,
    pub app_version: String,
    pub build_commit: String,
    /// Which build this is. The same version number ships as a debug build, a portable
    /// executable and an installed one, and they behave differently enough — where the
    /// executable lives, what Claude Code's hooks point at — that a bug report about "0.1.0"
    /// is not answerable without it.
    pub build_kind: String,
}

/// What the check against internet time measured, when it is on.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClockDiagnostics {
    pub enabled: bool,
    pub offset_ms: i64,
    pub last_checked_at: Option<String>,
    pub error: Option<String>,
}

/// What the shared usage folder last did. `off` is the state with no folder chosen, which
/// is not a failure and must not be reported as one.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SharedFolderDiagnostics {
    pub status: String,
    pub last_completed_at: Option<String>,
    pub error: Option<String>,
}

impl Default for SharedFolderDiagnostics {
    fn default() -> Self {
        Self { status: "off".to_string(), last_completed_at: None, error: None }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDiagnostics {
    pub id: String,
    pub display_name: String,
    pub local: bool,
    /// When this device's aggregates were last read in. `None` for the local device, whose
    /// rows are written by the parser rather than imported.
    pub last_import_at: Option<String>,
    /// When the other device last wrote the shared file its rows were read from. `None` for
    /// the local device.
    pub file_modified_at: Option<String>,
    /// How many quota restarts this device detected, as far as this machine knows.
    pub restart_count: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RetentionDiagnostics {
    pub status: String,
    pub last_completed_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct LiveSnapshot {
    pub plan_type: Option<String>,
    pub limits: Vec<LimitWindow>,
    pub earned_reset_count: Option<u64>,
    pub earned_reset_expires_at: Option<i64>,
}
