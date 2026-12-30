import type { ProviderKey, ProviderSnapshot, SessionCost } from "./types";

/** A span of values a filter offers, from `min` up to but not including `max`. */
export interface Band {
  label: string;
  min: number;
  max: number;
}

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;

export const DURATION_BANDS: Band[] = [
  { label: "Under 10 min", min: 0, max: 10 * MINUTE },
  { label: "10 min – 1 h", min: 10 * MINUTE, max: HOUR },
  { label: "1 – 4 h", min: HOUR, max: 4 * HOUR },
  { label: "4 h and over", min: 4 * HOUR, max: Number.POSITIVE_INFINITY },
];

export const TOKEN_BANDS: Band[] = [
  { label: "Under 1M", min: 0, max: 1e6 },
  { label: "1M – 10M", min: 1e6, max: 1e7 },
  { label: "10M – 100M", min: 1e7, max: 1e8 },
  { label: "100M and over", min: 1e8, max: Number.POSITIVE_INFINITY },
];

export const COST_BANDS: Band[] = [
  { label: "Under $1", min: 0, max: 1 },
  { label: "$1 – $10", min: 1, max: 10 },
  { label: "$10 – $50", min: 10, max: 50 },
  { label: "$50 and over", min: 50, max: Number.POSITIVE_INFINITY },
];

/** What the list is narrowed to; an empty string or `null` leaves that question open. */
export interface SessionFilters {
  text: string;
  project: string;
  model: string;
  duration: Band | null;
  tokens: Band | null;
  cost: Band | null;
  /** Only the sessions the client priced too. */
  compared: boolean;
}

export const NO_FILTERS: SessionFilters = {
  text: "",
  project: "",
  model: "",
  duration: null,
  tokens: null,
  cost: null,
  compared: false,
};

export type SessionSort = "started" | "duration" | "tokens" | "cost";

const SORT_VALUES: Record<SessionSort, (session: SessionCost) => number> = {
  started: (session) => Date.parse(session.sessionStartedAt),
  duration: (session) => session.durationMs,
  tokens: (session) => session.usage.total,
  cost: (session) => session.computedCostUsd,
};

function within(band: Band | null, value: number): boolean {
  return band === null || (value >= band.min && value < band.max);
}

/** The sessions that pass every filter, the largest of the sorted figure first. */
export function selectSessions(
  sessions: SessionCost[],
  filters: SessionFilters,
  sort: SessionSort,
): SessionCost[] {
  const text = filters.text.trim().toLowerCase();
  const value = SORT_VALUES[sort];
  return sessions
    .filter(
      (session) =>
        (text === "" ||
          [session.title, session.project, session.sessionId].some((field) =>
            field?.toLowerCase().includes(text),
          )) &&
        (filters.project === "" || session.project === filters.project) &&
        (filters.model === "" || session.models.includes(filters.model)) &&
        within(filters.duration, session.durationMs) &&
        within(filters.tokens, session.usage.total) &&
        within(filters.cost, session.computedCostUsd) &&
        (!filters.compared || session.reportedCostUsd !== null),
    )
    .sort((left, right) => value(right) - value(left));
}

/**
 * The listed sessions added up. The two comparable costs cover only the sessions the client
 * priced as well: a total set against a client figure for some of it would measure which
 * sessions carry the record rather than how the two sides differ.
 */
export function sessionTotals(sessions: SessionCost[]) {
  const compared = sessions.filter((session) => session.reportedCostUsd !== null);
  const sum = (of: SessionCost[], value: (session: SessionCost) => number) =>
    of.reduce((total, session) => total + value(session), 0);
  return {
    tokens: sum(sessions, (session) => session.usage.total),
    costUsd: sum(sessions, (session) => session.computedCostUsd),
    compared: compared.length,
    comparedCostUsd: sum(compared, (session) => session.computedCostUsd),
    reportedCostUsd: sum(compared, (session) => session.reportedCostUsd ?? 0),
  };
}

/** What a session's provider is called beside the others, or nothing once it has left them. */
export function providerName(
  provider: ProviderKey,
  providers: ProviderSnapshot[],
): string | undefined {
  return providers.find((each) => each.provider === provider)?.displayName;
}

/** Enough of the client's identifier to recognise a session by. */
export function shortSessionId(session: SessionCost): string {
  return session.sessionId.slice(0, 8);
}

export function sessionName(session: SessionCost): string {
  return session.title ?? shortSessionId(session);
}
