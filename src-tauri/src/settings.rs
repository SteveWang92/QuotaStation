//! What the user has chosen, on disk.
//!
//! The status-line bridge is a separate process that starts before Tauri does, so the
//! preferences it obeys cannot live in the running application's state. They live in one
//! file, which the application writes and both processes read.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::providers::{ProviderKind, claude::Account};

const SETTINGS_FILE: &str = "settings.json";

/// The version of the settings file's layout, written beside the preferences. Only a file
/// that states no version is read for the status-line switches the layout replaces.
const FORMAT_VERSION: u64 = 1;

/// How a provider is named where the name sits beside a reading rather than above one.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProviderLabelStyle {
    /// `CDX`, `CLD` — the taskbar widget's vocabulary, for a row already carrying four
    /// readings.
    #[default]
    Short,
    /// `Codex`, `Claude Code`.
    Full,
}

/// How much room the quick panel takes for the same readings.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum QuickPanelDensity {
    /// A column per provider, each quota window drawn as label, meter and reset time.
    #[default]
    Standard,
    /// One narrow column whatever the provider count, each quota window drawn as the
    /// taskbar widget's single badge/bar/reading row.
    Compact,
}

/// How wide the desktop widget's cards are, and with that whether there is room for usage
/// under the quota.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DesktopWidgetSize {
    Small,
    #[default]
    Medium,
}

/// Where the user left the desktop widget.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct DesktopWidgetPosition {
    /// The Windows device name, as [`AppSettings::taskbar_widget_display`].
    pub display: String,
    /// CSS pixels from the top left of the display's work area, so a change of scaling keeps
    /// the place.
    pub x: f64,
    pub y: f64,
}

/// What the Claude Code status line shows, where, and how.
///
/// Segments are named by string rather than by an enum so that a file naming a segment this
/// build does not know — written by a later version, or by hand — still loads every other
/// preference in it. [`StatusLineLayout::normalized`] reconciles the list with what this
/// build can draw.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StatusLineLayout {
    /// Every segment this build knows, in the order it is drawn within its row.
    pub segments: Vec<SegmentPlacement>,
    #[serde(default)]
    pub quota: QuotaFormat,
    #[serde(default)]
    pub separators: SeparatorStyle,
    #[serde(default)]
    pub colour: ColourMode,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SegmentPlacement {
    pub id: String,
    pub enabled: bool,
    /// One of the rows, numbered from 1.
    pub row: u8,
}

/// Which parts of each quota window are printed.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct QuotaFormat {
    pub used: bool,
    pub remaining: bool,
    pub countdown: bool,
    pub pace: bool,
    pub bar: bool,
}

impl Default for QuotaFormat {
    fn default() -> Self {
        Self { used: true, remaining: false, countdown: true, pace: true, bar: false }
    }
}

/// The marks between segments: one inside a group of related readings, one between groups.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SeparatorStyle {
    /// ` · ` and ` | `.
    #[default]
    Classic,
    /// ` · ` and ` › `.
    Arrow,
    /// ` · ` and the Powerline thin arrow, which needs a Powerline or Nerd Font.
    Powerline,
}

/// Which readings carry a threshold colour.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ColourMode {
    /// Quota and context shares.
    #[default]
    Full,
    QuotaOnly,
    None,
}

pub const STATUS_LINE_ROWS: u8 = 3;

/// Every segment but the quotas, with the row it takes by default: the first says what the
/// session and the project are, the second what Claude Code reported about this session,
/// and the third what QuotaStation itself counted, after the quotas that open it.
const SEGMENTS: [(&str, u8); 28] = [
    ("model", 1),
    ("mode", 1),
    ("sessionName", 1),
    ("agent", 1),
    ("outputStyle", 1),
    ("vimMode", 1),
    ("version", 1),
    ("directory", 1),
    ("branch", 1),
    ("gitOperation", 1),
    ("stash", 1),
    ("lastCommit", 1),
    ("tag", 1),
    ("release", 1),
    ("pullRequest", 1),
    ("context", 2),
    ("largeContext", 2),
    ("cache", 2),
    ("sessionCost", 2),
    ("linesChanged", 2),
    ("duration", 2),
    ("tokenSpeed", 2),
    ("firstToken", 2),
    ("today", 3),
    ("week", 3),
    ("lastReset", 3),
    ("resetCredits", 3),
    ("quotaAge", 3),
];

