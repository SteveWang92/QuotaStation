import { invoke } from "@tauri-apps/api/core";
import { useRef } from "react";
import { useAppSettings } from "../appSettings";
import { ringArc } from "../charts";
import {
  formatCompactCountdown,
  formatCompactCurrency,
  formatCompactNumber,
  formatResetTimestamp,
  formatWindowBadge,
} from "../format";
import { quotaColor } from "../theme";
import type { LimitWindow, ProviderSnapshot, WorkspaceSnapshot } from "../types";
import { useReportedHeight } from "../useReportedHeight";
import { useSnapshot } from "../useSnapshot";
import { quotaProviders } from "../workspace";
import { AccountDot } from "./AccountDot";
import { PACE } from "./QuotaGlanceRow";
import { WeekTrend } from "./WeekTrend";

/** The coordinate space the rings are drawn in; the stylesheet sizes the element. */
const RING_BOX = 88;
const RING_WIDTH = 7;
/** From the longest window outside to the shortest inside. */
const RING_RADII = [40, 30];

/** How far the pointer travels with the button down before a press becomes a move. */
const DRAG_THRESHOLD = 4;

function byDuration(limits: LimitWindow[]): LimitWindow[] {
  const minutes = (limit: LimitWindow) => limit.windowDurationMins ?? Number.POSITIVE_INFINITY;
  return [...limits].sort((a, b) => minutes(a) - minutes(b));
}

/** The quota windows as concentric rings around the shortest one's percentage. */
function QuotaRings({ windows }: { windows: LimitWindow[] }) {
  // An empty ring stands in for a provider with nothing to read.
  const rings: Array<LimitWindow | null> = windows.length > 0 ? [...windows].reverse() : [null];
  const shortest = windows[0]?.usedPercent ?? null;
  return (
    <div className="desk-rings" aria-hidden="true">
      <svg viewBox={`0 0 ${RING_BOX} ${RING_BOX}`} role="presentation">
        {rings.map((limit, index) => {
          const { circumference, filled } = ringArc(limit?.usedPercent ?? null, RING_RADII[index]);
          const circle = {
            cx: RING_BOX / 2,
            cy: RING_BOX / 2,
            r: RING_RADII[index],
            strokeWidth: RING_WIDTH,
          };
          return (
            <g key={limit?.kind ?? "empty"}>
              <circle className="desk-ring-track" {...circle} />
              {/* A round cap draws a dot even on a dash of no length. */}
              {limit !== null && filled > 0 ? (
                <circle
                  className="desk-ring"
                  {...circle}
                  stroke={quotaColor(limit)}
                  strokeDasharray={`${filled} ${circumference}`}
                />
              ) : null}
            </g>
          );
        })}
      </svg>
      <strong>
        {shortest === null ? (
          "—"
        ) : (
          <>
            {Math.round(shortest)}
            <small>%</small>
          </>
        )}
      </strong>
    </div>
  );
}

function WindowRow({ limit }: { limit: LimitWindow }) {
  const pace = PACE[limit.pace];
  return (
    <div className="desk-window" title={`${limit.label} — ${formatResetTimestamp(limit.resetsAt)}`}>
      <span>{formatWindowBadge(limit.windowDurationMins, limit.label)}</span>
      <strong>
        {limit.usedPercent === null ? "—" : `${Math.round(limit.usedPercent)}%`}
        {pace ? (
          <em role="img" aria-label={pace.label}>
            {pace.marker}
          </em>
        ) : null}
      </strong>
      <span>{formatCompactCountdown(limit.resetsAt)}</span>
    </div>
  );
}

function ProviderCard({
  snapshot,
  providers,
  usage,
}: {
  snapshot: ProviderSnapshot;
  /** Every provider in the workspace, which decides what tells this one apart. */
  providers: ProviderSnapshot[];
  /** Whether the week and today's figures have room. */
  usage: boolean;
}) {
  // The core keeps a signed-out provider's last reading, which is no longer true.
  const windows = snapshot.signInRequired ? [] : byDuration(snapshot.limits);
  const cost = snapshot.apiEquivalentCostUsd;
  return (
    <section
      className={`desk-card${snapshot.freshness === "stale" ? " stale" : ""}`}
      aria-label={`${snapshot.displayName} quota`}
    >
      <QuotaRings windows={windows} />
      <div className="desk-reading">
        <h2>
          <AccountDot provider={snapshot.provider} providers={providers} />
          {snapshot.displayName}
        </h2>
        {windows.length > 0 ? (
          <div className="desk-windows">
            {windows.map((limit) => (
              <WindowRow key={limit.kind} limit={limit} />
            ))}
          </div>
        ) : (
          <p>{snapshot.signInRequired ? "Signed out" : "No quota reading yet"}</p>
        )}
        {usage && snapshot.dailyTotals.some((total) => total > 0) ? (
          <div className="desk-usage">
            <WeekTrend snapshot={snapshot} />
            <span title="Today's tokens and estimated API cost">
              <strong>{formatCompactNumber(snapshot.today.total)}</strong>
              {cost === null ? null : ` · ${formatCompactCurrency(cost)}`}
            </span>
          </div>
        ) : null}
      </div>
    </section>
  );
}

/** The quota as cards on the desktop, one per provider. */
export function DesktopWidget({ initialWorkspace }: { initialWorkspace: WorkspaceSnapshot }) {
  const { workspace, loaded } = useSnapshot(initialWorkspace);
  const { settings } = useAppSettings();
  const shell = useReportedHeight("set_desktop_widget_height");
  const pressedAt = useRef<{ x: number; y: number } | null>(null);
  const providers = quotaProviders(workspace.providers);
  const small = settings?.desktopWidgetSize === "small";

  return (
    <main
      className={`desk-shell${small ? " small" : ""}`}
      ref={shell}
      style={{ "--desk-opacity": settings?.desktopWidgetOpacity } as React.CSSProperties}
      // The browser's own menu offers nothing that belongs on a desktop.
      onContextMenu={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        pressedAt.current = event.button === 0 ? { x: event.clientX, y: event.clientY } : null;
      }}
      // Windows' move loop swallows what follows it, the second click of a double click
      // included, so it starts only once the pointer has really moved.
      onPointerMove={(event) => {
        const start = pressedAt.current;
        if (start === null || (event.buttons & 1) === 0) return;
        if (Math.hypot(event.clientX - start.x, event.clientY - start.y) <= DRAG_THRESHOLD) return;
        pressedAt.current = null;
        void invoke("drag_desktop_widget").catch(() => {});
      }}
      onDoubleClick={() => void invoke("open_dashboard").catch(() => {})}
    >
      {settings === null || !loaded ? null : (
        <>
          {providers.map((snapshot) => (
            <ProviderCard
              key={snapshot.provider}
              snapshot={snapshot}
              providers={workspace.providers}
              usage={!small}
            />
          ))}
          {providers.length === 0 ? (
            <p className="desk-card desk-note">No quota is tracked on this computer</p>
          ) : null}
          {workspace.clockHold ? (
            <p className="desk-card desk-note">Clock moved — recording paused</p>
          ) : null}
        </>
      )}
    </main>
  );
}
