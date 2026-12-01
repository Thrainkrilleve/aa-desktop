/** Map engine v2: scene build, overlay colors, jump range, trails, and render fallback. */

export type Camera = { x: number; y: number; scale: number };

function project(camera: Camera, x: number, y: number, width: number, height: number): [number, number] {
  return [width / 2 + (x - camera.x) * camera.scale, height / 2 - (y - camera.y) * camera.scale];
}

function bandHex(region: string, security: number): string {
  if (region === "Pochven") return "#A78BFA";
  if (security >= 0.45) return "#38BDF8";
  if (security > 0) return "#F59E0B";
  return "#EF4444";
}

function systemLabels(scale: number, fit: number): boolean {
  return fit > 0 && scale >= fit * 4;
}

function regionLabels(scale: number, fit: number): boolean {
  return !systemLabels(scale, fit);
}

export type OverlayMode = "security" | "ships" | "pods" | "npcs" | "jumps" | "sov";
export type MapViewMode = "cluster" | "region";
export type MenuAction =
  | "origin"
  | "destination"
  | "avoid"
  | "range"
  | "schematic"
  | "copy"
  | "zkill"
  | "dotlan";

export const OVERLAYS: { id: OverlayMode; label: string }[] = [
  { id: "security", label: "Security" },
  { id: "ships", label: "Ship Kills" },
  { id: "pods", label: "Pod Kills" },
  { id: "npcs", label: "NPC Kills" },
  { id: "jumps", label: "Jumps/hr" },
  { id: "sov", label: "Sovereignty" },
];

export const RANGE_OPTIONS = [0, 5, 6, 7, 8, 10] as const;

export type Rgba = [number, number, number, number];

export type EngineSystem = {
  id: number;
  name: string;
  region: string;
  security: number;
  x: number;
  y: number;
  lyX: number;
  lyY: number;
  lyZ: number;
  station?: boolean;
};

export type KillStat = { systemId: number; ships: number; pods: number; npc: number };
export type JumpStat = { systemId: number; jumps: number };
export type SovStat = { systemId: number; hue: number };

export type MenuState = {
  origin: string;
  destination: string;
  avoided: string[];
  rangeLy: number;
  view: MapViewMode;
  region: string;
  copied: string;
  external: "" | "zkill" | "dotlan";
};

export function toggleView(view: MapViewMode): MapViewMode {
  return view === "cluster" ? "region" : "cluster";
}

export function toggleAvoid(names: string[], name: string): string[] {
  const clean = name.trim();
  if (!clean) {
    return names;
  }
  if (names.some((item) => item.toLowerCase() === clean.toLowerCase())) {
    return names.filter((item) => item.toLowerCase() !== clean.toLowerCase());
  }
  return [...names, clean];
}

export function applyMenu(state: MenuState, action: MenuAction, system: { name: string; region: string }): MenuState {
  const next: MenuState = { ...state, avoided: [...state.avoided], copied: "", external: "" };
  if (action === "origin") {
    next.origin = system.name;
  } else if (action === "destination") {
    next.destination = system.name;
  } else if (action === "avoid") {
    next.avoided = toggleAvoid(state.avoided, system.name);
  } else if (action === "range") {
    next.rangeLy = state.rangeLy > 0 ? state.rangeLy : 7;
  } else if (action === "schematic") {
    next.view = "region";
    next.region = system.region;
  } else if (action === "copy") {
    next.copied = system.name;
  } else if (action === "zkill") {
    next.external = "zkill";
  } else if (action === "dotlan") {
    next.external = "dotlan";
  }
  return next;
}

export function lyDistance(
  left: { lyX: number; lyY: number; lyZ: number },
  right: { lyX: number; lyY: number; lyZ: number },
): number {
  const dx = left.lyX - right.lyX;
  const dy = left.lyY - right.lyY;
  const dz = left.lyZ - right.lyZ;
  return Math.sqrt(dx * dx + dy * dy + dz * dz);
}

