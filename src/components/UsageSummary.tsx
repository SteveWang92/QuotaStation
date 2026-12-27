import { X } from "lucide-react";
import { useMemo, useState } from "react";
import { alignToBuckets, calendarDays, calendarHours, windowHours } from "../charts";
import { type DateRangeSelection, formatRangeDate } from "../dateRanges";
import {
  formatCompactCurrency,
  formatCompactNumber,
  formatCurrency,
  formatDelta,
  formatNumber,
  formatRevision,
  formatSeenOn,
} from "../format";
import { SERIES_LIMIT, SERIES_REST, SERIES_SLOTS, TOKEN_CATEGORIES } from "../series";
import type {
  DailyUsagePoint,
  DeviceDiagnostics,
  DeviceUsage,
  HistoryProvider,
  ModelUsage,
  ProviderSnapshot,
  QuotaHistorySnapshot,
  TokenUsage,
  UsageHoursSnapshot,
  UsageRangeSnapshot,
} from "../types";
import { dateOf } from "../zone";
import { HistoryControls } from "./HistoryControls";
import { type ChartMarker, type ChartSeries, TrendChart } from "./TrendChart";

/**
 * What a chart reads off one bucket. A day and an hour carry the same three figures, and
 * the charts never need to know which of the two they were handed.
 */
interface UsagePoint {
  usage: TokenUsage;
  apiEquivalentCostUsd: number | null;
  models: ModelUsage[];
}

interface UsageSummaryProps {
  snapshot: ProviderSnapshot;
  /** All enabled providers, so the history can be switched between them. */
  providers: ProviderSnapshot[];
  activeProvider: HistoryProvider;
  onSelectProvider: (provider: HistoryProvider) => void;
  activeDevice: string | null;
  onSelectDevice: (device: string | null) => void;
  /** Every device the database knows, which is what names one that contributed no tokens
      to the range currently on screen. */
  knownDevices: DeviceDiagnostics[];
  range: UsageRangeSnapshot;
  /** The same range hour by hour, when it is short enough to be read that way. */
  hours: UsageHoursSnapshot | null;
  /** The period immediately before this one, or none when every recorded day is selected. */
  previousRange: UsageRangeSnapshot | null;
  quotaHistory: QuotaHistorySnapshot | null;
  selection: DateRangeSelection;
  loading: boolean;
  error: string | null;
  onSelectRange: (range: DateRangeSelection) => void;
}

/**
 * Folds a model list down to the slots the palette has, with everything past them summed
 * into one "Other" entry. A generated fifth colour would be indistinguishable from one of
 * the four above it, so the tail is named instead of coloured.
 */
function namedModels(models: ModelUsage[]): string[] {
  return models.slice(0, SERIES_LIMIT).map((model) => model.model);
}

