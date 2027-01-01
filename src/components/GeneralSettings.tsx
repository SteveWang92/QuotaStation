import { invoke } from "@tauri-apps/api/core";
import { documentDir } from "@tauri-apps/api/path";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { saveAppSettings, useAppSettings } from "../appSettings";
import { errorMessage } from "../errors";
import type {
  AppSettings,
  DesktopWidgetSize,
  ProviderChoice,
  QuickPanelDensity,
  TaskbarDisplay,
  ThemePreference,
} from "../types";

/** Every zone the webview knows. The core checks a choice against its own zone database and
 * refuses a name it does not know, which the card then reports. */
const TIME_ZONES = Intl.supportedValuesOf("timeZone");

const DESKTOP_WIDGET_OPACITIES = [60, 70, 80, 90, 100];

/**
 * How the application sits on the machine: whether Windows starts it, whether it draws the
 * taskbar status, and the desktop shortcut.
 *
 * They live here rather than in the tray menu, where they could only be found by right
 * clicking an icon and a failure would have nowhere to be reported.
 */
export function GeneralSettings() {
  const { settings, error: settingsError, reload: reloadSettings } = useAppSettings();
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [shortcutCreated, setShortcutCreated] = useState(false);
  const [displays, setDisplays] = useState<TaskbarDisplay[]>([]);
  const [providers, setProviders] = useState<ProviderChoice[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [sharingError, setSharingError] = useState<string | null>(null);
  // The folder can be typed as well as browsed for, so it is edited locally and only saved
  // once the path has been checked — a folder that does not exist yet is an offer to create
  // it rather than a setting that quietly fails on every export afterwards.
  const [folderDraft, setFolderDraft] = useState<string | null>(null);
  const [missingFolder, setMissingFolder] = useState<string | null>(null);

  useEffect(() => {
    void invoke<boolean>("get_autostart").then(setAutostart);
    void invoke<TaskbarDisplay[]>("get_taskbar_displays").then(setDisplays);
    void invoke<ProviderChoice[]>("get_provider_choices").then(setProviders);
  }, []);

  const changeAutostart = useCallback(async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    try {
      setAutostart(await invoke<boolean>("set_autostart", { enabled }));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const renameAccount = useCallback(async (provider: string, name: string) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings((saved) => ({
        accountNames: { ...saved.accountNames, [provider]: name },
      }));
      // The core says what a cleared name goes back to.
      setProviders(await invoke<ProviderChoice[]>("get_provider_choices"));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  /**
   * Switching a provider's quota off stops QuotaStation starting its client to ask for a
   * percentage and takes the percentages off every surface, which is what makes a client
   * that cannot answer go quiet. Its usage history is untouched and keeps being collected
   * and shown.
   */
  const changeQuotaTracked = useCallback(async (provider: string, tracked: boolean) => {
    setBusy(true);
    setError(null);
    try {
      // Built from the saved list rather than the one this render read, so two switches
      // flipped in quick succession do not undo each other.
      await saveAppSettings((saved) => ({
        quotaDisabledProviders: tracked
          ? saved.quotaDisabledProviders.filter((disabled) => disabled !== provider)
          : [...saved.quotaDisabledProviders.filter((disabled) => disabled !== provider), provider],
      }));
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const changeTheme = useCallback(async (theme: ThemePreference) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings({ theme });
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const changeQuickPanelDensity = useCallback(async (density: QuickPanelDensity) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings({ quickPanelDensity: density });
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  /**
   * Every date and hour QuotaStation keys and shows follows this zone. A computer whose
   * Windows zone is wrong can be set right here without touching Windows.
   */
  const changeTimeZone = useCallback(async (zone: string) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings({ timeZone: zone === "" ? null : zone });
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  /**
   * A request QuotaStation would send of its own — an SNTP query to
   * time.windows.com carrying no user data — so it is off until chosen.
   */
  const changeClockCheck = useCallback(async (clockCheck: boolean) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings({ clockCheck });
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const changeTaskbarWidget = useCallback(async (enabled: boolean) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings({ taskbarWidgetEnabled: enabled });
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const changeTaskbarDisplay = useCallback(async (display: string) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings({ taskbarWidgetDisplay: display === "" ? null : display });
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const changeDesktopWidget = useCallback(async (patch: Partial<AppSettings>) => {
    setBusy(true);
    setError(null);
    try {
      await saveAppSettings(patch);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const changeSharing = useCallback(async (patch: Partial<AppSettings>) => {
    setBusy(true);
    setSharingError(null);
    try {
      await saveAppSettings(patch);
    } catch (cause) {
      setSharingError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const applySharedFolder = useCallback(async (folder: string) => {
    setFolderDraft(null);
    setMissingFolder(null);
    await saveAppSettings({ sharedUsageFolder: folder });
  }, []);

  const chooseSharedFolder = useCallback(async () => {
    setBusy(true);
    setSharingError(null);
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "Choose shared usage folder",
        defaultPath: settings?.sharedUsageFolder ?? (await documentDir()),
      });
      // The picker only returns folders that exist, so there is nothing to offer creating.
      if (selected !== null) await applySharedFolder(selected);
    } catch (cause) {
      setSharingError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, [settings?.sharedUsageFolder, applySharedFolder]);

  /** Applies a typed path, offering to create the folder when it is not there yet. */
  const submitSharedFolder = useCallback(async () => {
    const folder = (folderDraft ?? "").trim();
    setMissingFolder(null);
    if (folder === (settings?.sharedUsageFolder ?? "")) {
      setFolderDraft(null);
      return;
    }
    setBusy(true);
    setSharingError(null);
    try {
      if (await invoke<boolean>("shared_folder_exists", { path: folder })) {
        await applySharedFolder(folder);
      } else {
        setMissingFolder(folder);
      }
    } catch (cause) {
      setSharingError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, [folderDraft, settings?.sharedUsageFolder, applySharedFolder]);

  const createSharedFolder = useCallback(async () => {
    if (missingFolder === null) return;
    setBusy(true);
    setSharingError(null);
    try {
      await invoke("create_shared_folder", { path: missingFolder });
      await applySharedFolder(missingFolder);
    } catch (cause) {
      setSharingError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, [missingFolder, applySharedFolder]);

  const createShortcut = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      await invoke("create_desktop_shortcut");
      setShortcutCreated(true);
    } catch (cause) {
      setError(errorMessage(cause));
    } finally {
      setBusy(false);
    }
  }, []);

  const quotaDisabled = settings?.quotaDisabledProviders ?? [];
  const desktopWidgetOff = busy || !settings?.desktopWidgetEnabled;

  return (
    <>
      <section className="provider-consent" aria-label="Application settings">
        <div className="provider-consent-body">
          <h2>Application</h2>
          <p>
            Where QuotaStation shows up on this machine. Nothing here reads a provider, and only the
            clock check, when switched on, sends a request off this machine; the pricing update
            below sends one when pressed, or every day once switched on.
          </p>
          {settingsError ? (
            <p className="provider-consent-error">Settings: {settingsError}</p>
          ) : null}
          {settingsError ? (
            <button type="button" onClick={() => void reloadSettings()}>
              Retry settings
            </button>
          ) : null}
          {error ? <p className="provider-consent-error">{error}</p> : null}
          <div className="consent-options">
            <label>
              Theme
              <select
                value={settings?.theme ?? "dark"}
                disabled={busy || settings === null}
                onChange={(event) => void changeTheme(event.target.value as ThemePreference)}
              >
                <option value="system">Follow Windows</option>
                <option value="dark">Dark</option>
                <option value="light">Light</option>
              </select>
            </label>
            <label>
              Quick panel density
              <select
                value={settings?.quickPanelDensity ?? "standard"}
                disabled={busy || settings === null}
                onChange={(event) =>
                  void changeQuickPanelDensity(event.target.value as QuickPanelDensity)
                }
              >
                <option value="standard">Standard</option>
                <option value="compact">Compact</option>
              </select>
            </label>
            <label>
              Time zone
              <select
                value={settings?.timeZone ?? ""}
                disabled={busy || settings === null}
                onChange={(event) => void changeTimeZone(event.target.value)}
              >
                <option value="">Follow Windows ({settings?.systemTimeZone ?? "…"})</option>
                {TIME_ZONES.map((zone) => (
                  <option key={zone} value={zone}>
                    {zone}
                  </option>
                ))}
              </select>
            </label>
            <label>
              <input
                type="checkbox"
                checked={settings?.clockCheck ?? false}
                disabled={busy || settings === null}
                onChange={(event) => void changeClockCheck(event.target.checked)}
              />
              Check the clock against internet time
            </label>
            <label>
              <input
                type="checkbox"
                checked={autostart ?? false}
                disabled={busy || autostart === null}
                onChange={(event) => void changeAutostart(event.target.checked)}
              />
              Start with Windows
            </label>
            <label>
              <input
                type="checkbox"
                checked={settings?.taskbarWidgetEnabled ?? false}
                disabled={busy || settings === null}
                onChange={(event) => void changeTaskbarWidget(event.target.checked)}
              />
              Show the quota status in the taskbar
            </label>
            {/* One switch per provider whose client is here: off stops the quota being
                read and drawn, and leaves the usage history alone. */}
            {providers.map((choice) => (
              <label key={choice.provider}>
                <input
                  type="checkbox"
                  checked={!quotaDisabled.includes(choice.provider)}
                  disabled={busy || settings === null}
                  onChange={(event) =>
                    void changeQuotaTracked(choice.provider, event.target.checked)
                  }
                />
                Track {choice.displayName} quota
              </label>
            ))}
            {/* Offered only where there is a choice: one display makes the row pure noise. */}
            {displays.length > 1 ? (
              <label>
                Taskbar display
                <select
                  value={settings?.taskbarWidgetDisplay ?? ""}
                  disabled={busy || settings === null || !settings.taskbarWidgetEnabled}
                  onChange={(event) => void changeTaskbarDisplay(event.target.value)}
                >
                  <option value="">Follow the primary taskbar</option>
                  {displays.map((display) => (
                    <option key={display.id} value={display.id}>
                      {display.label}
                    </option>
                  ))}
                </select>
              </label>
            ) : null}
            <label>
              <input
                type="checkbox"
                checked={settings?.desktopWidgetEnabled ?? false}
                disabled={busy || settings === null}
                onChange={(event) =>
                  void changeDesktopWidget({ desktopWidgetEnabled: event.target.checked })
                }
              />
              Show the quota on the desktop
            </label>
            <label>
              <input
                type="checkbox"
                checked={settings?.desktopWidgetLocked ?? false}
                disabled={desktopWidgetOff}
                onChange={(event) =>
                  void changeDesktopWidget({ desktopWidgetLocked: event.target.checked })
                }
              />
              Lock the desktop widget in place
            </label>
            <label>
              Desktop widget size
              <select
                value={settings?.desktopWidgetSize ?? "medium"}
                disabled={desktopWidgetOff}
                onChange={(event) =>
                  void changeDesktopWidget({
                    desktopWidgetSize: event.target.value as DesktopWidgetSize,
                  })
                }
              >
                <option value="small">Small</option>
                <option value="medium">Medium</option>
              </select>
            </label>
            <label>
              Desktop widget opacity
              <select
                value={settings?.desktopWidgetOpacity ?? 80}
                disabled={desktopWidgetOff}
                onChange={(event) =>
                  void changeDesktopWidget({ desktopWidgetOpacity: Number(event.target.value) })
                }
              >
                {DESKTOP_WIDGET_OPACITIES.map((opacity) => (
                  <option key={opacity} value={opacity}>
                    {opacity}%
                  </option>
                ))}
              </select>
            </label>
          </div>
          {providers.some((choice) => choice.accountName !== null) ? (
            <div className="sharing-fields account-names">
              {providers.map((choice) =>
                choice.accountName === null ? null : (
                  <label key={choice.provider}>
                    {/* An account is its folder, so that is what says which one is named. */}
                    Name of the .{choice.provider.replace(":", "-")} account
                    <input
                      type="text"
                      key={choice.accountName}
                      defaultValue={choice.accountName}
                      disabled={busy || settings === null}
                      onBlur={(event) => {
                        const name = event.target.value.trim();
                        if (name !== choice.accountName) void renameAccount(choice.provider, name);
                      }}
                      onKeyDown={(event) => {
                        if (event.key === "Enter") event.currentTarget.blur();
                      }}
                    />
                  </label>
                ),
              )}
            </div>
          ) : null}
        </div>
        <button type="button" onClick={() => void createShortcut()} disabled={busy}>
          {shortcutCreated ? "Shortcut created" : "Create desktop shortcut"}
        </button>
      </section>
      <section className="provider-consent" aria-label="Shared usage folder settings">
        <div className="provider-consent-body">
          <h2>Shared usage folder</h2>
          <p>
            Exchange aggregate token and cost totals with your other QuotaStation devices. Leave the
            folder blank to keep usage on this machine only.
          </p>
          {sharingError ? <p className="provider-consent-error">{sharingError}</p> : null}
          <div className="sharing-fields">
            <label className="folder-picker-field">
              Folder path
              <span className="folder-picker">
                <input
                  type="text"
                  value={folderDraft ?? settings?.sharedUsageFolder ?? ""}
                  placeholder="Type a path, or browse for one"
                  disabled={settings === null}
                  onChange={(event) => setFolderDraft(event.target.value)}
                  onBlur={() => {
                    if (folderDraft !== null) void submitSharedFolder();
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") event.currentTarget.blur();
                    if (event.key === "Escape") {
                      setFolderDraft(null);
                      setMissingFolder(null);
                    }
                  }}
                />
                <button
                  type="button"
                  disabled={busy || settings === null}
                  onClick={() => void chooseSharedFolder()}
                >
                  Browse
                </button>
                {settings?.sharedUsageFolder ? (
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      setFolderDraft(null);
                      setMissingFolder(null);
                      void changeSharing({ sharedUsageFolder: null });
                    }}
                  >
                    Disable
                  </button>
                ) : null}
              </span>
              {/* Creating a folder writes outside QuotaStation's own data, so it is offered
                  rather than done: a typo would otherwise silently create the wrong one. */}
              {missingFolder === null ? null : (
                <span className="folder-missing">
                  That folder does not exist yet.
                  <button type="button" disabled={busy} onClick={() => void createSharedFolder()}>
                    Create it
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => {
                      setFolderDraft(null);
                      setMissingFolder(null);
                    }}
                  >
                    Cancel
                  </button>
                </span>
              )}
            </label>
            <label>
              This machine's display name
              <input
                type="text"
                key={settings?.deviceName ?? "device-unset"}
                defaultValue={settings?.deviceName ?? ""}
                disabled={busy || settings === null}
                onBlur={(event) => {
                  const deviceName = event.target.value.trim() || null;
                  if (deviceName !== settings?.deviceName) void changeSharing({ deviceName });
                }}
                onKeyDown={(event) => {
                  if (event.key === "Enter") event.currentTarget.blur();
                }}
              />
            </label>
          </div>
        </div>
      </section>
    </>
  );
}