export function idsInRange(origin: EngineSystem, systems: EngineSystem[], lightYears: number): number[] {
  if (!(lightYears > 0)) {
    return [];
  }
  const hits: number[] = [];
  for (const system of systems) {
    if (system.id === origin.id) {
      continue;
    }
    if (lyDistance(origin, system) <= lightYears) {
      hits.push(system.id);
    }
  }
  return hits;
}

/** 2D map radius that encloses every system inside the real light-year ball. */
export function ringRadius(origin: EngineSystem, systems: EngineSystem[], lightYears: number): number | null {
  let radius = 0;
  let any = false;
  for (const system of systems) {
    if (system.id === origin.id || lyDistance(origin, system) > lightYears) {
      continue;
    }
    any = true;
    radius = Math.max(radius, Math.hypot(system.x - origin.x, system.y - origin.y));
  }
  return any ? radius : null;
}

export function easeCamera(current: Camera, target: Camera, amount: number): Camera {
  const step = Math.min(1, Math.max(0, amount));
  return {
    x: current.x + (target.x - current.x) * step,
    y: current.y + (target.y - current.y) * step,
    scale: current.scale + (target.scale - current.scale) * step,
  };
}

export function cameraSettled(current: Camera, target: Camera): boolean {
  return (
    Math.abs(current.x - target.x) < 1e-5 &&
    Math.abs(current.y - target.y) < 1e-5 &&
    Math.abs(current.scale - target.scale) < 1e-3
  );
}

export type TrailRow = { system: string; at: number; clear: boolean };

/** Connect recent hostile hits that sit on a stargate, newest toward the earlier hit. */
export function hostileTrails(
  rows: TrailRow[],
  adjacent: (left: string, right: string) => boolean,
  now: number,
  windowSeconds = 15 * 60,
): { from: string; to: string; alpha: number }[] {
  const recent = rows
    .filter((row) => !row.clear && now - row.at <= windowSeconds && now - row.at >= 0)
    .slice()
    .sort((a, b) => a.at - b.at);
  const trails: { from: string; to: string; alpha: number }[] = [];
  const seen = new Set<string>();
  for (let index = 0; index < recent.length; index += 1) {
    const hit = recent[index];
    let earlier: TrailRow | null = null;
    for (let previous = index - 1; previous >= 0; previous -= 1) {
      const candidate = recent[previous];
      if (candidate.system.toLowerCase() === hit.system.toLowerCase()) {
        continue;
      }
      if (adjacent(candidate.system, hit.system)) {
        earlier = candidate;
        break;
      }
    }
    if (!earlier) {
      continue;
    }
    const key = `${earlier.system.toLowerCase()}>${hit.system.toLowerCase()}`;
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    const age = Math.max(0, now - hit.at);
    trails.push({
      from: earlier.system,
      to: hit.system,
      alpha: Math.max(0.15, 1 - age / windowSeconds),
    });
  }
  return trails;
}

export function heatColor(value: number, max: number): Rgba {
  if (value <= 0 || max <= 0) {
    return [0.14, 0.19, 0.27, 0.45];
  }
  const t = Math.min(1, Math.log2(value + 1) / Math.log2(max + 1));
  return [0.22 + t * 0.72, 0.45 - t * 0.25, 0.85 - t * 0.7, 0.95];
}

export function hueRgb(hue: number): Rgba {
  const h = ((hue % 360) + 360) % 360 / 60;
  const c = 0.7 * 0.9;
  const x = c * (1 - Math.abs((h % 2) - 1));
  const m = 0.55 - c / 2;
  let r = 0;
  let g = 0;
  let b = 0;
  if (h < 1) {
    r = c; g = x;
  } else if (h < 2) {
    r = x; g = c;
  } else if (h < 3) {
    g = c; b = x;
  } else if (h < 4) {
    g = x; b = c;
  } else if (h < 5) {
    r = x; b = c;
  } else {
    r = c; b = x;
  }
  return [r + m, g + m, b + m, 0.95];
}

function hexRgb(hex: string, alpha = 0.95): Rgba {
  const value = Number.parseInt(hex.slice(1), 16);
  return [((value >> 16) & 255) / 255, ((value >> 8) & 255) / 255, (value & 255) / 255, alpha];
}

