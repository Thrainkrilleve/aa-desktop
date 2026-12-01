/** Overview helpers. Sparklines stay hidden unless the payload has a real series. */

export function numberSeries(value: unknown): number[] | null {
  if (!Array.isArray(value) || value.length < 2) {
    return null;
  }
  const numbers = value.map((item) => (typeof item === "number" ? item : Number(item)));
  if (numbers.some((item) => !Number.isFinite(item))) {
    return null;
  }
  return numbers;
}

export function sparkline(widget: Record<string, unknown> | null, keys: string[]): number[] | null {
  if (!widget) {
    return null;
  }
  for (const key of keys) {
    const series = numberSeries(widget[key]);
    if (series) {
      return series;
    }
  }
  return null;
}

export function alertSummary(detail: string): string {
  return detail
    .replace(/\[[^\]]*\]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function sparkPoints(values: number[], width = 72, height = 22): string {
  const min = Math.min(...values);
  const max = Math.max(...values);
  const span = max - min || 1;
  return values
    .map((value, index) => {
      const x = (index / (values.length - 1)) * width;
      const y = height - ((value - min) / span) * (height - 2) - 1;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
}
