/** A list key that stays unique when the value repeats. */
export function eachKey(value: unknown, index: number): string {
  const text = value === null || value === undefined ? "" : String(value);
  return `${index}:${text}`;
}

/** Ticker rows can share a second, a system, and a detail. The id plus the index cannot. */
export function tickerKey(row: { id?: number | null }, index: number): string {
  return eachKey(row.id, index);
}
