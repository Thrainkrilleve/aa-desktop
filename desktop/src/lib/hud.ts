export type HudView = {
  alt: string;
  system: string;
  security: number;
  region: string;
  hostileJumps: number | null;
  hostileText: string;
  nextHop: string;
};

export function hudText(view: HudView): string {
  const where = view.system ? view.system : "unknown";
  const danger =
    view.hostileJumps === null
      ? "clear"
      : view.hostileJumps <= 1
        ? `${view.hostileJumps}j`
        : `${view.hostileJumps}j`;
  const route = view.nextHop ? ` → ${view.nextHop}` : "";
  return `${view.alt || "No alt"} · ${where} · ${danger}${route}`;
}

export function dangerClass(jumps: number | null): string {
  if (jumps === null) {
    return "danger-clear";
  }
  if (jumps <= 1) {
    return "danger-hot";
  }
  if (jumps <= 5) {
    return "danger-near";
  }
  return "danger-clear";
}
