import { invoke } from "@tauri-apps/api/core";
import { ArrowLeft } from "lucide-react";
import { type ReactNode, useEffect, useState } from "react";
import { errorMessage } from "../errors";
import {
  formatCurrency,
  formatDayAndTime,
  formatDelta,
  formatDuration,
  formatNumber,
} from "../format";
import { TOKEN_CATEGORIES } from "../series";
import { providerName, sessionName } from "../sessions";
import type {
  ProviderSnapshot,
  SessionCost,
  SessionEntry,
  SessionLog,
  SessionTurn,
} from "../types";
import { AccountDot, isClaude } from "./AccountDot";

/** Turns read at a time. A long session holds hundreds, each with hundreds of steps. */
const TURNS_PER_PAGE = 20;

/**
 * One session: what it used, and what was said and done in it. The usage is stored and
 * always there; the conversation is read from the client's own log each time and is gone
 * once the client deletes that.
 */
export function SessionView({
  session,
  providers,
  onClose,
}: {
  session: SessionCost;
  providers: ProviderSnapshot[];
  onClose: () => void;
}) {
  const [start, setStart] = useState(0);
  // `undefined` until the first answer; `null` when the client no longer has the log.
  const [log, setLog] = useState<SessionLog | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const { provider, sessionId } = session;
  const tokens = session.usage.total;

  // The log is read again whenever the session has used more, so one still running keeps up.
  useEffect(() => {
    let current = true;
    invoke<SessionLog | null>("get_session_log", {
      provider,
      sessionId,
      start,
      count: TURNS_PER_PAGE,
    })
      .then((next) => {
        if (!current) return;
        setLog(next);
        setError(null);
      })
      .catch((cause) => {
        if (current) setError(errorMessage(cause));
      });
    return () => {
      current = false;
    };
  }, [provider, sessionId, start, tokens]);

  const reported = session.reportedCostUsd;
  const gap = reported === null ? null : formatDelta(session.computedCostUsd, reported);
  const timing = log?.timing;
  const costNotes = [
    gap === null ? null : `${gap} against the client`,
    reported !== null && !session.independent ? "same source as the client's" : null,
    session.reportedComplete === false ? "the client could not price every model" : null,
  ].filter(Boolean);

  return (
    <section className="history-section session-view" aria-label={sessionName(session)}>
      <header className="session-view-heading">
        <button type="button" onClick={onClose}>
          <ArrowLeft aria-hidden="true" /> Sessions
        </button>
        <div>
          <h2>{sessionName(session)}</h2>
          <span>
            <AccountDot provider={provider} providers={providers} />
            {[
              providerName(provider, providers),
              session.project,
              formatDayAndTime(session.sessionStartedAt),
              sessionId,
            ]
              .filter(Boolean)
              .join(" · ")}
          </span>
        </div>
      </header>

      <div className="summary-strip session-figures">
        <Figure label="Tokens" value={formatNumber(session.usage.total)} />
        <Figure
          label="API-equivalent cost"
          value={formatCurrency(session.computedCostUsd)}
          note={costNotes.join(" · ")}
        />
        <Figure
          label="Ran for"
          value={formatDuration(session.durationMs)}
          note={
            session.apiDurationMs === null
              ? null
              : `${formatDuration(session.apiDurationMs)} waiting on the provider`
          }
        />
        <Figure
          label="Lines changed"
          value={
            session.linesAdded === null || session.linesRemoved === null
              ? "—"
              : `+${formatNumber(session.linesAdded)} −${formatNumber(session.linesRemoved)}`
          }
        />
        <Figure
          label="Output speed"
          value={timing?.tokensPerSecond ? `≈${Math.round(timing.tokensPerSecond)} tok/s` : "—"}
          note={timing?.tokensPerSecond ? "median reply, estimated" : null}
        />
        <Figure
          label="First token"
          value={timing?.firstTokenMs ? `≈${(timing.firstTokenMs / 1_000).toFixed(1)}s` : "—"}
          note={
            timing?.firstTokenMs
              ? isClaude(provider)
                ? "median reply, estimated"
                : "median turn"
              : null
          }
        />
      </div>

      <div className="history-grid">
        <article className="history-card">
          <div className="card-heading">
            <h3>Tokens</h3>
          </div>
          <div className="token-list">
            {TOKEN_CATEGORIES.map((category) => (
              <div className="token-row" key={category.key}>
                <i className="token-dot" style={{ background: category.color }} />
                <span>{category.label}</span>
                <strong>{formatNumber(session.usage[category.key])}</strong>
                <span>{share(session.usage[category.key], session.usage.total)}</span>
              </div>
            ))}
          </div>
        </article>
        <article className="history-card">
          <div className="card-heading">
            <h3>Models</h3>
          </div>
          <div className="token-list">
            {session.modelCosts.length === 0 ? (
              <p className="empty-copy">
                {session.models.join(", ") || "No model recorded."} The cost of each was not
                recorded.
              </p>
            ) : (
              [...session.modelCosts]
                .sort((left, right) => right.cost_usd - left.cost_usd)
                .map((model) => (
                  <div className="session-model-row" key={model.model}>
                    <span title={model.model}>{model.model}</span>
                    <strong>{formatNumber(model.tokens)}</strong>
                    <strong>{formatCurrency(model.cost_usd)}</strong>
                  </div>
                ))
            )}
          </div>
        </article>
      </div>

      <article className="history-card session-conversation">
        <div className="card-heading">
          <div>
            <h3>Conversation</h3>
            <span>Read from the client's log on this computer and never stored.</span>
          </div>
          {log && log.totalTurns > TURNS_PER_PAGE ? (
            <nav className="session-pager" aria-label="Turns">
              <button
                type="button"
                disabled={start === 0}
                onClick={() => setStart(start - TURNS_PER_PAGE)}
              >
                Earlier
              </button>
              <span>
                {start + 1}–{Math.min(start + TURNS_PER_PAGE, log.totalTurns)} of {log.totalTurns}{" "}
                turns
              </span>
              <button
                type="button"
                disabled={start + TURNS_PER_PAGE >= log.totalTurns}
                onClick={() => setStart(start + TURNS_PER_PAGE)}
              >
                Later
              </button>
            </nav>
          ) : null}
        </div>
        {error ? <p className="range-error">Unable to read this session: {error}</p> : null}
        {log === undefined && error === null ? (
          <p className="empty-copy">Reading the log…</p>
        ) : null}
        {log === null ? (
          <p className="empty-copy">
            The client has deleted this session's log, so only its usage is left.
          </p>
        ) : null}
        {log?.turns.map((turn) => (
          <Turn key={turn.index} turn={turn} session={session} />
        ))}
      </article>
    </section>
  );
}