export function dotColor(
  mode: OverlayMode,
  system: { region: string; security: number; id: number },
  kills: KillStat | undefined,
  jumps: JumpStat | undefined,
  sov: SovStat | undefined,
  maxValue: number,
): Rgba {
  if (mode === "ships") {
    return heatColor(kills?.ships ?? 0, maxValue);
  }
  if (mode === "pods") {
    return heatColor(kills?.pods ?? 0, maxValue);
  }
  if (mode === "npcs") {
    return heatColor(kills?.npc ?? 0, maxValue);
  }
  if (mode === "jumps") {
    return heatColor(jumps?.jumps ?? 0, maxValue);
  }
  if (mode === "sov") {
    return sov ? hueRgb(sov.hue) : [0.2, 0.24, 0.3, 0.35];
  }
  return hexRgb(bandHex(system.region, system.security));
}

export type StarPoint = { x: number; y: number; color: Rgba; size: number };
export type StarSegment = { x1: number; y1: number; x2: number; y2: number; color: Rgba; width: number };
export type StarLabel = { x: number; y: number; text: string; region: boolean };
export type StarScene = {
  width: number;
  height: number;
  dpr: number;
  camera: Camera;
  points: StarPoint[];
  segments: StarSegment[];
  labels: StarLabel[];
  rangeCount: number;
  rangeAnchor: { x: number; y: number; text: string } | null;
};

export type SceneInput = {
  systems: EngineSystem[];
  links: [number, number][];
  bridges: { fromId: number; toId: number }[];
  holes: { fromName: string; toName: string }[];
  route: { systemId: number; bridge: boolean }[] | null;
  region: string;
  camera: Camera;
  fitScale: number;
  showGates: boolean;
  showBridges: boolean;
  showHoles: boolean;
  showHostiles: boolean;
  query: string;
  selectedId: number | null;
  overlay: OverlayMode;
  kills: KillStat[];
  jumps: JumpStat[];
  sov: SovStat[];
  ticker: TrailRow[];
  alts: { systemId: number | null; active?: boolean; online?: boolean }[];
  focusSystemId?: number | null;
  rangeLy: number;
  now: number;
  width: number;
  height: number;
  dpr: number;
};

function inRegion(system: EngineSystem, region: string): boolean {
  return region === "All New Eden" || system.region === region;
}

