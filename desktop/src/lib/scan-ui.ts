export type ScanEntry = {
  id: number;
  kind: "dscan" | "local";
  title: string;
  summary: string;
};

export function nextScanId(entries: ScanEntry[]): number {
  return entries.reduce((max, entry) => Math.max(max, entry.id), 0) + 1;
}

export function pushScan(entries: ScanEntry[], entry: ScanEntry, limit = 6): ScanEntry[] {
  return [entry, ...entries].slice(0, limit);
}