/// What the line showed before it was configurable. Everything else starts switched off, so
/// an existing installation renders unchanged until the user asks for more.
const ON_BY_DEFAULT: [&str; 8] =
    ["model", "mode", "directory", "branch", "pullRequest", "context", "cache", "sessionCost"];

/// The segment a provider's quota is drawn in. Every account of one client shares its
/// segment, so the layout is the same whichever accounts a computer has.
pub fn quota_segment_id(provider: ProviderKind) -> String {
    format!("quota:{}", provider.client().key())
}

impl Default for StatusLineLayout {
    fn default() -> Self {
        Self::legacy(true, true)
    }
}

impl StatusLineLayout {
    /// The layout the two switches that came before it described. Both on is the default
    /// line: the session on two rows and every provider's quota on the third. Without the
    /// detail only the model and the quota are left, on one row.
    pub(crate) fn legacy(extra_details: bool, other_providers: bool) -> Self {
        let placed = |(id, row): &(&str, u8)| SegmentPlacement {
            id: id.to_string(),
            enabled: (extra_details || *id == "model") && ON_BY_DEFAULT.contains(id),
            row: if extra_details { *row } else { 1 },
        };
        let session = SEGMENTS.iter().filter(|(_, row)| *row < STATUS_LINE_ROWS).map(placed);
        let counted = SEGMENTS.iter().filter(|(_, row)| *row == STATUS_LINE_ROWS).map(placed);
        // This client's own quota first, as it always has been.
        let providers = std::iter::once(ProviderKind::CLAUDE)
            .chain(ProviderKind::CLIENTS.into_iter().filter(|kind| *kind != ProviderKind::CLAUDE));
        let quotas = providers.map(|kind| SegmentPlacement {
            id: quota_segment_id(kind),
            enabled: other_providers || kind == ProviderKind::CLAUDE,
            row: if extra_details { STATUS_LINE_ROWS } else { 1 },
        });
        Self {
            segments: session.chain(quotas).chain(counted).collect(),
            quota: QuotaFormat::default(),
            separators: SeparatorStyle::default(),
            colour: ColourMode::default(),
        }
    }