export function buildStarScene(input: SceneInput): StarScene {
  const byId = new Map(input.systems.map((system) => [system.id, system] as const));
  const byName = new Map(input.systems.map((system) => [system.name.toLowerCase(), system] as const));
  const killOf = new Map(input.kills.map((row) => [row.systemId, row] as const));
  const jumpOf = new Map(input.jumps.map((row) => [row.systemId, row] as const));
  const sovOf = new Map(input.sov.map((row) => [row.systemId, row] as const));
  const metric = (system: EngineSystem) => {
    if (input.overlay === "ships") return killOf.get(system.id)?.ships ?? 0;
    if (input.overlay === "pods") return killOf.get(system.id)?.pods ?? 0;
    if (input.overlay === "npcs") return killOf.get(system.id)?.npc ?? 0;
    if (input.overlay === "jumps") return jumpOf.get(system.id)?.jumps ?? 0;
    return 0;
  };
  let maxValue = 1;
  for (const system of input.systems) {
    maxValue = Math.max(maxValue, metric(system));
  }
  const segments: StarSegment[] = [];
  const points: StarPoint[] = [];
  const visible = (id: number) => {
    const system = byId.get(id);
    return !!system && inRegion(system, input.region);
  };
  if (input.showGates) {
    for (const [from, to] of input.links) {
      if (!visible(from) && !visible(to)) continue;
      const a = byId.get(from);
      const b = byId.get(to);
      if (!a || !b) continue;
      segments.push({ x1: a.x, y1: a.y, x2: b.x, y2: b.y, color: [0.11, 0.14, 0.2, 0.9], width: 1 });
    }
  }
  if (input.showBridges) {
    for (const bridge of input.bridges) {
      const a = byId.get(bridge.fromId);
      const b = byId.get(bridge.toId);
      if (!a || !b) continue;
      dashed(segments, a.x, a.y, b.x, b.y, [0.22, 0.74, 0.97, 0.9], input.camera.scale);
    }
  }
  if (input.showHoles) {
    for (const jump of input.holes) {
      const a = byName.get(jump.fromName.toLowerCase());
      const b = byName.get(jump.toName.toLowerCase());
      if (!a || !b) continue;
      dashed(segments, a.x, a.y, b.x, b.y, [0.65, 0.55, 0.98, 0.75], input.camera.scale);
    }
  }
  if (input.route && input.route.length > 1) {
    for (let index = 1; index < input.route.length; index += 1) {
      const previous = byId.get(input.route[index - 1].systemId);
      const next = byId.get(input.route[index].systemId);
      if (!previous || !next) continue;
      const color: Rgba = [0.22, 0.74, 0.97, 0.95];
      if (input.route[index].bridge) {
        dashed(segments, previous.x, previous.y, next.x, next.y, color, input.camera.scale);
      } else {
        segments.push({
          x1: previous.x, y1: previous.y, x2: next.x, y2: next.y,
          color: [0.22, 0.74, 0.97, 0.35],
          width: 4.5,
        });
        segments.push({ x1: previous.x, y1: previous.y, x2: next.x, y2: next.y, color, width: 2.2 });
      }
    }
  }
  const edges = new Set<string>();
  for (const [from, to] of input.links) {
    edges.add(from < to ? `${from}:${to}` : `${to}:${from}`);
  }
  const adjacent = (left: string, right: string) => {
    const a = byName.get(left.toLowerCase());
    const b = byName.get(right.toLowerCase());
    if (!a || !b) return false;
    const key = a.id < b.id ? `${a.id}:${b.id}` : `${b.id}:${a.id}`;
    return edges.has(key);
  };
  if (input.showHostiles) {
    for (const trail of hostileTrails(input.ticker, adjacent, input.now)) {
      const a = byName.get(trail.from.toLowerCase());
      const b = byName.get(trail.to.toLowerCase());
      if (!a || !b) continue;
      segments.push({
        x1: a.x, y1: a.y, x2: b.x, y2: b.y,
        color: [0.94, 0.27, 0.27, trail.alpha],
        width: 1.6,
      });
    }
    for (const row of input.ticker) {
      if (row.clear || input.now - row.at > 15 * 60) continue;
      const system = byName.get(row.system.toLowerCase());
      if (!system) continue;
      const alpha = Math.max(0.15, 1 - Math.max(0, input.now - row.at) / 900);
      ring(segments, system.x, system.y, 0.012, [0.94, 0.27, 0.27, alpha]);
    }
  }
  const focused = input.focusSystemId == null ? undefined : byId.get(input.focusSystemId);
  let rangeCount = 0;
  let rangeAnchor: StarScene["rangeAnchor"] = null;
  const rangeOrigin = focused;
  if (rangeOrigin && input.rangeLy > 0) {
    const radius = ringRadius(rangeOrigin, input.systems, input.rangeLy);
    const inside = new Set(idsInRange(rangeOrigin, input.systems, input.rangeLy));
    rangeCount = inside.size;
    if (radius) {
      ring(segments, rangeOrigin.x, rangeOrigin.y, radius, [0.22, 0.74, 0.97, 0.55]);
    }
    rangeAnchor = { x: rangeOrigin.x, y: rangeOrigin.y, text: `${input.rangeLy} LY` };
    for (const id of inside) {
      const system = byId.get(id);
      if (!system || !inRegion(system, input.region)) continue;
      points.push({ x: system.x, y: system.y, color: [0.22, 0.74, 0.97, 0.35], size: 6 });
    }
  }
  const needle = input.query.trim().toLowerCase();
  for (const system of input.systems) {
    if (!inRegion(system, input.region)) continue;
    const hit = needle.length > 0 && (system.name.toLowerCase().includes(needle) || system.region.toLowerCase().includes(needle));
    const color = dotColor(input.overlay, system, killOf.get(system.id), jumpOf.get(system.id), sovOf.get(system.id), maxValue);
    const faded: Rgba = [color[0], color[1], color[2], needle.length === 0 || hit ? color[3] : 0.18];
    points.push({
      x: system.x,
      y: system.y,
      color: faded,
      size: hit || system.id === input.selectedId ? 3.2 : 1.6,
    });
  }
  const labels: StarLabel[] = [];
  const grid = new Set<string>();
  if (systemLabels(input.camera.scale, input.fitScale)) {
    for (const system of input.systems) {
      if (!inRegion(system, input.region)) continue;
      const [sx, sy] = project(input.camera, system.x, system.y, input.width, input.height);
      if (sx < -20 || sy < -20 || sx > input.width + 20 || sy > input.height + 20) continue;
      const cell = `${Math.floor(sx / 64)}:${Math.floor(sy / 18)}`;
      const hit = needle.length > 0 && system.name.toLowerCase().includes(needle);
      if (!hit && system.id !== input.selectedId && grid.has(cell)) continue;
      grid.add(cell);
      labels.push({ x: system.x, y: system.y, text: system.name, region: false });
    }
  } else if (regionLabels(input.camera.scale, input.fitScale)) {
    const totals = new Map<string, { x: number; y: number; n: number }>();
    for (const system of input.systems) {
      if (!inRegion(system, input.region)) continue;
      const bucket = totals.get(system.region) ?? { x: 0, y: 0, n: 0 };
      bucket.x += system.x;
      bucket.y += system.y;
      bucket.n += 1;
      totals.set(system.region, bucket);
    }
    for (const [name, bucket] of totals) {
      labels.push({ x: bucket.x / bucket.n, y: bucket.y / bucket.n, text: name, region: true });
    }
  }
  return {
    width: input.width,
    height: input.height,
    dpr: input.dpr,
    camera: input.camera,
    points,
    segments,
    labels,
    rangeCount,
    rangeAnchor,
  };
}

