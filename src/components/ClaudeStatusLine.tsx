import { invoke } from "@tauri-apps/api/core";
import { type ReactNode, useCallback, useEffect, useState } from "react";
import { saveAppSettings, useAppSettings } from "../appSettings";
import { errorMessage } from "../errors";
import { formatResetTimestamp } from "../format";
import type { ClaudeStatusLineStatus, ProviderSnapshot } from "../types";
import { StatusLineLayoutEditor } from "./StatusLineLayoutEditor";

/** An account by the name the display tells it apart by, or the plain one where it is alone. */
function accountLabel(account: ProviderSnapshot): string {
  return account.displayName === "Claude Code" ? "Claude" : account.displayName;
}

/**
 * The status line of every Claude account on this machine: each is installed on its own, and
 * all of them draw the one layout.
 */
export function ClaudeStatusLine({ accounts }: { accounts: ProviderSnapshot[] }) {
  const { settings } = useAppSettings();
  const [installed, setInstalled] = useState<Record<string, boolean>>({});
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);

  const report = useCallback((provider: string, value: boolean) => {
    setInstalled((current) => ({ ...current, [provider]: value }));
  }, []);

  const change = useCallback(async (patch: Parameters<typeof saveAppSettings>[0]) => {
    setSaving(true);
    setError(null);
    try {
      await saveAppSettings(patch);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setSaving(false);
    }
  }, []);

  const layout =
    settings && accounts.some((account) => installed[account.provider]) ? (
      <>
        {error ? <p className="provider-consent-error">{error}</p> : null}
        <StatusLineLayoutEditor settings={settings} disabled={saving} onChange={change} />
      </>
    ) : null;

  return (
    <>
      {accounts.map((account) => (
        <StatusLineSource key={account.provider} account={account} onInstalled={report}>
          {accounts.length === 1 ? layout : null}
        </StatusLineSource>
      ))}
      {accounts.length > 1 && layout ? (
        <section className="provider-consent" aria-label="Claude Code status line layout">
          <div className="provider-consent-body">
            <h2>Status line layout</h2>
            <p>Every account draws the same line, with its own quota before the others'.</p>
            {layout}
          </div>
        </section>
      ) : null}
    </>
  );
}

/**
 * Registering QuotaStation as Claude Code's status line is the only way to see the
 * seven-day window without presenting a credential to Anthropic, and it costs nothing: no
 * token, no network, no rate limit shared with Claude Code's own usage display.
 *
 * It does change a setting in Claude Code's own configuration, which is someone else's
 * file, so it is never installed without being asked for — and the asking happens in the
 * confirmation below rather than in a paragraph nobody finishes reading.
 */
function StatusLineSource({
  account,
  onInstalled,
  children,
}: {
  account: ProviderSnapshot;
  onInstalled: (provider: string, installed: boolean) => void;
  /** The layout, where it belongs to this account alone. */
  children: ReactNode;
}) {
  const { provider } = account;
  const name = accountLabel(account);
  const [status, setStatus] = useState<ClaudeStatusLineStatus | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);

  useEffect(() => {
    void invoke<ClaudeStatusLineStatus>("get_claude_status_line", { provider }).then(setStatus);
  }, [provider]);

  const installed = status?.installed;
  useEffect(() => {
    if (installed !== undefined) onInstalled(provider, installed);
  }, [provider, installed, onInstalled]);

  const setInstalled = useCallback(
    async (wanted: boolean) => {
      setBusy(true);
      setError(null);
      try {
        setStatus(
          await invoke<ClaudeStatusLineStatus>("set_claude_status_line", {
            provider,
            installed: wanted,
          }),
        );
        setConfirming(false);
      } catch (cause) {
        setError(errorMessage(cause));
      } finally {
        setBusy(false);
      }
    },
    [provider],
  );

  if (!status) return null;

  return (
    <section className="provider-consent" aria-label={`${name} status line quota source`}>
      <div className="provider-consent-body">
        <h2>Read {name} quota from Claude Code</h2>
        {status.installed ? (
          <p>
            Installed.{" "}
            {status.lastReadingAt === null
              ? "No reading has arrived yet — the first comes with the next Claude Code turn in a terminal."
              : `Last reading ${formatResetTimestamp(status.lastReadingAt)}.`}
          </p>
        ) : (
          <p>
            Claude Code reports its five-hour and seven-day windows only to its status line.
            Installing this reads them, and shows every provider's quota back inside Claude Code.
          </p>
        )}
        {/* Claude Code renders a status line in a terminal and nowhere else, so a
            desktop-hosted session never runs this command however it is configured.
            Without saying so, a correct installation looks like a broken one. */}
        {status.installed && status.desktopOnlySessions ? (
          <p className="provider-consent-note">
            The Claude Code sessions running now are hosted by the desktop application, which
            renders no status line. Run <code>claude</code> in a terminal to bring the percentages
            up to date.
          </p>
        ) : null}
        {status.hasForeignCommand ? (
          <p className="provider-consent-error">
            Claude Code already runs its own status line, which QuotaStation will not replace.
            Remove it in Claude Code's settings first.
          </p>
        ) : null}
        {error ? <p className="provider-consent-error">{error}</p> : null}
        {children}
      </div>
      <button
        type="button"
        onClick={() => (status.installed ? void setInstalled(false) : setConfirming(true))}
        disabled={busy || (!status.installed && status.hasForeignCommand)}
      >
        {status.installed ? "Remove status line" : "Install status line"}
      </button>
      {confirming ? (
        <ConfirmInstall
          busy={busy}
          onCancel={() => setConfirming(false)}
          onConfirm={() => void setInstalled(true)}
        />
      ) : null}
    </section>
  );
}

