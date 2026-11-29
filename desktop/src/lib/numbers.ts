/**
 * Number display for Pilot Stats, matching the website filters:
 * `isk` (compact, two decimals, with a unit), `floatformat` for DPS and
 * percents, and grouped whole numbers for damage and counts.
 */

export type IskUnit = "ISK" | "ISK/h";

const TIERS: readonly [number, string][] = [
  [1e12, "T"],
  [1e9, "B"],
  [1e6, "M"],
  [1e3, "K"],
];

function toNumber(value: unknown): number | null {
  if (typeof value === "number") {
    return Number.isFinite(value) ? value : null;
  }
  if (typeof value === "string") {
    const trimmed = value.trim();
    if (!trimmed) {
      return null;
    }
    const parsed = Number(trimmed);
    return Number.isFinite(parsed) ? parsed : null;
  }
  return null;
}

function grouped(value: number, digits: number): string {
  return value.toLocaleString("en-US", {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  });
}

/** Compact ISK. `21251070.2` → `21.25M ISK`. Missing values stay empty. */
export function formatIsk(value: unknown, unit: IskUnit = "ISK"): string {
  const amount = toNumber(value);
  if (amount === null) {
    return "";
  }
  const abs = Math.abs(amount);
  for (const [size, suffix] of TIERS) {
    if (abs >= size) {
      return `${(amount / size).toFixed(2)}${suffix} ${unit}`;
    }
  }
  return `${grouped(Math.round(amount), 0)} ${unit}`;
}

/** DPS and other rates: one decimal, grouped. `1234.56` → `1,234.6`. */
export function formatRate(value: unknown): string {
  const amount = toNumber(value);
  if (amount === null) {
    return "";
  }
  return grouped(amount, 1);
}

/** Percents: nearest whole number, no `%` sign. `33.6` → `34`. */
export function formatPercent(value: unknown): string {
  const amount = toNumber(value);
  if (amount === null) {
    return "";
  }
  return grouped(Math.round(amount), 0);
}

/** Damage, sessions, and other counts. `534541.4` → `534,541`. */
export function formatCount(value: unknown): string {
  const amount = toNumber(value);
  if (amount === null) {
    return "";
  }
  return grouped(Math.round(amount), 0);
}

/** One cell of the compare table, using the row `kind` from the API. */
export function formatCompareValue(kind: unknown, value: unknown): string {
  if (value === null || value === undefined || value === "") {
    return "—";
  }
  switch (kind) {
    case "isk":
      return formatIsk(value) || "—";
    case "rate":
      return formatRate(value) || "—";
    case "percent": {
      const percent = formatPercent(value);
      return percent ? `${percent}%` : "—";
    }
    case "number":
      return formatCount(value) || "—";
    default:
      return typeof value === "string" || typeof value === "number" ? String(value) : "—";
  }
}

const ISK_PER_HOUR = new Set(["isk_per_hour"]);
const ISK_TOTALS = new Set(["payout_isk", "isk_destroyed", "isk_lost"]);

/** Leaderboard sort cell. ISK columns use the compact filter; the rest are counts. */
export function formatLeaderboardValue(key: string, value: unknown): string {
  if (ISK_PER_HOUR.has(key)) {
    return formatIsk(value, "ISK/h");
  }
  if (ISK_TOTALS.has(key)) {
    return formatIsk(value);
  }
  return formatCount(value);
}