function dashed(
  segments: StarSegment[],
  x1: number,
  y1: number,
  x2: number,
  y2: number,
  color: Rgba,
  scale: number,
) {
  const length = Math.hypot(x2 - x1, y2 - y1);
  const dash = 8 / Math.max(scale, 1);
  const gap = dash * 0.65;
  if (length <= dash) {
    segments.push({ x1, y1, x2, y2, color, width: 1.4 });
    return;
  }
  const ux = (x2 - x1) / length;
  const uy = (y2 - y1) / length;
  let cursor = 0;
  while (cursor < length) {
    const end = Math.min(length, cursor + dash);
    segments.push({
      x1: x1 + ux * cursor,
      y1: y1 + uy * cursor,
      x2: x1 + ux * end,
      y2: y1 + uy * end,
      color,
      width: 1.4,
    });
    cursor = end + gap;
  }
}

function ring(segments: StarSegment[], x: number, y: number, radius: number, color: Rgba) {
  const steps = 28;
  for (let index = 0; index < steps; index += 1) {
    const a0 = (index / steps) * Math.PI * 2;
    const a1 = ((index + 1) / steps) * Math.PI * 2;
    segments.push({
      x1: x + Math.cos(a0) * radius,
      y1: y + Math.sin(a0) * radius,
      x2: x + Math.cos(a1) * radius,
      y2: y + Math.sin(a1) * radius,
      color,
      width: 1.2,
    });
  }
}

export function tooltipLine(
  system: { name: string; region: string; security: number },
  kills: KillStat | undefined,
  jumps: JumpStat | undefined,
  intel: string,
): string {
  const sec = (Math.round(system.security * 10) / 10).toFixed(1);
  const activity = `${kills?.ships ?? 0} ships · ${kills?.pods ?? 0} pods · ${kills?.npc ?? 0} npc · ${jumps?.jumps ?? 0} jumps`;
  const extra = intel ? ` · ${intel}` : "";
  return `${system.name} · ${system.region} · ${sec} · ${activity}${extra}`;
}

