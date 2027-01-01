import { invoke } from "@tauri-apps/api/core";
import { ArrowUpRight, RefreshCw } from "lucide-react";
import { useCallback, useState } from "react";
import { logActivity } from "../activity";
import { useAppSettings } from "../appSettings";
import { errorMessage } from "../errors";
import {
  formatCompactNumber,
  formatCurrency,
  formatDelta,
  formatNumber,
  formatResetTimestamp,
  formatSeenOn,
  formatShortMoment,
  formatWindowBadge,
} from "../format";
import { statusColor } from "../theme";
import type { LimitResetEvent, ProviderSnapshot, WorkspaceSnapshot } from "../types";
import { useReportedHeight } from "../useReportedHeight";
import { useSnapshot } from "../useSnapshot";
import { quotaProviders } from "../workspace";
import { AccountDot } from "./AccountDot";
import { ProviderSetup } from "./ProviderSetup";
import { QuotaGlanceRow } from "./QuotaGlanceRow";
import { latestPerWindow, QuotaSection } from "./QuotaSection";
import { WeekTrend } from "./WeekTrend";

/** How many of the day's models a column this narrow can name with their shares. */
const COMPACT_MODELS = 2;
/** The standard column has room for one more, each with its own bar. */
const STANDARD_MODELS = 3;

/**
 * When a quota window last restarted and what it stood at, which is what explains a
 * percentage that moved with nobody working.
 */
function RestartLine({ restart }: { restart: LimitResetEvent }) {
  const before = `${Math.round(restart.usedPercentBefore)}%`;
  const seenOn = formatSeenOn(restart);
  return (
    <p
      className="quick-restart"
      title={`${restart.windowLabel} restarted ${formatResetTimestamp(restart.anchoredAt)} at ${before} used${seenOn ? ` · ${seenOn}` : ""}`}
    >
      <span>Restart</span>
      <strong>{formatWindowBadge(restart.windowDurationMins, restart.windowLabel)}</strong>
      <time dateTime={new Date(restart.anchoredAt * 1_000).toISOString()}>
        {formatShortMoment(restart.anchoredAt)}
      </time>
      <span>· {before}</span>
    </p>
  );
}

interface ProviderColumnProps {
  snapshot: ProviderSnapshot;
  /** Every provider in the workspace, which decides what tells this one apart. */
  providers: ProviderSnapshot[];
}

/**
 * The same provider at compact density: one line per quota window, the week behind them, and
 * what today went to. The exact reset time, the tenths of a percent and the exact token count
 * are all a dashboard away.
 */
function CompactProvider({ snapshot, providers }: ProviderColumnProps) {
  const providerColor = statusColor(snapshot.compactStatus);
  // Yesterday and today are the last two days of the same week the trend is drawn from.
  const delta = formatDelta(snapshot.today.total, snapshot.dailyTotals.at(-2) ?? 0);
  return (
    <section className="quick-provider" aria-label={`${snapshot.displayName} status`}>
      <header className="quick-provider-header">
        <h2>
          <AccountDot provider={snapshot.provider} providers={providers} />
          {snapshot.displayName}
        </h2>
        <span style={{ color: providerColor }}>{snapshot.compactStatus.label}</span>
      </header>
      {snapshot.signInRequired ? (
        <p className="quick-provider-note">
          Signed out — sign in with the {snapshot.displayName} client again.
        </p>
      ) : snapshot.limits.length > 0 ? (
        <div className="quick-windows">
          {snapshot.limits.map((limit) => (
            <QuotaGlanceRow
              key={limit.kind}
              limit={limit}
              label={`${snapshot.displayName} ${limit.label}`}
              fallbackColor={providerColor}
              showPace
              // The row has no room for the exact local time, and it is the one thing here
              // that a countdown cannot be read off.
              title={`${limit.label} — ${formatResetTimestamp(limit.resetsAt)}`}
            />
          ))}
        </div>
      ) : (
        <p className="quick-provider-note">No quota window reported yet.</p>
      )}
      <WeekTrend snapshot={snapshot} />
      {/* Today's figures in their compact form: the exact count needs more width than the
          whole panel has, and the dashboard is where it is read exactly. */}
      <p className="quick-today">
        <span>Today</span>
        <strong>{formatCompactNumber(snapshot.today.total)}</strong>
        <span>· {formatCurrency(snapshot.apiEquivalentCostUsd)}</span>
        {delta ? <em title="Against the whole of yesterday">{delta}</em> : null}
      </p>
      {/* There is room for one restart, and the newest is the one that explains the rows
          above it. */}
      {snapshot.recentResets.slice(0, 1).map((restart) => (
        <RestartLine key={restart.anchoredAt} restart={restart} />
      ))}
      {/* What today's tokens went to. A model name is the one thing here allowed to be cut
          short, because it is recognised from its front. */}
      {snapshot.models.slice(0, COMPACT_MODELS).map((model) => (
        <p
          className="quick-model"
          key={model.model}
          title={`${model.model} — ${formatNumber(model.tokens)} tokens today`}
        >
          <span>{model.model}</span>
          <em>{Math.round(model.percent)}%</em>
        </p>
      ))}
    </section>
  );
}

