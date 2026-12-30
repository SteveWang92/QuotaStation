import { type ReactNode, useState } from "react";
import { formatRangeDate } from "../dateRanges";
import {
  formatCurrency,
  formatDayAndTime,
  formatDelta,
  formatDuration,
  formatNumber,
} from "../format";
import {
  type Band,
  COST_BANDS,
  DURATION_BANDS,
  NO_FILTERS,
  providerName,
  type SessionFilters,
  type SessionSort,
  selectSessions,
  sessionName,
  sessionTotals,
  shortSessionId,
  TOKEN_BANDS,
} from "../sessions";
import type { ProviderSnapshot, SessionCost } from "../types";
import type { UsageRangeState } from "../useUsageRange";
import { AccountDot, severalAccounts } from "./AccountDot";
import { SessionView } from "./SessionView";

/**
 * How far apart the two figures have to be before the row says so. Under it the catalog
 * and the vendor's own accounting agree as closely as two estimates of the same work ever
 * do, and marking every row would say nothing about the one that has drifted.
 */
const WIDE_GAP_PERCENT = 10;

interface SessionsPageProps {
  usage: UsageRangeState;
  /** The providers on display, whose names tell two Claude accounts' sessions apart. */
  providers: ProviderSnapshot[];
  /** The range and provider controls, which stay above the list and give way to a session. */
  controls: ReactNode;
}

/**
 * Every session in the range, narrowed and sorted here because the whole range is already
 * in hand, and one of them opened in full.
 *
 * Neither cost is a bill: a subscription charges nothing per token, so the pair says
 * whether this machine's pricing catalog still tracks what the provider's own client
 * charged the same session to.
 */
export function SessionsPage({ usage, providers, controls }: SessionsPageProps) {
  const [filters, setFilters] = useState<SessionFilters>(NO_FILTERS);
  const [sort, setSort] = useState<SessionSort>("started");
  const [open, setOpen] = useState<SessionCost | null>(null);
  const { sessions, range, selection, loading } = usage;

  if (open !== null) {
    // A session still running grows while it is open, so the newest reading of it is shown.
    // Two accounts can hold the same session, when one's folder began as a copy of the other's.
    const current =
      sessions.find(
        (session) => session.provider === open.provider && session.sessionId === open.sessionId,
      ) ?? open;
    return (
      <SessionView
        key={`${open.provider}-${open.sessionId}`}
        session={current}
        providers={providers}
        onClose={() => setOpen(null)}
      />
    );
  }

  const narrow = (patch: Partial<SessionFilters>) =>
    setFilters((current) => ({ ...current, ...patch }));
  const shown = selectSessions(sessions, filters, sort);
  const totals = sessionTotals(shown);
  const narrowed = Object.entries(filters).some(
    ([name, value]) => value !== NO_FILTERS[name as keyof SessionFilters],
  );
  // The chosen value stays offered when a new range has no session with it, or its own
  // control could not say what the empty list is narrowed to.
  const offered = (values: Array<string | null>, chosen: string) =>
    [...new Set([...values, chosen])].filter((value): value is string => !!value).sort();
  const sortable = (key: SessionSort, label: string) => (
    <span role="columnheader" aria-sort={sort === key ? "descending" : "none"}>
      <button
        type="button"
        className={sort === key ? "active" : ""}
        onClick={() => setSort(key)}
        title={`Sort by ${label.toLowerCase()}`}
      >
        {label}
        {sort === key ? " ↓" : ""}
      </button>
    </span>
  );

  return (
    <section className="history-section" aria-label="Sessions">
      {controls}
      <article className="history-card session-card">
        <div className="session-filters">
          <input
            type="search"
            placeholder="Search name, project or ID"
            aria-label="Search sessions"
            value={filters.text}
            onChange={(event) => narrow({ text: event.target.value })}
          />
          <ValueFilter
            label="Any project"
            values={offered(
              sessions.map((session) => session.project),
              filters.project,
            )}
            value={filters.project}
            onChange={(project) => narrow({ project })}
          />
          <ValueFilter
            label="Any model"
            values={offered(
              sessions.flatMap((session) => session.models),
              filters.model,
            )}
            value={filters.model}
            onChange={(model) => narrow({ model })}
          />
          <BandFilter
            label="Any duration"
            bands={DURATION_BANDS}
            value={filters.duration}
            onChange={(duration) => narrow({ duration })}
          />
          <BandFilter
            label="Any tokens"
            bands={TOKEN_BANDS}
            value={filters.tokens}
            onChange={(tokens) => narrow({ tokens })}
          />
          <BandFilter
            label="Any cost"
            bands={COST_BANDS}
            value={filters.cost}
            onChange={(cost) => narrow({ cost })}
          />
          <label>
            <input
              type="checkbox"
              checked={filters.compared}
              onChange={(event) => narrow({ compared: event.target.checked })}
            />
            Priced by the client
          </label>
          {narrowed ? (
            <button type="button" onClick={() => setFilters(NO_FILTERS)}>
              Clear
            </button>
          ) : null}
        </div>

        {/* A session is placed by the moment it started, so a rolling range answers for the
            whole days it touches. Saying which keeps "24h" from looking like it gained one. */}
        {selection.startHour === undefined ? null : (
          <p className="session-note">
            Sessions started from {formatRangeDate(range.startDate)} to{" "}
            {formatRangeDate(range.endDate)}, in whole days.
          </p>
        )}

        <div className="summary-strip">
          <div>
            <span>Sessions</span>
            <strong>
              {formatNumber(shown.length)}
              {narrowed ? <small> of {formatNumber(sessions.length)}</small> : null}
            </strong>
          </div>
          <div>
            <span>Tokens</span>
            <strong>{formatNumber(totals.tokens)}</strong>
          </div>
          <div>
            <span>API-equivalent cost</span>
            <strong>{formatCurrency(totals.costUsd)}</strong>
            {totals.compared > 0 ? (
              <em className="delta">
                {formatDelta(totals.comparedCostUsd, totals.reportedCostUsd) ?? "—"} against the
                client's own figure for {totals.compared}
              </em>
            ) : null}
          </div>
        </div>

        {shown.length === 0 ? (
          <p className="empty-copy">
            {sessions.length > 0
              ? "No session in this range matches these filters."
              : "No sessions in this range. A session is listed once QuotaStation has read its log."}
          </p>
        ) : (
          <div
            className={`session-table${loading ? " loading" : ""}`}
            role="table"
            aria-label="Sessions"
          >
            <div className="session-table-row session-table-header" role="row">
              <span role="columnheader">Session</span>
              {sortable("started", "Started")}
              {sortable("duration", "Ran for")}
              <span role="columnheader">Models</span>
              {sortable("tokens", "Tokens")}
              {sortable("cost", "Cost")}
              <span role="columnheader">Client</span>
              <span role="columnheader">Gap</span>
              <span role="columnheader">Lines</span>
            </div>
            {shown.map((session) => (
              <SessionRow
                key={`${session.provider}-${session.sessionId}`}
                session={session}
                providers={providers}
                onOpen={() => setOpen(session)}
              />
            ))}
          </div>
        )}
      </article>
    </section>
  );
}