export function elbow(ax: number, ay: number, bx: number, by: number): string {
  const mid = (ax + bx) / 2;
  return `${ax},${ay} ${mid},${ay} ${mid},${by} ${bx},${by}`;
}

export function rendererKind(gl: { createShader?: unknown } | null): "webgl" | "canvas" {
  return gl && typeof gl.createShader === "function" ? "webgl" : "canvas";
}

export function probeWebGL(canvas: { getContext: (kind: string) => unknown } | null): WebGL2RenderingContext | null {
  if (!canvas) {
    return null;
  }
  try {
    const gl = canvas.getContext("webgl2");
    if (!gl || typeof (gl as { createShader?: unknown }).createShader !== "function") {
      return null;
    }
    return gl as WebGL2RenderingContext;
  } catch {
    return null;
  }
}

const VERT = `#version 300 es
layout(location=0) in vec2 a_pos;
layout(location=1) in vec4 a_color;
layout(location=2) in float a_size;
uniform vec2 u_cam;
uniform float u_scale;
uniform vec2 u_view;
uniform float u_dpr;
out vec4 v_color;
void main() {
  vec2 css = vec2(
    u_view.x * 0.5 + (a_pos.x - u_cam.x) * u_scale,
    u_view.y * 0.5 - (a_pos.y - u_cam.y) * u_scale
  );
  gl_Position = vec4(css.x / u_view.x * 2.0 - 1.0, 1.0 - css.y / u_view.y * 2.0, 0.0, 1.0);
  gl_PointSize = max(1.0, a_size * u_dpr);
  v_color = a_color;
}`;

const FRAG = `#version 300 es
precision mediump float;
in vec4 v_color;
out vec4 o_color;
void main() { o_color = v_color; }`;

const programs = new WeakMap<WebGL2RenderingContext, WebGLProgram>();

export function paintWebGL(gl: WebGL2RenderingContext, scene: StarScene): boolean {
  try {
    if (scene.width < 1 || scene.height < 1) {
      return false;
    }
    const program = programFor(gl);
    if (!program) {
      return false;
    }
    const canvas = gl.canvas as HTMLCanvasElement;
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0.035, 0.047, 0.071, 1);
    gl.clear(gl.COLOR_BUFFER_BIT);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
    gl.useProgram(program);
    gl.uniform2f(gl.getUniformLocation(program, "u_cam"), scene.camera.x, scene.camera.y);
    gl.uniform1f(gl.getUniformLocation(program, "u_scale"), scene.camera.scale);
    gl.uniform2f(gl.getUniformLocation(program, "u_view"), scene.width, scene.height);
    gl.uniform1f(gl.getUniformLocation(program, "u_dpr"), scene.dpr);
    drawArrays(gl, program, gl.LINES, packSegments(scene.segments));
    drawArrays(gl, program, gl.POINTS, packPoints(scene.points));
    return true;
  } catch {
    return false;
  }
}

function programFor(gl: WebGL2RenderingContext): WebGLProgram | null {
  const cached = programs.get(gl);
  if (cached) {
    return cached;
  }
  const vertex = compile(gl, gl.VERTEX_SHADER, VERT);
  const fragment = compile(gl, gl.FRAGMENT_SHADER, FRAG);
  if (!vertex || !fragment) {
    return null;
  }
  const program = gl.createProgram();
  if (!program) {
    return null;
  }
  gl.attachShader(program, vertex);
  gl.attachShader(program, fragment);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    return null;
  }
  programs.set(gl, program);
  return program;
}

function compile(gl: WebGL2RenderingContext, kind: number, source: string): WebGLShader | null {
  const shader = gl.createShader(kind);
  if (!shader) {
    return null;
  }
  gl.shaderSource(shader, source);
  gl.compileShader(shader);
  if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
    return null;
  }
  return shader;
}

