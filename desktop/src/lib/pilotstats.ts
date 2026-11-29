import { api, type PilotstatsReply, type RecentResult } from "./api";

export type PilotstatsReplyView = PilotstatsReply;

export function sessionIdFromPath(path: string | null): number | null {
  if (!path) {
    return null;
  }
  const match = /^\/pilotstats\/sessions?\/([1-9]\d{0,11})\/$/.exec(path);
  if (!match) {
    return null;
  }
  const id = Number(match[1]);
  return Number.isSafeInteger(id) ? id : null;
}

export function sessionIdOf(result: RecentResult): number | null {
  return sessionIdFromPath(result.sessionPath);
}

export function record(value: unknown): Record<string, unknown> | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return null;
  }
  return value as Record<string, unknown>;
}

export function text(value: unknown): string {
  if (typeof value === "string") {
    return value;
  }
  if (typeof value === "number" && Number.isFinite(value)) {
    return value.toLocaleString();
  }
  if (typeof value === "boolean") {
    return value ? "Yes" : "No";
  }
  return "";
}

export function characterName(value: unknown): string {
  const row = record(value);
  return row ? text(row.name) : "";
}

export function rows(value: unknown): Record<string, unknown>[] {
  if (!Array.isArray(value)) {
    return [];
  }
  return value.flatMap((item) => {
    const row = record(item);
    return row ? [row] : [];
  });
}

export async function loadCall(call: Parameters<typeof api.pilotstatsCall>[0]): Promise<PilotstatsReply> {
  try {
    return await api.pilotstatsCall(call);
  } catch (caught) {
    return {
      ok: false,
      status: 0,
      body: null,
      error: "unavailable",
      message: caught instanceof Error ? caught.message : "Pilot Stats did not answer.",
    };
  }
}