function ValueFilter({
  label,
  values,
  value,
  onChange,
}: {
  label: string;
  values: string[];
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <select aria-label={label} value={value} onChange={(event) => onChange(event.target.value)}>
      <option value="">{label}</option>
      {values.map((each) => (
        <option key={each} value={each}>
          {each}
        </option>
      ))}
    </select>
  );
}

function BandFilter({
  label,
  bands,
  value,
  onChange,
}: {
  label: string;
  bands: Band[];
  value: Band | null;
  onChange: (band: Band | null) => void;
}) {
  return (
    <ValueFilter
      label={label}
      values={bands.map((band) => band.label)}
      value={value?.label ?? ""}
      onChange={(chosen) => onChange(bands.find((band) => band.label === chosen) ?? null)}
    />
  );
}

function SessionRow({
  session,
  providers,
  onOpen,
}: {
  session: SessionCost;
  providers: ProviderSnapshot[];
  onOpen: () => void;
}) {
  const reported = session.reportedCostUsd;
  const gap = reported === null ? null : formatDelta(session.computedCostUsd, reported);
  const wide =
    reported !== null &&
    gap !== null &&
    Math.abs(((session.computedCostUsd - reported) / reported) * 100) >= WIDE_GAP_PERCENT;
  const [first, ...rest] = session.models;

  return (
    <div
      className="session-table-row"
      role="row"
      tabIndex={0}
      onClick={onOpen}
      onKeyDown={(event) => {
        if (event.key !== "Enter" && event.key !== " ") return;
        event.preventDefault();
        onOpen();
      }}
    >
      <div role="cell" title={sessionName(session)}>
        <strong>{sessionName(session)}</strong>
        <small>
          <AccountDot provider={session.provider} providers={providers} />
          {[
            severalAccounts(providers) ? providerName(session.provider, providers) : null,
            session.project,
            session.title === null ? null : shortSessionId(session),
          ]
            .filter(Boolean)
            .join(" · ")}
        </small>
      </div>
      <span role="cell">{formatDayAndTime(session.sessionStartedAt)}</span>
      <span role="cell">{formatDuration(session.durationMs)}</span>
      <span role="cell" title={session.models.join(", ")}>
        {first ?? "—"}
        {rest.length > 0 ? ` +${rest.length}` : ""}
      </span>
      <span role="cell">{formatNumber(session.usage.total)}</span>
      <span role="cell">{formatCurrency(session.computedCostUsd)}</span>
      {/* A client that priced nothing is not a nought: the column stays empty rather than
          claiming the session was free. */}
      <span role="cell">{reported === null ? "—" : formatCurrency(reported)}</span>
      {/* Neither direction is better than the other — both figures are estimates of the
          same work — so only the width of the gap is marked, and only once it is wide
          enough to mean the catalog has drifted from what the client charges. */}
      <span role="cell" className={wide ? "session-gap-wide" : ""}>
        {gap ?? "—"}
      </span>
      <span role="cell">
        {session.linesAdded === null || session.linesRemoved === null
          ? "—"
          : `+${formatNumber(session.linesAdded)} −${formatNumber(session.linesRemoved)}`}
      </span>
    </div>
  );
}
