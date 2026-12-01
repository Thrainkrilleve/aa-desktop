export type Trouble = {
  id: number;
  title: string;
  detail: string;
  logId: number | null;
};

type Listener = (item: Trouble | null) => void;

let current: Trouble | null = null;
let seq = 0;
const listeners = new Set<Listener>();
let openLog: (logId: number | null) => void = () => {};

export function reportError(title: string, detail: string, logId: number | null = null): void {
  current = { id: ++seq, title, detail, logId };
  for (const listener of listeners) {
    listener(current);
  }
}

export function dismissTrouble(): void {
  current = null;
  for (const listener of listeners) {
    listener(current);
  }
}

export function subscribeTrouble(listener: Listener): () => void {
  listeners.add(listener);
  listener(current);
  return () => listeners.delete(listener);
}

export function onViewDetails(handler: (logId: number | null) => void): void {
  openLog = handler;
}

export function viewDetails(logId: number | null): void {
  openLog(logId);
  dismissTrouble();
}