export function UsageSummary({
  snapshot,
  providers,
  activeProvider,
  onSelectProvider,
  activeDevice,
  onSelectDevice,
  knownDevices,
  range,
  hours,
  previousRange,
  quotaHistory,
  selection,
  loading,
  error,
  onSelectRange,
}: UsageSummaryProps) {
  // Opening a day narrows the breakdown cards to it; the charts and the totals above stay
  // on the whole range, so the day is always read against its own context.
  const [openDay, setOpenDay] = useState<string | null>(null);
  // The combined view belongs to no provider, so anything that describes one — its plan,
  // its pricing catalogue, its quota windows — is left off rather than borrowed from
  // whichever provider happens to be first.
  const combined = activeProvider === "all";

  // The split lists only the devices with tokens in this range, so a filtered device that
  // contributed nothing to it would take its own control off the screen and leave the
  // filter with no way back to All devices. It stays in the list at zero instead.
  const deviceOptions = useMemo<DeviceUsage[]>(() => {
    if (activeDevice === null || range.devices.some((d) => d.deviceId === activeDevice)) {
      return range.devices;
    }
    const known = knownDevices.find((device) => device.id === activeDevice);
    return [
      ...range.devices,
      {
        deviceId: activeDevice,
        displayName: known?.displayName ?? activeDevice,
        local: known?.local ?? false,
        tokens: 0,
        percent: 0,
      },
    ];
  }, [activeDevice, knownDevices, range.devices]);

  // A short range is read hour by hour: three columns describe three days without saying
  // anything about when the work in them happened. The core decides what it can answer
  // hourly, so an hourly reading arriving is what puts the charts in that resolution.
  const hourly = hours !== null;
  const days = useMemo(
    () => calendarDays(range.startDate, range.endDate),
    [range.startDate, range.endDate],
  );
  // A rolling window is bounded by its own two ends; a calendar range runs from midnight
  // to the hour in progress.
  const buckets = useMemo(() => {
    if (!hourly) return days;
    return selection.startHour !== undefined && selection.endHour !== undefined
      ? windowHours(selection.startHour, selection.endHour)
      : calendarHours(range.startDate, range.endDate);
  }, [hourly, selection.startHour, selection.endHour, range.startDate, range.endDate, days]);
  const aligned: Array<UsagePoint | undefined> = useMemo(
    () =>
      hours === null
        ? alignToBuckets(range.days, buckets, (point) => point.date)
        : alignToBuckets(hours.hours, buckets, (point) => point.hourStart),
    [hours, range.days, buckets],
  );
  const resolution = hourly ? "hour" : "day";
  // Opening a bucket only means something where the breakdown below is keyed the same way,
  // which is by day. An hourly chart therefore reads rather than selects.
  const daySelection = hourly ? {} : { selectedBucket: openDay, onSelectBucket: setOpenDay };

  const openPoint: DailyUsagePoint | null =
    openDay === null ? null : (range.days.find((day) => day.date === openDay) ?? null);
  const usage = openPoint?.usage ?? range.usage;
  const models = openPoint?.models ?? range.models;
  const cost = openPoint ? openPoint.apiEquivalentCostUsd : range.apiEquivalentCostUsd;

  const activeDayAverage =
    range.days.length === 0 ? 0 : Math.round(range.usage.total / range.days.length);
  const previousActiveAverage =
    previousRange === null || previousRange.days.length === 0
      ? 0
      : Math.round(previousRange.usage.total / previousRange.days.length);
  const displayDays = [...range.days].reverse();

  const tokenSeries: ChartSeries[] = TOKEN_CATEGORIES.map((category) => ({
    key: category.key,
    label: category.label,
    color: category.color,
    values: aligned.map((point) => (point ? point.usage[category.key] : 0)),
  }));

  const costSeries: ChartSeries[] = [
    {
      key: "cost",
      label: "API-equivalent cost",
      color: SERIES_SLOTS[0],
      values: aligned.map((point) => point?.apiEquivalentCostUsd ?? 0),
    },
  ];

  const chartModels = namedModels(range.models);
  const modelSeries: ChartSeries[] = chartModels.map((model, index) => ({
    key: model,
    label: model,
    color: SERIES_SLOTS[index],
    values: aligned.map(
      (point) => point?.models.find((entry) => entry.model === model)?.tokens ?? 0,
    ),
  }));
  if (range.models.length > chartModels.length) {
    modelSeries.push({
      key: "other-models",
      label: `Other (${range.models.length - chartModels.length})`,
      color: SERIES_REST,
      values: aligned.map((point) =>
        (point?.models ?? [])
          .filter((entry) => !chartModels.includes(entry.model))
          .reduce((sum, entry) => sum + entry.tokens, 0),
      ),
    });
  }

  const quotaSeries: ChartSeries[] = (quotaHistory?.windows ?? []).map((window, index) => ({
    key: window.kind,
    label: window.label,
    color: SERIES_SLOTS[index],
    values: days.map(
      (day) => window.points.find((point) => point.date === day)?.peakUsedPercent ?? null,
    ),
  }));
  const quotaMarkers: ChartMarker[] = (quotaHistory?.resets ?? []).map((reset) => ({
    id: `${reset.windowKind}-${reset.anchoredAt}`,
    bucket: dateOf(reset.anchoredAt * 1_000),
    label: [`${reset.windowLabel} restarted (${reset.classification})`, formatSeenOn(reset)]
      .filter(Boolean)
      .join(" · "),
    tone: reset.classification === "unplanned" ? "warning" : "muted",
  }));

  return (
    <section
      className="history-section"
      aria-label={`${combined ? "Combined" : snapshot.displayName} usage history`}
    >
      <HistoryControls
        kicker="Usage history"
        providers={providers}
        activeProvider={activeProvider}
        onSelectProvider={(provider) => {
          setOpenDay(null);
          onSelectProvider(provider);
        }}
        selection={selection}
        onSelectRange={(next) => {
          setOpenDay(null);
          onSelectRange(next);
        }}
        loading={loading}
        error={error}
      >
        {deviceOptions.length > 1 ? (
          <label className="device-filter">
            <span>Device</span>
            <select
              value={activeDevice ?? ""}
              disabled={loading}
              onChange={(event) => {
                setOpenDay(null);
                onSelectDevice(event.target.value === "" ? null : event.target.value);
              }}
            >
              <option value="">All devices</option>
              {deviceOptions.map((device) => (
                <option key={device.deviceId} value={device.deviceId}>
                  {device.local ? "This machine" : device.displayName}
                </option>
              ))}
            </select>
          </label>
        ) : null}
      </HistoryControls>

      <div className="history-content">
        {/* The model count is not a fourth headline figure: the model mix card below both
            counts them and says what they were. Bounded ranges compare each figure with
            the period before them; All has no history before its first recorded day. */}
        <div className="summary-strip">
          <StatTile
            label="Total tokens"
            value={formatNumber(range.usage.total)}
            delta={previousRange && formatDelta(range.usage.total, previousRange.usage.total)}
          />
          <StatTile
            label="API-equivalent cost"
            value={formatCurrency(range.apiEquivalentCostUsd)}
            delta={
              previousRange &&
              formatDelta(range.apiEquivalentCostUsd ?? 0, previousRange.apiEquivalentCostUsd ?? 0)
            }
          />
          <StatTile
            label="Active-day average"
            value={formatNumber(activeDayAverage)}
            delta={previousRange && formatDelta(activeDayAverage, previousActiveAverage)}
          />
        </div>

        {/* One day is not a trend: a single column would be a bar chart of one, and the
            figures above and the breakdown below already say everything it could. An
            hourly range is never in that position — a day is twenty-four buckets. */}
        {buckets.length < 2 ? (
          <p className="chart-hint">
            Charts compare one period against another. Choose a longer range to see them.
          </p>
        ) : null}
        <div className="chart-grid" hidden={buckets.length < 2}>
          <TrendChart
            title={hourly ? "Hourly tokens" : "Daily tokens"}
            subtitle={
              hourly
                ? "Stacked by category · one column per hour"
                : "Stacked by category · select a day to open it below"
            }
            buckets={buckets}
            resolution={resolution}
            series={tokenSeries}
            mode="stacked"
            formatValue={formatNumber}
            formatTick={formatCompactNumber}
            {...daySelection}
            emptyCopy="No usage recorded in this date range."
            loading={loading}
          />
          <TrendChart
            title="Cost trend"
            subtitle={`Estimated API-equivalent cost per ${resolution}`}
            buckets={buckets}
            resolution={resolution}
            series={costSeries}
            mode="line"
            formatValue={(value) => formatCurrency(value)}
            formatTick={formatCompactCurrency}
            emptyCopy="No cost recorded in this date range."
            loading={loading}
          />
          <TrendChart
            title="Model trend"
            subtitle={`${range.models.length} models · by tokens per ${resolution}`}
            buckets={buckets}
            resolution={resolution}
            series={modelSeries}
            mode="stacked"
            formatValue={formatNumber}
            formatTick={formatCompactNumber}
            {...daySelection}
            emptyCopy="No model usage recorded in this date range."
            loading={loading}
          />
          {/* Quota is measured once a poll rather than once a request, and a day is
              summarised by its peak, so this chart stays on the daily axis whatever
              resolution the usage beside it is read at. */}
          {quotaSeries.length > 0 ? (
            <TrendChart
              title="Quota history"
              subtitle="Highest share of each window used that day"
              buckets={days}
              resolution="day"
              series={quotaSeries}
              mode="line"
              maxValue={100}
              formatValue={(value) => `${value.toFixed(1)}%`}
              formatTick={(value) => `${value}%`}
              markers={quotaMarkers}
              emptyCopy="No quota readings were recorded in this date range."
              loading={loading}
            />
          ) : null}
        </div>

        {openPoint ? (
          <div className="day-drilldown">
            <span>
              Showing <strong>{formatRangeDate(openPoint.date)}</strong> —{" "}
              {formatNumber(openPoint.usage.total)} tokens across {openPoint.models.length} model
              {openPoint.models.length === 1 ? "" : "s"}
            </span>
            <button type="button" onClick={() => setOpenDay(null)}>
              <X aria-hidden="true" /> Back to the range
            </button>
          </div>
        ) : null}

        <div className={`history-grid${range.devices.length > 1 ? " multi-device" : ""}`}>
          <article className="history-card breakdown-card">
            <div className="card-heading">
              <div>
                <h3>Daily breakdown</h3>
                <span>Newest first · {range.days.length} active days</span>
              </div>
              <span>Tokens and estimated API cost</span>
            </div>
            {range.days.length === 0 ? (
              <p className="empty-copy">No usage recorded in this date range.</p>
            ) : (
              <div className="daily-table" role="table" aria-label="Daily token and cost breakdown">
                <div className="daily-table-row daily-table-header" role="row">
                  <span role="columnheader">Date</span>
                  <span role="columnheader">Total tokens</span>
                  <span role="columnheader">Cached input</span>
                  <span role="columnheader">Output</span>
                  <span role="columnheader">API cost</span>
                </div>
                {displayDays.map((day) => (
                  <div
                    className={`daily-table-row${day.date === openDay ? " open" : ""}`}
                    role="row"
                    key={day.date}
                    tabIndex={0}
                    onClick={() => setOpenDay(day.date === openDay ? null : day.date)}
                    onKeyDown={(event) => {
                      if (event.key !== "Enter" && event.key !== " ") return;
                      event.preventDefault();
                      setOpenDay(day.date === openDay ? null : day.date);
                    }}
                  >
                    <strong role="cell">{formatRangeDate(day.date)}</strong>
                    <span role="cell">{formatNumber(day.usage.total)}</span>
                    <span role="cell">{formatNumber(day.usage.cacheRead)}</span>
                    <span role="cell">{formatNumber(day.usage.output)}</span>
                    <span role="cell">{formatCurrency(day.apiEquivalentCostUsd)}</span>
                  </div>
                ))}
              </div>
            )}
          </article>

          <article className="history-card model-card">
            <div className="card-heading">
              <div>
                <h3>Model mix</h3>
                <span>{models.length} models · by total tokens</span>
              </div>
              {openPoint ? <span>{formatRangeDate(openPoint.date)}</span> : null}
            </div>
            <div className="model-list">
              {models.length === 0 ? (
                <p className="empty-copy">No model usage recorded.</p>
              ) : (
                models.slice(0, 6).map((model) => (
                  <div className="model-row" key={model.model}>
                    <span title={model.model}>{model.model}</span>
                    <span>{model.percent.toFixed(1)}%</span>
                    <div className="mini-track">
                      <i style={{ width: `${model.percent}%` }} />
                    </div>
                  </div>
                ))
              )}
            </div>
          </article>

          {range.devices.length > 1 ? (
            <article className="history-card device-card">
              <div className="card-heading">
                <div>
                  <h3>Devices</h3>
                  <span>{range.devices.length} devices · by total tokens</span>
                </div>
              </div>
              <div className="device-list">
                {range.devices.map((device) => (
                  <div className="device-row" key={device.deviceId}>
                    <span title={device.displayName}>
                      {device.displayName}
                      {device.local ? <small>This machine</small> : null}
                    </span>
                    <strong>{formatNumber(device.tokens)}</strong>
                    <span>{device.percent.toFixed(1)}%</span>
                    <div className="device-track">
                      <i style={{ width: `${device.percent}%` }} />
                    </div>
                  </div>
                ))}
              </div>
            </article>
          ) : null}

          <article className="history-card token-card">
            <div className="card-heading">
              <div>
                <h3>Token breakdown</h3>
                <span>
                  {combined
                    ? `${providers.length} providers combined`
                    : `Catalog ${formatRevision(snapshot.pricingCatalogRevision)}`}
                </span>
              </div>
              <span>
                {openPoint
                  ? formatCompactCurrency(cost ?? 0)
                  : combined
                    ? null
                    : (snapshot.planType ?? "Unknown plan")}
              </span>
            </div>
            <div className="token-list">
              {TOKEN_CATEGORIES.map((category) => (
                <div className="token-row" key={category.key}>
                  <i className="token-dot" style={{ background: category.color }} />
                  <span>{category.label}</span>
                  <strong>{formatNumber(usage[category.key])}</strong>
                  <span>
                    {usage.total === 0
                      ? "0.0"
                      : ((usage[category.key] / usage.total) * 100).toFixed(1)}
                    %
                  </span>
                </div>
              ))}
            </div>
          </article>
        </div>
      </div>
    </section>
  );
}

/** A headline figure with how it moved against the period before it. */
function StatTile({
  label,
  value,
  delta,
}: {
  label: string;
  value: string;
  delta: string | null | undefined;
}) {
  return (
    <div>
      <span>{label}</span>
      <strong>{value}</strong>
      {/* Neither direction is good or bad here — more usage is not a failure and less is
          not a win — so the change is stated rather than coloured. */}
      {delta ? <em className="delta">{delta} vs previous period</em> : null}
    </div>
  );
}