    /// The stored layout reconciled with this build: unknown and repeated segments dropped,
    /// rows kept in range, and a segment the file never mentioned added switched off, so
    /// the settings page can still offer it.
    pub fn normalized(mut self) -> Self {
        let known = Self::default().segments;
        let mut seen = std::collections::HashSet::new();
        self.segments.retain(|segment| {
            known.iter().any(|known| known.id == segment.id) && seen.insert(segment.id.clone())
        });
        for segment in &mut self.segments {
            segment.row = segment.row.clamp(1, STATUS_LINE_ROWS);
        }
        for missing in known {
            if !seen.contains(&missing.id) {
                self.segments.push(SegmentPlacement { enabled: false, ..missing });
            }
        }
        self
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    /// Which palette every window but the taskbar widget is drawn in. Dark is the default
    /// because it is what QuotaStation looked like before the choice existed; the widget
    /// follows the Windows taskbar instead, which is not a preference anyone expressed.
    #[serde(default)]
    pub theme: crate::theme::ThemePreference,
    #[serde(default = "enabled")]
    pub taskbar_widget_enabled: bool,
    /// Which display's taskbar hosts the status, by Windows device name (`\\.\DISPLAY1`).
    /// Unset — and a name no longer attached — means the primary taskbar, so unplugging a
    /// monitor moves the status rather than losing it.
    #[serde(default)]
    pub taskbar_widget_display: Option<String>,
    #[serde(default)]
    pub desktop_widget_enabled: bool,
    /// Locked, the widget lets every click through to the desktop under it.
    #[serde(default)]
    pub desktop_widget_locked: bool,
    #[serde(default)]
    pub desktop_widget_size: DesktopWidgetSize,
    /// How opaque a card's background is, in percent. The readings on it are always opaque.
    #[serde(default = "desktop_widget_opacity")]
    pub desktop_widget_opacity: u8,
    /// Unset means the primary display's top right corner.
    #[serde(default)]
    pub desktop_widget_position: Option<DesktopWidgetPosition>,
    #[serde(default)]
    pub quick_panel_density: QuickPanelDensity,
    #[serde(default)]
    pub status_line_provider_labels: ProviderLabelStyle,
    #[serde(default)]
    pub status_line_layout: StatusLineLayout,
    /// Whether a quota window crossing the shared warning or critical share is announced.
    #[serde(default = "enabled")]
    pub notify_low_quota: bool,
    /// Whether a provider that stops answering, or whose data goes stale, is announced.
    #[serde(default = "enabled")]
    pub notify_read_failures: bool,
    /// Whether a confirmed quota window restart is announced.
    #[serde(default = "enabled")]
    pub notify_quota_resets: bool,
    /// How this machine names itself to the others sharing a usage folder. Generated once
    /// and then kept: the rows another machine has stored for it are keyed by this, so a
    /// new identifier would orphan every one of them. Unset until the first start that
    /// wrote one.
    #[serde(default)]
    pub device_id: Option<String>,
    /// What the device split calls this machine. Defaults to the computer name, and is
    /// only a label — renaming the machine renames the rows rather than splitting them.
    #[serde(default)]
    pub device_name: Option<String>,
    /// Which "possibly restarted early" notes the user has acknowledged, as
    /// `provider:windowKind:newResetsAt`. The note explains the expiry the window is
    /// showing right now, so keying it on that expiry is what brings it back at the next
    /// restart without ever bringing back the one already read. The settings page rewrites
    /// the whole list against the windows currently in view, which is what keeps it short.
    #[serde(default)]
    pub dismissed_reset_notices: Vec<String>,
    /// The providers whose quota is not tracked, by
    /// [`crate::providers::ProviderKind::key`]. Nothing starts their client to read a
    /// percentage and no surface draws one, so a client that cannot answer stops being
    /// asked. Their usage history is unaffected: it is parsed from files already on disk
    /// and keeps its place in the charts. Stored as plain keys so a file written by a
    /// later version, naming a provider this one has never heard of, still loads every
    /// other preference in it.
    #[serde(default)]
    pub quota_disabled_providers: Vec<String>,
    /// What the user calls each Claude account, by [`ProviderKind::key`]. One not named here
    /// goes by [`Account::default_name`].
    #[serde(default)]
    pub account_names: BTreeMap<String, String>,
    /// The folder this machine's aggregates are written to and the other machines' are
    /// read from — whatever folder a sync client already keeps in step. Unset is the
    /// ordinary single-machine case, where nothing is exported or read.
    #[serde(default)]
    pub shared_usage_folder: Option<String>,
    /// The IANA zone every hour and day bucket and every displayed time follows; unset
    /// follows Windows. See [`crate::clock`].
    #[serde(default)]
    pub time_zone: Option<String>,
    /// Whether this computer's clock is checked against internet time. Off unless chosen,
    /// because it is a request QuotaStation would send of its own.
    #[serde(default)]
    pub clock_check: bool,
    /// Whether the latest pricing catalog is downloaded every day. Off unless chosen, for
    /// the same reason.
    #[serde(default)]
    pub auto_update_pricing: bool,
}

impl AppSettings {
    /// What a Claude account is called while another one is `shown` with it. Nothing names the
    /// only one.
    pub fn account_name(&self, account: Account, shown: &[ProviderKind]) -> Option<String> {
        if shown.iter().filter(|kind| kind.client() == ProviderKind::CLAUDE).count() < 2 {
            return None;
        }
        let chosen = self
            .account_names
            .get(account.key())
            .map(|name| name.trim())
            .filter(|name| !name.is_empty());
        let default = || {
            // `.claude-personal` has the better claim to the default account's usual name.
            let taken = shown.iter().any(|kind| kind.key() == "claude:personal");
            if taken && account == Account::DEFAULT {
                "Main".to_string()
            } else {
                account.default_name()
            }
        };
        Some(chosen.map_or_else(default, str::to_string))
    }

