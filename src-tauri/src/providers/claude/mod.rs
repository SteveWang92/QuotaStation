pub mod accounts;
pub mod conversation;
mod cost;
mod history;
pub mod notifications;
mod plan;
mod reading_history;
mod session;
mod sessions;
pub mod statusline;
mod timing;

use anyhow::Result;

use crate::domain::{LimitKind, LimitWindow, LiveSnapshot};

#[cfg(test)]
use crate::domain::{Freshness, PaceLevel, QuotaLevel, WindowSource};

pub use accounts::Account;
pub use history::read_history;
pub use reading_history::read_observations;

/// Claude's rolling session window, in minutes.
pub const FIVE_HOUR_WINDOW_MINS: i64 = 300;
/// Claude's long window is seven days, which `LimitKind::window_label` names "Weekly".
pub const SEVEN_DAY_WINDOW_MINS: i64 = 10_080;

/// One account's quota, from the two sources this machine can offer, in order of what each one
/// actually knows.
///
/// Claude Code's own status line is the better of them: when the bridge is installed it
/// hands over both windows with the percentage consumed and the exact restart, needs no
/// credential, and shares no rate limit. It only speaks while Claude Code is running, so the
/// session logs remain underneath it — they are written whatever else is configured, and
/// they give the five-hour window's timing, though never an allowance.
pub async fn read_live(account: Account) -> Result<LiveSnapshot> {
    let plan_type = plan::plan_type(account);
    let reported = statusline::read_windows(account)?;
    // The session logs give the five-hour window alone, and a window the status line
    // reported wins the merge below, so the logs are parsed only when it did not.
    if reported.iter().any(|window| window.kind == LimitKind::Primary) {
        let limits = merge_windows(reported, Vec::new());
        return Ok(logged(
            account,
            LiveSnapshot {
                plan_type,
                limits,
                earned_reset_count: None,
                earned_reset_expires_at: None,
            },
        ));
    }
    let mut snapshot = match session::read_live(account, plan_type.clone()).await {
        Ok(snapshot) => snapshot,
        // The session logs are the fallback, so their absence only ends the read when
        // nothing else answered either.
        Err(error) if reported.is_empty() => return Err(error),
        Err(_) => {
            crate::log::write(format!("{} session logs unreadable", account.key()));
            LiveSnapshot {
                plan_type,
                limits: Vec::new(),
                earned_reset_count: None,
                earned_reset_expires_at: None,
            }
        }
    };
    snapshot.limits = merge_windows(reported, snapshot.limits);
    Ok(logged(account, snapshot))
}

fn logged(account: Account, snapshot: LiveSnapshot) -> LiveSnapshot {
    for limit in &snapshot.limits {
        crate::log::write(format!(
            "{} window {}: used {:?}% resets_at {:?}",
            account.key(),
            limit.label,
            limit.used_percent,
            limit.resets_at
        ));
    }
    snapshot
}

/// Combines two readings of the same windows, where `preferred` is the better-informed
/// source. A window only one source knows about is kept: the sources describe the same two
/// windows but not always both of them, and dropping a known window would hide a limit that
/// is really there.
fn merge_windows(preferred: Vec<LimitWindow>, fallback: Vec<LimitWindow>) -> Vec<LimitWindow> {
    let mut merged = preferred;
    for window in fallback {
        if !merged.iter().any(|kept| kept.kind == window.kind) {
            merged.push(window);
        }
    }
    // Declaration order of the kinds is display order on every surface.
    merged.sort_by_key(|window| match window.kind {
        LimitKind::Primary => 0,
        LimitKind::Secondary => 1,
    });
    merged
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(kind: LimitKind, used_percent: Option<f64>, resets_at: i64) -> LimitWindow {
        LimitWindow {
            kind,
            label: kind.window_label(Some(FIVE_HOUR_WINDOW_MINS)),
            used_percent,
            window_duration_mins: Some(FIVE_HOUR_WINDOW_MINS),
            resets_at: Some(resets_at),
            source: WindowSource::StatusLine,
            observed_at: 100,
            freshness: Freshness::Fresh,
            status_level: QuotaLevel::Healthy,
            pace: PaceLevel::OnTrack,
        }
    }

    #[test]
    fn the_better_informed_source_owns_a_window_both_report() {
        let merged = merge_windows(
            vec![window(LimitKind::Primary, Some(30.0), 100)],
            vec![window(LimitKind::Primary, None, 200)],
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].used_percent, Some(30.0));
        assert_eq!(merged[0].resets_at, Some(100));
    }

    #[test]
    fn a_window_only_the_fallback_knows_survives_the_merge() {
        let merged = merge_windows(
            vec![window(LimitKind::Secondary, Some(12.0), 500)],
            vec![window(LimitKind::Primary, None, 200)],
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].kind, LimitKind::Primary, "windows stay in display order");
        assert_eq!(merged[1].kind, LimitKind::Secondary);
    }

    #[test]
    fn a_fallback_alone_is_still_a_reading() {
        let merged = merge_windows(Vec::new(), vec![window(LimitKind::Primary, None, 200)]);
        assert_eq!(merged.len(), 1);
    }
}