function ProviderColumn({ snapshot, providers }: ProviderColumnProps) {
  const { today: usage, dailyTotals, models } = snapshot;
  const delta = formatDelta(usage.total, dailyTotals.at(-2) ?? 0);
  const week = dailyTotals.reduce((sum, total) => sum + total, 0);
  const restarts = latestPerWindow(snapshot.recentResets);
  // Each window can come from a different read, and the oldest is what the column is as
  // current as.
  const readAt = Math.min(...snapshot.limits.map((limit) => limit.observedAt));
  return (
    <section className="quick-provider" aria-label={`${snapshot.displayName} status`}>
      <header className="quick-provider-header">
        <h2>
          <AccountDot provider={snapshot.provider} providers={providers} />
          {snapshot.displayName}
        </h2>
        <span style={{ color: statusColor(snapshot.compactStatus) }}>
          {snapshot.compactStatus.label}
        </span>
      </header>
      {snapshot.signInRequired ? (
        <p className="quick-provider-note">
          Signed out — sign in with the {snapshot.displayName} client again.
        </p>
      ) : (
        <QuotaSection
          compact
          provider={snapshot.provider}
          providerName={snapshot.displayName}
          limits={snapshot.limits}
          earnedResetCount={snapshot.earnedResetCount}
          earnedResetExpiresAt={snapshot.earnedResetExpiresAt}
          resets={snapshot.recentResets}
        />
      )}
      <section className="quick-usage" aria-label={`${snapshot.displayName} usage today`}>
        <div>
          <span>Today</span>
          <strong>{formatNumber(usage.total)}</strong>
          <small title="Against the whole of yesterday">
            {delta ? `tokens · ${delta} on yesterday` : "tokens"}
          </small>
        </div>
        <div>
          <span>7 days</span>
          <strong title={formatNumber(week)}>{formatCompactNumber(week)}</strong>
          <small>tokens</small>
        </div>
        <div>
          <span>API cost</span>
          <strong>{formatCurrency(snapshot.apiEquivalentCostUsd)}</strong>
          <small>estimated today</small>
        </div>
      </section>
      <WeekTrend snapshot={snapshot} labelled />
      {usage.total > 0 ? (
        <section className="quick-detail" aria-label={`${snapshot.displayName} models today`}>
          {models.slice(0, STANDARD_MODELS).map((model) => (
            <p className="quick-model" key={model.model}>
              <span title={model.model}>{model.model}</span>
              <span className="mini-track" aria-hidden="true">
                <i style={{ width: `${model.percent}%` }} />
              </span>
              <strong>{formatCompactNumber(model.tokens)}</strong>
              <em>{Math.round(model.percent)}%</em>
            </p>
          ))}
          <p className="quick-tokens">
            <span>
              Input <strong>{formatCompactNumber(usage.input)}</strong>
            </span>
            <span>
              Cache <strong>{formatCompactNumber(usage.cacheRead)}</strong>
            </span>
            <span>
              Output <strong>{formatCompactNumber(usage.output)}</strong>
            </span>
          </p>
        </section>
      ) : null}
      {snapshot.limits.length > 0 || restarts.length > 0 ? (
        <section className="quick-detail" aria-label={`${snapshot.displayName} quota readings`}>
          {restarts.map((restart) => (
            <RestartLine key={restart.windowDurationMins} restart={restart} />
          ))}
          {snapshot.limits.length > 0 ? (
            <p className="quick-read">
              <span>Quota read</span>
              <time dateTime={new Date(readAt * 1_000).toISOString()}>
                {formatShortMoment(readAt)}
              </time>
            </p>
          ) : null}
        </section>
      ) : null}
    </section>
  );
}