    /// A provider's full and short name beside the other providers `shown` with it. Claude
    /// Code goes by its account's name only while there is another account to tell it from.
    pub fn names_of(&self, provider: ProviderKind, shown: &[ProviderKind]) -> (String, String) {
        let account_name = match provider {
            ProviderKind::Claude(account) => self.account_name(account, shown),
            ProviderKind::Codex => None,
        };
        match account_name {
            Some(name) => (format!("Claude {name}"), short_account_name(&name)),
            None => (provider.display_name().to_string(), provider.short_name().to_string()),
        }
    }
}

/// An account's name in the three characters [`ProviderKind::short_name`] has: its first
/// letter and the consonants after it, as `CDX` is of Codex, or its first three letters where
/// it has too few.
fn short_account_name(name: &str) -> String {
    let letters: Vec<char> = name.chars().filter(|letter| letter.is_alphanumeric()).collect();
    let mut short: Vec<char> = letters
        .iter()
        .enumerate()
        .filter(|(index, letter)| *index == 0 || !"aeiouAEIOU".contains(**letter))
        .map(|(_, letter)| *letter)
        .collect();
    if short.len() < 3 {
        short = letters;
    }
    short.into_iter().take(3).collect::<String>().to_uppercase()
}

/// A fresh identity for this machine.
///
/// It has one job: to differ from the other machine's. Two first starts cannot land on the
/// same nanosecond, and the value is written once and then read for good.
pub fn new_device_id() -> String {
    format!("{:x}", jiff::Timestamp::now().as_nanosecond())
}

/// What this machine calls itself before anyone renames it.
pub fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "This machine".to_string())
}

fn enabled() -> bool {
    true
}

fn desktop_widget_opacity() -> u8 {
    80
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            theme: crate::theme::ThemePreference::default(),
            taskbar_widget_enabled: enabled(),
            taskbar_widget_display: None,
            desktop_widget_enabled: false,
            desktop_widget_locked: false,
            desktop_widget_size: DesktopWidgetSize::default(),
            desktop_widget_opacity: desktop_widget_opacity(),
            desktop_widget_position: None,
            quick_panel_density: QuickPanelDensity::default(),
            status_line_provider_labels: ProviderLabelStyle::default(),
            status_line_layout: StatusLineLayout::default(),
            notify_low_quota: enabled(),
            notify_read_failures: enabled(),
            notify_quota_resets: enabled(),
            device_id: None,
            device_name: None,
            dismissed_reset_notices: Vec::new(),
            quota_disabled_providers: Vec::new(),
            account_names: BTreeMap::new(),
            shared_usage_folder: None,
            time_zone: None,
            clock_check: false,
            auto_update_pricing: false,
        }
    }
}

/// Anything unreadable is answered with the defaults: a preference that cannot be read is
/// a preference not yet expressed, never a reason to stop. The next save writes those
/// defaults over the file, so an unreadable one is logged and copied aside first, where the
/// choices it held can still be read back by hand.
pub fn load(path: &Path) -> AppSettings {
    let content = match std::fs::read(path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return AppSettings::default();
        }
        Err(error) => {
            crate::log::write(format!("settings could not be read; using defaults: {error}"));
            return AppSettings::default();
        }
    };
    match parse(&content) {
        Ok(settings) => settings,
        Err(error) => {
            // The status-line bridge loads the settings on every render, so a copy already
            // holding these bytes is left as it is.
            let kept = path.with_extension("unreadable.json");
            let outcome = if std::fs::read(&kept).is_ok_and(|copy| copy == content) {
                "already copied aside".to_string()
            } else {
                match std::fs::write(&kept, &content) {
                    Ok(()) => "copied aside".to_string(),
                    Err(copy_error) => format!("not copied: {copy_error}"),
                }
            };
            // The kind and position only: serde's message quotes the offending value, which
            // can be the shared folder's path. A value of the wrong type has no position.
            let position = if error.line() == 0 {
                String::new()
            } else {
                format!(" at line {} column {}", error.line(), error.column())
            };
            crate::log::write(format!(
                "settings unreadable ({:?} error{position}), using defaults ({outcome})",
                error.classify()
            ));
            AppSettings::default()
        }
    }
}