function packSegments(segments: StarSegment[]): Float32Array {
  const data = new Float32Array(segments.length * 2 * 7);
  segments.forEach((segment, index) => {
    writeVert(data, index * 2, segment.x1, segment.y1, segment.color, segment.width);
    writeVert(data, index * 2 + 1, segment.x2, segment.y2, segment.color, segment.width);
  });
  return data;
}

function packPoints(points: StarPoint[]): Float32Array {
  const data = new Float32Array(points.length * 7);
  points.forEach((point, index) => writeVert(data, index, point.x, point.y, point.color, point.size));
  return data;
}

function writeVert(data: Float32Array, index: number, x: number, y: number, color: Rgba, size: number) {
  const at = index * 7;
  data[at] = x;
  data[at + 1] = y;
  data[at + 2] = color[0];
  data[at + 3] = color[1];
  data[at + 4] = color[2];
  data[at + 5] = color[3];
  data[at + 6] = size;
}

function drawArrays(gl: WebGL2RenderingContext, program: WebGLProgram, mode: number, data: Float32Array) {
  if (data.length === 0) {
    return;
  }
  const buffer = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
  gl.bufferData(gl.ARRAY_BUFFER, data, gl.DYNAMIC_DRAW);
  const stride = 7 * 4;
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, stride, 0);
  gl.enableVertexAttribArray(1);
  gl.vertexAttribPointer(1, 4, gl.FLOAT, false, stride, 8);
  gl.enableVertexAttribArray(2);
  gl.vertexAttribPointer(2, 1, gl.FLOAT, false, stride, 24);
  gl.drawArrays(mode, 0, data.length / 7);
  gl.deleteBuffer(buffer);
}

export function paintCanvas(ctx: CanvasRenderingContext2D, scene: StarScene) {
  ctx.setTransform(scene.dpr, 0, 0, scene.dpr, 0, 0);
  ctx.clearRect(0, 0, scene.width, scene.height);
  ctx.fillStyle = "#090C12";
  ctx.fillRect(0, 0, scene.width, scene.height);
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  for (const segment of scene.segments) {
    const [x1, y1] = project(scene.camera, segment.x1, segment.y1, scene.width, scene.height);
    const [x2, y2] = project(scene.camera, segment.x2, segment.y2, scene.width, scene.height);
    ctx.strokeStyle = cssRgba(segment.color);
    ctx.lineWidth = segment.width;
    ctx.beginPath();
    ctx.moveTo(x1, y1);
    ctx.lineTo(x2, y2);
    ctx.stroke();
  }
  for (const point of scene.points) {
    const [x, y] = project(scene.camera, point.x, point.y, scene.width, scene.height);
    ctx.fillStyle = cssRgba(point.color);
    ctx.beginPath();
    ctx.arc(x, y, point.size, 0, Math.PI * 2);
    ctx.fill();
  }
}

export function paintLabels(ctx: CanvasRenderingContext2D, scene: StarScene) {
  ctx.setTransform(scene.dpr, 0, 0, scene.dpr, 0, 0);
  ctx.textBaseline = "middle";
  for (const label of scene.labels) {
    const [x, y] = project(scene.camera, label.x, label.y, scene.width, scene.height);
    ctx.fillStyle = label.region ? "#9AABBE" : "#E7EDF5";
    ctx.font = label.region ? "12px Segoe UI, sans-serif" : "11px Segoe UI, sans-serif";
    ctx.fillText(label.text, x + (label.region ? 0 : 5), y + (label.region ? 0 : -6));
  }
  if (scene.rangeAnchor) {
    const [x, y] = project(scene.camera, scene.rangeAnchor.x, scene.rangeAnchor.y, scene.width, scene.height);
    ctx.fillStyle = "#7DD3FC";
    ctx.font = "12px Segoe UI, sans-serif";
    ctx.fillText(scene.rangeAnchor.text, x + 8, y - 22);
  }
}

function cssRgba(color: Rgba): string {
  return `rgba(${Math.round(color[0] * 255)}, ${Math.round(color[1] * 255)}, ${Math.round(color[2] * 255)}, ${color[3]})`;
}