/**
 * Claude Code's own completion notice reaches a handful of terminals, none of them the
 * ordinary Windows ones, so a long turn finishes in silence and is found by going back to
 * look. Claude Code will however run a command when the agent stops, which is enough.
 */
export function ClaudeFinishedNotifications({ account }: { account: ProviderSnapshot }) {
  const { provider, displayName } = account;
  const [installed, setInstalled] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    void invoke<boolean>("get_claude_notifications", { provider }).then(setInstalled);
  }, [provider]);

  const change = useCallback(
    async (wanted: boolean) => {
      setBusy(true);
      setInstalled(wanted);
      setError(null);
      try {
        setInstalled(
          await invoke<boolean>("set_claude_notifications", { provider, installed: wanted }),
        );
      } catch (cause) {
        setError(errorMessage(cause));
        setInstalled(!wanted);
      } finally {
        setBusy(false);
      }
    },
    [provider],
  );

  if (installed === null) return null;

  return (
    <section className="provider-consent" aria-label={`${displayName} completion notifications`}>
      <div className="provider-consent-body">
        <h2>Notify me when {displayName} finishes</h2>
        <p>
          A desktop notification when a turn ends, so a long one can be left running. This adds a{" "}
          <code>Stop</code> hook to Claude Code's settings and leaves every other hook alone. No
          prompt or response content is read or stored. Only the project directory name and Claude
          Code session title are kept locally so the notification can identify the turn.
        </p>
        {error ? <p className="provider-consent-error">{error}</p> : null}
      </div>
      <button type="button" onClick={() => void change(!installed)} disabled={busy}>
        {installed ? "Turn off notifications" : "Turn on notifications"}
      </button>
    </section>
  );
}

/**
 * What installing actually does, at the moment it is being decided, rather than as a
 * permanent wall of text on the card.
 */
function ConfirmInstall({
  busy,
  onCancel,
  onConfirm,
}: {
  busy: boolean;
  onCancel: () => void;
  onConfirm: () => void;
}) {
  return (
    <div className="confirm-overlay" onMouseDown={onCancel}>
      <div
        className="confirm-dialog"
        role="alertdialog"
        aria-modal="true"
        aria-label="Install the Claude Code status line"
        onMouseDown={(event) => event.stopPropagation()}
      >
        <h3>Install the Claude Code status line?</h3>
        <p>
          QuotaStation will add a <code>statusLine</code> command to Claude Code's own
          <code> settings.json</code>, leaving every other setting untouched. A status line
          belonging to something else is never replaced.
        </p>
        <p>
          No credential is read and nothing leaves this machine. Claude Code hands the command its
          five-hour and seven-day windows, and the command prints every provider's quota back into
          Claude Code.
        </p>
        <p>
          Only terminal sessions render a status line — the desktop application draws its own
          interface — so readings arrive while <code>claude</code> runs in a terminal, and between
          those the windows stay as last reported. Removing it here undoes all of it.
        </p>
        <div className="confirm-actions">
          <button type="button" onClick={onCancel} disabled={busy}>
            Cancel
          </button>
          <button type="button" className="confirm-primary" onClick={onConfirm} disabled={busy}>
            Install
          </button>
        </div>
      </div>
    </div>
  );
}