fn parse(content: &[u8]) -> serde_json::Result<AppSettings> {
    let stored: serde_json::Value = serde_json::from_slice(content)?;
    let mut settings: AppSettings = serde_json::from_value(stored.clone())?;
    // A file that states no version may carry the switches the layout replaces —
    // `statusLineFullDetails`, or the pair after it — and a choice expressed there is kept.
    // Any version is otherwise read the same way: a field this build does not know is
    // ignored, and a value it does not know makes the file unreadable, as above.
    let version = stored.get("formatVersion").and_then(serde_json::Value::as_u64).unwrap_or(0);
    if version == 0 && stored.get("statusLineLayout").is_none() {
        let switch = |key: &str| stored.get(key).and_then(serde_json::Value::as_bool);
        let full = switch("statusLineFullDetails").unwrap_or(true);
        settings.status_line_layout = StatusLineLayout::legacy(
            switch("statusLineExtraDetails").unwrap_or(full),
            switch("statusLineOtherProviders").unwrap_or(full),
        );
    }
    settings.status_line_layout = settings.status_line_layout.normalized();
    // Below this the text no longer reads over every wallpaper.
    settings.desktop_widget_opacity = settings.desktop_widget_opacity.clamp(60, 100);
    // A zone name this build does not know — edited by hand, or dropped from the zone
    // database — cannot be honoured, and is read as no choice made.
    if settings.time_zone.as_deref().is_some_and(|name| crate::clock::resolve(name).is_err()) {
        settings.time_zone = None;
    }
    Ok(settings)
}

/// The settings as a process with no Tauri handle can find them.
pub fn load_default() -> AppSettings {
    default_path().map(|path| load(&path)).unwrap_or_default()
}

fn default_path() -> Option<PathBuf> {
    crate::providers::claude::statusline::app_data_dir().map(|dir| dir.join(SETTINGS_FILE))
}

pub fn save(path: &Path, settings: &AppSettings) -> Result<(), String> {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct SettingsFile<'a> {
        format_version: u64,
        #[serde(flatten)]
        settings: &'a AppSettings,
    }
    let file = SettingsFile { format_version: FORMAT_VERSION, settings };
    let content = serde_json::to_string_pretty(&file).map_err(|error| error.to_string())?;
    // The status-line process reads this file while the application is running. Publish a
    // complete replacement so it never sees a truncated JSON document, and a failed write
    // leaves the last saved preferences intact.
    crate::fs_atomic::write(path, content).map_err(|error| error.to_string())?;
    remove_abandoned_staging(path);
    Ok(())
}

