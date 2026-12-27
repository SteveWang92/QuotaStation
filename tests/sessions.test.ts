import { describe, expect, it } from "vitest";
import {
  COST_BANDS,
  NO_FILTERS,
  selectSessions,
  sessionTotals,
  TOKEN_BANDS,
} from "../src/sessions";
import type { SessionCost } from "../src/types";

function session(sessionId: string, fields: Partial<SessionCost>): SessionCost {
  return {
    sessionId,
    provider: "claude",
    title: null,
    project: null,
    sessionStartedAt: "2026-12-27T10:00:00Z",
    durationMs: 60_000,
    computedCostUsd: 0.5,
    independent: true,
    reportedCostUsd: null,
    reportedComplete: null,
    apiDurationMs: null,
    linesAdded: null,
    linesRemoved: null,
    usage: { input: 0, cacheRead: 0, output: 0, reasoning: 0, total: 0 },
    models: [],
    modelCosts: [],
    ...fields,
  };
}

const usage = (total: number) => ({ input: total, cacheRead: 0, output: 0, reasoning: 0, total });

const SESSIONS = [
  session("small", { title: "Fix the Tooltip", models: ["opus"], usage: usage(900_000) }),
  session("large", {
    project: "QuotaStation",
    models: ["opus", "haiku"],
    usage: usage(1_000_000),
    computedCostUsd: 12,
    reportedCostUsd: 10,
  }),
];

describe("session list", () => {
  const ids = (filters: Partial<typeof NO_FILTERS>) =>
    selectSessions(SESSIONS, { ...NO_FILTERS, ...filters }, "tokens").map((s) => s.sessionId);

  it("narrows by every filter at once and puts the largest first", () => {
    expect(ids({})).toEqual(["large", "small"]);
    expect(ids({ text: "tooltip" })).toEqual(["small"]);
    expect(ids({ model: "opus", tokens: TOKEN_BANDS[1] })).toEqual(["large"]);
    expect(ids({ model: "haiku", cost: COST_BANDS[0] })).toEqual([]);
  });

  it("compares only the sessions the client priced too", () => {
    const totals = sessionTotals(SESSIONS);
    expect(totals.costUsd).toBe(12.5);
    expect([totals.comparedCostUsd, totals.reportedCostUsd]).toEqual([12, 10]);
  });
});
