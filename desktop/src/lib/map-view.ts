/** Camera for the New Eden chart. `scale` is pixels per map unit. */

export type Camera = {
  x: number;
  y: number;
  scale: number;
};

export type MapPointLike = {
  id: number;
  name: string;
  region: string;
  security: number;
  x: number;
  y: number;
};

/** How far the wheel can move relative to the scale that fits the whole map. */
const ZOOM_OUT = 0.5;
const ZOOM_IN = 80;

export type ScaleLimits = {
  min: number;
  max: number;
};

/** Limits around the scale that frames every system, so fit is never the ceiling. */
export function limitsForFit(fitScale: number): ScaleLimits {
  const fit = fitScale > 0 && Number.isFinite(fitScale) ? fitScale : 1;
  return { min: fit * ZOOM_OUT, max: fit * ZOOM_IN };
}

/** About ten times the full-map fit: a constellation, not a single pixel. */
export function focusScale(fitScale: number): number {
  const fit = fitScale > 0 && Number.isFinite(fitScale) ? fitScale : 1;
  return fit * 10;
}

/** Camera whose center is the world point, at a fixed scale. */
export function centeredCamera(x: number, y: number, scale: number): Camera {
  return { x, y, scale };
}

export type ChipPoint = {
  name: string;
  worldX: number;
  worldY: number;
  active: boolean;
  system: string;
  characterId: number | null;
};

export type MapChip = ChipPoint & { x: number; y: number };

/** Screen-space chips above the system point so they do not cover its label. */
export function placeChips(points: ChipPoint[], camera: Camera, width: number, height: number): MapChip[] {
  const placed: MapChip[] = [];
  const ordered = points.slice().sort((left, right) => Number(right.active) - Number(left.active));
  for (const point of ordered) {
    const [sx, sy] = project(camera, point.worldX, point.worldY, width, height);
    let y = sy - (point.active ? 28 : 16);
    const x = sx;
    for (const other of placed) {
      const gap = point.active || other.active ? 40 : 20;
      if (Math.hypot(other.x - x, other.y - y) < gap) {
        y = other.y - gap;
      }
    }
    placed.push({ ...point, x, y });
  }
  return placed;
}

export function showSystemNames(scale: number, fitScale: number): boolean {
  const fit = fitScale > 0 && Number.isFinite(fitScale) ? fitScale : 1;
  return scale >= fit * 4;
}

export function showRegionNames(scale: number, fitScale: number): boolean {
  const fit = fitScale > 0 && Number.isFinite(fitScale) ? fitScale : 1;
  return scale < fit * 4;
}

export function clampScale(scale: number, limits: ScaleLimits): number {
  return clamp(scale, limits.min, limits.max);
}

export function project(
  camera: Camera,
  x: number,
  y: number,
  width: number,
  height: number,
): [number, number] {
  return [
    width / 2 + (x - camera.x) * camera.scale,
    height / 2 - (y - camera.y) * camera.scale,
  ];
}

/** Zoom toward the cursor so the map point under it stays put. */
export function zoomAt(
  camera: Camera,
  cursorX: number,
  cursorY: number,
  width: number,
  height: number,
  factor: number,
  limits: ScaleLimits,
): Camera {
  const scale = clampScale(camera.scale * factor, limits);
  const worldX = camera.x + (cursorX - width / 2) / camera.scale;
  const worldY = camera.y - (cursorY - height / 2) / camera.scale;
  return {
    scale,
    x: worldX - (cursorX - width / 2) / scale,
    y: worldY + (cursorY - height / 2) / scale,
  };
}

/** Drag the map with the pointer. Screen delta, not world delta. */
export function panBy(camera: Camera, dx: number, dy: number): Camera {
  return {
    ...camera,
    x: camera.x - dx / camera.scale,
    y: camera.y + dy / camera.scale,
  };
}

export function fitCamera(
  minX: number,
  minY: number,
  maxX: number,
  maxY: number,
  width: number,
  height: number,
): Camera {
  const spanX = Math.max(maxX - minX, 0.001);
  const spanY = Math.max(maxY - minY, 0.001);
  const raw = Math.min((width - 48) / spanX, (height - 48) / spanY);
  const scale = Number.isFinite(raw) && raw > 0 ? raw : 1;
  return {
    x: (minX + maxX) / 2,
    y: (minY + maxY) / 2,
    scale,
  };
}

export function bandClass(region: string, security: number): string {
  if (region === "Pochven") {
    return "band-pochven";
  }
  if (security >= 0.45) {
    return "band-high";
  }
  if (security > 0) {
    return "band-low";
  }
  return "band-null";
}

export function bandColor(region: string, security: number): string {
  if (region === "Pochven") {
    return "#A78BFA";
  }
  if (security >= 0.45) {
    return "#38BDF8";
  }
  if (security > 0) {
    return "#F59E0B";
  }
  return "#EF4444";
}

export function securityText(security: number): string {
  return (Math.round(security * 10) / 10).toFixed(1);
}

export function suggestSystems<T extends { name: string }>(systems: T[], query: string, limit = 8): T[] {
  const needle = query.trim().toLowerCase();
  if (needle.length === 0) {
    return [];
  }
  const prefix: T[] = [];
  const contains: T[] = [];
  for (const system of systems) {
    const name = system.name.toLowerCase();
    if (name.startsWith(needle)) {
      prefix.push(system);
    } else if (name.includes(needle)) {
      contains.push(system);
    }
    if (prefix.length >= limit) {
      break;
    }
  }
  return [...prefix, ...contains].slice(0, limit);
}

export function regionCenters(systems: MapPointLike[]): { name: string; x: number; y: number }[] {
  const acc = new Map<string, { x: number; y: number; n: number }>();
  for (const system of systems) {
    const row = acc.get(system.region) ?? { x: 0, y: 0, n: 0 };
    row.x += system.x;
    row.y += system.y;
    row.n += 1;
    acc.set(system.region, row);
  }
  return [...acc.entries()].map(([name, row]) => ({
    name,
    x: row.x / row.n,
    y: row.y / row.n,
  }));
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}
