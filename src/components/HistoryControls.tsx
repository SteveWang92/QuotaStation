import { CalendarDays } from "lucide-react";
import { type ReactNode, useState } from "react";
import {
  createCustomRange,
  createPresetRange,
  customRangeTooLong,
  type DateRangeSelection,
  MAX_CUSTOM_RANGE_DAYS,
  type RangePreset,
  todayString,
} from "../dateRanges";
import type { HistoryProvider, ProviderSnapshot } from "../types";
import { AccountDot } from "./AccountDot";

const PRESETS: Array<{ value: Exclude<RangePreset, "custom">; label: string }> = [
  { value: "today", label: "Today" },
  // A rolling window is a different question from a calendar day: at nine in the morning
  // "today" is nine hours and this is a full day of work, most of it yesterday's.
  { value: "24h", label: "24h" },
  { value: "3d", label: "3d" },
  { value: "7d", label: "7d" },
  { value: "30d", label: "30d" },
  { value: "all", label: "All" },
];

interface HistoryControlsProps {
  kicker: string;
  providers: ProviderSnapshot[];
  activeProvider: HistoryProvider;
  onSelectProvider: (provider: HistoryProvider) => void;
  selection: DateRangeSelection;
  onSelectRange: (range: DateRangeSelection) => void;
  loading: boolean;
  error: string | null;
  /** Filters only one of the tabs has. */
  children?: ReactNode;
}

/**
 * Which slice of the history is on screen. Overview and Sessions read one range for one
 * choice of provider, so they share these controls and a change on one tab holds on the other.
 */
export function HistoryControls({
  kicker,
  providers,
  activeProvider,
  onSelectProvider,
  selection,
  onSelectRange,
  loading,
  error,
  children,
}: HistoryControlsProps) {
  const [showCustom, setShowCustom] = useState(false);
  const [customStart, setCustomStart] = useState(selection.startDate);
  const [customEnd, setCustomEnd] = useState(selection.endDate);
  const customTooLong = customRangeTooLong(customStart, customEnd);
  const customInvalid = !customStart || !customEnd || customStart > customEnd || customTooLong;

  function applyPreset(preset: Exclude<RangePreset, "custom">) {
    setShowCustom(false);
    onSelectRange(createPresetRange(preset));
  }

  function applyCustom() {
    onSelectRange(createCustomRange(customStart, customEnd));
    setShowCustom(false);
  }

  function toggleCustom() {
    if (!showCustom) {
      setCustomStart(selection.startDate);
      setCustomEnd(selection.endDate);
    }
    setShowCustom((current) => !current);
  }

  return (
    <>
      <div className="history-heading">
        <div>
          <span className="section-kicker">{kicker}</span>
          <h2>{selection.label}</h2>
        </div>
        <div className="history-filters">
          {providers.length > 1 ? (
            <div className="provider-tabs" role="tablist" aria-label="Provider">
              {/* Everything counted together comes first, because it is the whole and each
                  provider below it is one part of that total. */}
              {[
                { key: "all" as const, name: "All" },
                ...providers.map((provider) => ({
                  key: provider.provider,
                  name: provider.displayName,
                })),
              ].map(({ key, name }) => (
                <button
                  type="button"
                  key={key}
                  role="tab"
                  aria-selected={key === activeProvider}
                  className={key === activeProvider ? "active" : ""}
                  onClick={() => onSelectProvider(key)}
                >
                  {key === "all" ? null : <AccountDot provider={key} providers={providers} />}
                  {name}
                </button>
              ))}
            </div>
          ) : null}
          {children}
        </div>
        <div className="range-control" role="group" aria-label="Date range">
          {PRESETS.map((preset) => (
            <button
              type="button"
              key={preset.value}
              className={selection.preset === preset.value ? "active" : ""}
              onClick={() => applyPreset(preset.value)}
              disabled={loading}
              aria-pressed={selection.preset === preset.value}
            >
              {preset.label}
            </button>
          ))}
          <button
            type="button"
            className={selection.preset === "custom" || showCustom ? "active" : ""}
            onClick={toggleCustom}
            disabled={loading}
            aria-expanded={showCustom}
          >
            <CalendarDays aria-hidden="true" /> Custom
          </button>
        </div>
      </div>

      {showCustom ? (
        <div className="custom-range-panel">
          <label>
            From
            <input
              type="date"
              value={customStart}
              max={customEnd || todayString()}
              onChange={(event) => setCustomStart(event.target.value)}
            />
          </label>
          <label>
            To
            <input
              type="date"
              value={customEnd}
              min={customStart}
              max={todayString()}
              onChange={(event) => setCustomEnd(event.target.value)}
            />
          </label>
          {customTooLong ? (
            <span className="custom-range-error">
              Choose no more than {MAX_CUSTOM_RANGE_DAYS} days.
            </span>
          ) : null}
          <button type="button" onClick={applyCustom} disabled={customInvalid || loading}>
            Apply range
          </button>
        </div>
      ) : null}

      {error ? <p className="range-error">Unable to load this range: {error}</p> : null}
    </>
  );
}
