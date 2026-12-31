import { bandGeometry } from "../charts";
import { formatAxisDate, formatCompactNumber } from "../format";
import type { ProviderSnapshot } from "../types";
import { addDays, today } from "../zone";

/** The coordinate space the sparkline is drawn in; the element scales it to the column. */
const TREND_WIDTH = 100;
const TREND_HEIGHT = 20;

/**
 * A week of tokens as one row of columns, one per day and today at the right.
 *
 * The days are scaled against the busiest of the seven rather than against an axis: there is
 * no room for one here, and what a week is read for is its shape, which no axis changes. The
 * figures behind it are in the tooltip, or written over each column where `labelled`.
 */
export function WeekTrend({
  snapshot,
  labelled,
}: {
  snapshot: ProviderSnapshot;
  labelled?: boolean;
}) {
  const totals = snapshot.dailyTotals;
  const peak = Math.max(0, ...totals);
  // A week with nothing in it is a row of noughts, which says less than the line of usage
  // below it already does.
  if (peak === 0) return null;
  const { barWidth, left } = bandGeometry(TREND_WIDTH, totals.length, TREND_WIDTH);
  const last = today();
  const dayOf = (index: number) => formatAxisDate(addDays(last, index - (totals.length - 1)));
  const chart = (
    <svg
      className="week-trend"
      viewBox={`0 0 ${TREND_WIDTH} ${TREND_HEIGHT}`}
      preserveAspectRatio="none"
      role="img"
      aria-label={`${snapshot.displayName} tokens over the last seven days`}
    >
      <title>
        {totals.map((total, index) => `${dayOf(index)} ${formatCompactNumber(total)}`).join(" · ")}
      </title>
      {totals.map((total, index) => {
        // A day that was used at all keeps a visible sliver, so a quiet day and an unused
        // one are told apart rather than both reading as a gap.
        const height = total === 0 ? 0 : Math.max(1, (total / peak) * TREND_HEIGHT);
        return (
          <rect
            key={dayOf(index)}
            x={left(index)}
            y={TREND_HEIGHT - height}
            width={barWidth}
            height={height}
          />
        );
      })}
    </svg>
  );
  if (!labelled) return chart;
  return (
    <div className="quick-week">
      <div aria-hidden="true">
        {totals.map((total, index) => (
          <span key={dayOf(index)}>{total === 0 ? "–" : formatCompactNumber(total)}</span>
        ))}
      </div>
      {chart}
      <div aria-hidden="true">
        {totals.map((_, index) => (
          <span key={dayOf(index)}>{dayOf(index)}</span>
        ))}
      </div>
    </div>
  );
}
