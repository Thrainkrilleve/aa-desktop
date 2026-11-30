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

const MIN_SCALE = 0.2;
const MAX_SCALE = 80;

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
): Camera {
  const scale = clamp(camera.scale * factor, MIN_SCALE, MAX_SCALE);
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
  const scale = clamp(Math.min((width - 48) / spanX, (height - 48) / spanY), MIN_SCALE, MAX_SCALE);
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