/// A process killed between the write and the rename leaves its staging file behind, and
/// nothing else would ever collect it. A completed save is the moment to sweep: the
/// application is single-instance and only it writes these names, so anything still here
/// belongs to a run that is over.
fn remove_abandoned_staging(path: &Path) {
    let (Some(parent), Some(name)) = (path.parent(), path.file_name().and_then(|n| n.to_str()))
    else {
        return;
    };
    let prefix = format!("{name}.");
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_name) = entry.file_name().into_string() else {
            continue;
        };
        if file_name.starts_with(&prefix) && file_name.ends_with(".tmp") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("quotastation-{name}-settings.json"));
        let _ = std::fs::remove_file(&path);
        let _ =
            std::fs::remove_file(path.with_extension(format!("json.{}.tmp", std::process::id())));
        path
    }

    #[test]
    fn a_file_written_by_an_earlier_build_keeps_the_choices_it_recorded() {
        let settings: AppSettings =
            serde_json::from_str(r#"{"taskbarWidgetEnabled":false}"#).expect("read old settings");
        assert!(!settings.taskbar_widget_enabled, "the recorded choice survives");
        assert_eq!(
            settings.taskbar_widget_display, None,
            "no display chosen means the primary one"
        );
        assert!(!settings.desktop_widget_enabled, "the desktop widget waits to be asked for");
        assert_eq!(settings.desktop_widget_opacity, 80);
        assert_eq!(settings.status_line_provider_labels, ProviderLabelStyle::Short);
        assert_eq!(settings.status_line_layout, StatusLineLayout::default());
        assert!(settings.notify_low_quota, "an unrecorded choice takes its default");
        assert!(settings.notify_read_failures, "an unrecorded choice takes its default");
        assert!(settings.notify_quota_resets, "an unrecorded choice takes its default");
    }

    fn enabled_ids(layout: &StatusLineLayout) -> Vec<(&str, u8)> {
        layout
            .segments
            .iter()
            .filter(|segment| segment.enabled)
            .map(|segment| (segment.id.as_str(), segment.row))
            .collect()
    }

    #[test]
    fn the_old_status_line_switches_become_the_layout_they_described() {
        let path = scratch("legacy-status-line-details");
        std::fs::write(&path, r#"{"statusLineFullDetails":false}"#).expect("write old settings");
        assert_eq!(
            enabled_ids(&load(&path).status_line_layout),
            [("model", 1), ("quota:claude", 1)]
        );

        std::fs::write(
            &path,
            r#"{"statusLineExtraDetails":false,"statusLineOtherProviders":true}"#,
        )
        .expect("write old settings");
        assert_eq!(
            enabled_ids(&load(&path).status_line_layout),
            [("model", 1), ("quota:claude", 1), ("quota:codex", 1)]
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn only_a_file_from_before_the_version_is_read_as_the_old_switches() {
        let path = scratch("versioned");
        save(&path, &AppSettings::default()).expect("write the settings");
        let written: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).expect("read back"))
                .expect("a JSON object");
        assert_eq!(written["formatVersion"], FORMAT_VERSION);

        std::fs::write(&path, r#"{"formatVersion":1,"statusLineFullDetails":false}"#)
            .expect("write versioned settings");
        assert_eq!(load(&path).status_line_layout, StatusLineLayout::default().normalized());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn a_hand_edited_layout_is_reconciled_with_what_this_build_can_draw() {
        let path = scratch("edited-layout");
        std::fs::write(
            &path,
            r#"{"statusLineLayout":{"segments":[
                {"id":"quota:codex","enabled":true,"row":9},
                {"id":"weather","enabled":true,"row":1},
                {"id":"model","enabled":true,"row":1},
                {"id":"model","enabled":false,"row":2}
            ]}}"#,
        )
        .expect("write edited settings");
        let layout = load(&path).status_line_layout;
        assert_eq!(enabled_ids(&layout), [("quota:codex", STATUS_LINE_ROWS), ("model", 1)]);
        assert_eq!(
            layout.segments.len(),
            StatusLineLayout::default().segments.len(),
            "every known segment is still offered"
        );
        let _ = std::fs::remove_file(path);
    }

    /// Every field moved away from its default, so a field the file format drops shows up.
    fn customised() -> AppSettings {
        AppSettings {
            theme: crate::theme::ThemePreference::Light,
            taskbar_widget_enabled: false,
            taskbar_widget_display: Some("\\\\.\\DISPLAY2".to_string()),
            desktop_widget_enabled: true,
            desktop_widget_locked: true,
            desktop_widget_size: DesktopWidgetSize::Small,
            desktop_widget_opacity: 60,
            desktop_widget_position: Some(DesktopWidgetPosition {
                display: "\\\\.\\DISPLAY2".to_string(),
                x: 24.5,
                y: 12.0,
            }),
            quick_panel_density: QuickPanelDensity::Compact,
            status_line_provider_labels: ProviderLabelStyle::Full,
            status_line_layout: StatusLineLayout {
                quota: QuotaFormat { bar: true, ..QuotaFormat::default() },
                separators: SeparatorStyle::Powerline,
                colour: ColourMode::QuotaOnly,
                ..StatusLineLayout::legacy(false, false)
            },
            notify_low_quota: false,
            notify_read_failures: false,
            notify_quota_resets: false,
            device_id: Some("18f3c".to_string()),
            device_name: Some("Workshop".to_string()),
            dismissed_reset_notices: vec!["codex:primary:1781654400".to_string()],
            quota_disabled_providers: vec!["codex".to_string()],
            account_names: BTreeMap::from([("claude:work".to_string(), "Office".to_string())]),
            shared_usage_folder: Some("D:\\Sync\\QuotaStation".to_string()),
            time_zone: Some("Europe/London".to_string()),
            clock_check: true,
            auto_update_pricing: true,
        }
    }

    #[test]
    fn a_claude_account_is_named_only_beside_another_one() {
        let work = ProviderKind::parse("claude:work").expect("an account");
        let named = |names: (&str, &str)| (names.0.to_string(), names.1.to_string());
        let mut settings = AppSettings::default();
        let one = [ProviderKind::Codex, ProviderKind::CLAUDE];
        assert_eq!(settings.names_of(ProviderKind::CLAUDE, &one), named(("Claude Code", "CLD")));

        let two = [ProviderKind::Codex, ProviderKind::CLAUDE, work];
        assert_eq!(settings.names_of(ProviderKind::Codex, &two), named(("Codex", "CDX")));
        assert_eq!(
            settings.names_of(ProviderKind::CLAUDE, &two),
            named(("Claude Personal", "PRS"))
        );
        assert_eq!(settings.names_of(work, &two), named(("Claude Work", "WRK")));

        settings.account_names.insert(work.key().to_string(), "Joe".to_string());
        assert_eq!(settings.names_of(work, &two), named(("Claude Joe", "JOE")));

        let personal = ProviderKind::parse("claude:personal").expect("an account");
        let both = [ProviderKind::CLAUDE, personal];
        assert_eq!(settings.names_of(ProviderKind::CLAUDE, &both), named(("Claude Main", "MAI")));
        assert_eq!(settings.names_of(personal, &both), named(("Claude Personal", "PRS")));
    }

    #[test]
    fn an_unknown_time_zone_in_the_file_is_read_as_no_choice() {
        let path = scratch("unknown-zone");
        std::fs::write(&path, r#"{"timeZone":"Mars/Olympus_Mons","taskbarWidgetEnabled":false}"#)
            .expect("write edited settings");
        let settings = load(&path);
        assert_eq!(settings.time_zone, None);
        assert!(!settings.taskbar_widget_enabled, "every other preference is kept");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn an_unreadable_file_is_kept_aside_before_the_defaults_replace_it() {
        let folder = std::env::temp_dir().join("quotastation-unreadable-settings");
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("create folder");
        let path = folder.join(SETTINGS_FILE);
        let broken = r#"{"sharedUsageFolder":"D:\\Sync","theme":"neon"}"#;
        std::fs::write(&path, broken).expect("write broken settings");
        assert_eq!(load(&path), AppSettings::default());
        assert_eq!(
            std::fs::read_to_string(folder.join("settings.unreadable.json")).expect("kept aside"),
            broken
        );

        let not_text = b"{\"theme\":\"\xff\"}";
        std::fs::write(&path, not_text).expect("write settings that are not UTF-8");
        assert_eq!(load(&path), AppSettings::default());
        assert_eq!(
            std::fs::read(folder.join("settings.unreadable.json")).expect("kept aside"),
            not_text
        );
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn settings_survive_a_round_trip_through_the_file_format() {
        let settings = customised();
        let encoded = serde_json::to_string(&settings).expect("encode");
        assert_eq!(serde_json::from_str::<AppSettings>(&encoded).expect("decode"), settings);
    }

    #[test]
    fn a_save_collects_the_staging_file_a_killed_run_left_behind() {
        let path = scratch("staging");
        let abandoned = path.with_extension("json.4294967295.tmp");
        std::fs::write(&abandoned, "{}").expect("leave a staging file behind");
        save(&path, &AppSettings::default()).expect("write the settings");
        assert!(!abandoned.exists(), "the dead run's staging file is collected");
        assert_eq!(load(&path), AppSettings::default(), "the settings themselves survive");
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn replacing_the_settings_file_keeps_the_last_complete_record() {
        let path = scratch("atomic");
        save(&path, &AppSettings::default()).expect("write the first settings");
        let expected = customised();
        save(&path, &expected).expect("replace the settings");
        assert_eq!(load(&path), expected);
        let _ = std::fs::remove_file(path);
    }
}