export function QuickPanel({ initialWorkspace }: { initialWorkspace: WorkspaceSnapshot }) {
  const { workspace, error, loaded } = useSnapshot(initialWorkspace);
  const { settings } = useAppSettings();
  // The core sizes the window from the same setting, so the density the layout is drawn at
  // and the width it is given agree. Until the settings arrive there is nothing to draw
  // either way, and standard is what the core opened the window at.
  const compact = settings?.quickPanelDensity === "compact";
  const [refreshing, setRefreshing] = useState(false);
  const [refreshError, setRefreshError] = useState<string | null>(null);
  const shell = useReportedHeight("set_quick_panel_height");
  const providers = quotaProviders(workspace.providers);

  const refresh = useCallback(async () => {
    logActivity("refresh pressed in the quick panel");
    setRefreshing(true);
    setRefreshError(null);
    try {
      await invoke("refresh_now");
    } catch (cause) {
      setRefreshError(errorMessage(cause));
    } finally {
      setRefreshing(false);
    }
  }, []);

  const failure = refreshError ?? error;
  return (
    <main className={`quick-panel-shell${compact ? " compact" : ""}`} ref={shell}>
      {/* Each column carries its own provider's status, so the header repeats no aggregate. */}
      <header className="quick-panel-header">
        <strong>QuotaStation</strong>
        <button
          type="button"
          aria-label="Refresh quota and usage"
          onClick={() => void refresh()}
          disabled={refreshing}
        >
          <RefreshCw aria-hidden="true" className={refreshing ? "spinning" : ""} />
        </button>
      </header>
      <div className={`quick-providers${providers.length <= 1 ? " single" : ""}`}>
        {providers.length > 0 ? (
          providers.map((snapshot) =>
            compact ? (
              <CompactProvider
                key={snapshot.provider}
                snapshot={snapshot}
                providers={workspace.providers}
              />
            ) : (
              <ProviderColumn
                key={snapshot.provider}
                snapshot={snapshot}
                providers={workspace.providers}
              />
            ),
          )
        ) : !loaded ? null : workspace.providers.length > 0 ? (
          <p className="quick-provider-note">No quota is tracked on this computer.</p>
        ) : (
          <ProviderSetup compact />
        )}
      </div>
      {/* The panel is where a held clock is most likely to be seen; the dashboard explains it
          and is where the new time is accepted. */}
      {workspace.clockHold ? (
        <p className="quick-freshness failed">
          The clock moved, so nothing is being recorded. Open the dashboard to settle it.
        </p>
      ) : null}
      {failure ? <p className="quick-freshness failed">{failure}</p> : null}
      <button
        type="button"
        className="dashboard-link"
        onClick={() =>
          void invoke("open_dashboard").catch((cause) => setRefreshError(errorMessage(cause)))
        }
      >
        Open dashboard <ArrowUpRight aria-hidden="true" />
      </button>
    </main>
  );
}