function share(value: number, total: number): string {
  return `${total === 0 ? "0.0" : ((value / total) * 100).toFixed(1)}%`;
}

function Figure({ label, value, note }: { label: string; value: string; note?: string | null }) {
  return (
    <div>
      <span>{label}</span>
      <strong>{value}</strong>
      {note ? <em className="delta">{note}</em> : null}
    </div>
  );
}

/**
 * A turn as what was said, with the work between folded into one line per stretch: a turn
 * can hold hundreds of tool calls between two sentences.
 */
function Turn({ turn, session }: { turn: SessionTurn; session: SessionCost }) {
  const parts: Array<SessionEntry | SessionEntry[]> = [];
  for (const entry of turn.entries) {
    const last = parts.at(-1);
    if (entry.kind === "prompt" || entry.kind === "reply") parts.push(entry);
    else if (Array.isArray(last)) last.push(entry);
    else parts.push([entry]);
  }
  return (
    <section className="session-turn">
      {turn.startedAt ? (
        <time dateTime={turn.startedAt}>{formatDayAndTime(turn.startedAt)}</time>
      ) : null}
      {parts.map((part) =>
        Array.isArray(part) ? (
          <Steps key={part[0].id} entries={part} session={session} />
        ) : (
          <div key={part.id} className={`session-message ${part.kind}`}>
            <EntryText entry={part} session={session} />
          </div>
        ),
      )}
    </section>
  );
}

function Steps({ entries, session }: { entries: SessionEntry[]; session: SessionCost }) {
  const failed = entries.filter((entry) => entry.failed).length;
  return (
    <Fold
      className="session-steps"
      summary={
        <>
          Steps · {entries.length}
          {failed > 0 ? <em> {failed} failed</em> : null}
        </>
      }
    >
      {entries.map((entry) => (
        <Fold
          key={entry.id}
          className={entry.failed ? "session-step failed" : "session-step"}
          summary={
            <>
              <strong>{entry.name ?? (entry.kind === "thinking" ? "Thinking" : "Note")}</strong>
              <span>{entry.summary ?? (entry.kind === "tool" ? "" : entry.text)}</span>
            </>
          }
        >
          <EntryText entry={entry} session={session} />
        </Fold>
      ))}
    </Fold>
  );
}

/** A folded section whose contents are drawn only once it is opened. */
function Fold({
  className,
  summary,
  children,
}: {
  className: string;
  summary: ReactNode;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(false);
  return (
    <details className={className} onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary>{summary}</summary>
      {open ? children : null}
    </details>
  );
}

/** An entry's text and output, with the rest of a long one fetched when it is asked for. */
function EntryText({ entry, session }: { entry: SessionEntry; session: SessionCost }) {
  const [whole, setWhole] = useState<SessionEntry | null>(null);
  const [error, setError] = useState<string | null>(null);
  const shown = whole ?? entry;

  async function showAll() {
    try {
      const { provider, sessionId } = session;
      setWhole(await invoke("get_session_entry", { provider, sessionId, id: entry.id }));
      setError(null);
    } catch (cause) {
      setError(errorMessage(cause));
    }
  }

  return (
    <>
      {shown.text ? <pre>{shown.text}</pre> : null}
      {shown.output ? <pre className="session-output">{shown.output}</pre> : null}
      {shown.clipped ? (
        <button type="button" className="session-more" onClick={() => void showAll()}>
          Show all of it
        </button>
      ) : null}
      {error ? <p className="range-error">{error}</p> : null}
    </>
  );
}
