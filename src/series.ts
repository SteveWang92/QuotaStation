import type { TokenUsage } from "./types";

/**
 * The chart palette, as roles rather than colours.
 *
 * The slots are assigned in a fixed order and never cycled: a series keeps its colour when
 * the range changes and other series come and go, so a reader who learned that output is
 * orange is not misled by the next range. The hexes themselves live in `styles.css`, once
 * per theme: each set was chosen against its own chart surface and checked for colour-vision
 * separation as a set, because the four that read on a near-black surface are all far too
 * pale on a white one. Anything past the fourth slot folds into `SERIES_REST` rather than
 * inventing a fifth hue that nobody could tell from the ones already on screen.
 */
export const SERIES_SLOTS = [
  "var(--series-1)",
  "var(--series-2)",
  "var(--series-3)",
  "var(--series-4)",
] as const;

/**
 * The four token categories, in the order they are stacked and listed. The order is also
 * the colour order, so a category keeps one colour on the chart, in the tooltip and in every
 * breakdown.
 */
export const TOKEN_CATEGORIES: Array<{ key: keyof TokenUsage; label: string; color: string }> = [
  { key: "input", label: "Input", color: SERIES_SLOTS[0] },
  { key: "output", label: "Output", color: SERIES_SLOTS[1] },
  { key: "cacheRead", label: "Cached input", color: SERIES_SLOTS[2] },
  { key: "reasoning", label: "Reasoning", color: SERIES_SLOTS[3] },
];

/** The de-emphasis grey the folded tail of a long list is drawn in. */
export const SERIES_REST = "var(--series-rest)";

/** How many named series a chart shows before the rest become "Other". */
export const SERIES_LIMIT = SERIES_SLOTS.length;
