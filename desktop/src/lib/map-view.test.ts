import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  bandClass,
  centeredCamera,
  fitCamera,
  limitsForFit,
  panBy,
  placeChips,
  project,
  suggestSystems,
  zoomAt,
  type Camera,
} from "./map-view.ts";

function worldAt(camera: Camera, screenX: number, screenY: number, width: number, height: number): [number, number] {
  return [
    camera.x + (screenX - width / 2) / camera.scale,
    camera.y - (screenY - height / 2) / camera.scale,
  ];
}

test("wheel zoom stays centered on the cursor", () => {
  const camera: Camera = { x: 10, y: 20, scale: 2 };
  const next = zoomAt(camera, 30, 40, 200, 100, 2, { min: 0.2, max: 80 });
  const before = worldAt(camera, 30, 40, 200, 100);
  const after = worldAt(next, 30, 40, 200, 100);
  assert.ok(Math.abs(before[0] - after[0]) < 1e-9);
  assert.ok(Math.abs(before[1] - after[1]) < 1e-9);
  assert.equal(next.scale, 4);
});

test("a focused system sits at the screen center", () => {
  const camera = centeredCamera(12.5, -3, 40);
  const [x, y] = project(camera, 12.5, -3, 800, 500);
  assert.equal(x, 400);
  assert.equal(y, 250);
});

test("character chips sit above the system label and do not stack on each other", () => {
  const camera = centeredCamera(1, 1, 10);
  const chips = placeChips(
    [
      { name: "Example Pilot", worldX: 1, worldY: 1, active: true, system: "Jita", characterId: 1 },
      { name: "Other Pilot", worldX: 1, worldY: 1, active: false, system: "Jita", characterId: 2 },
    ],
    camera,
    200,
    100,
  );
  const [, labelY] = project(camera, 1, 1, 200, 100);
  assert.equal(chips.length, 2);
  assert.ok(chips.every((chip) => chip.y < labelY - 8));
  assert.ok(Math.hypot(chips[0].x - chips[1].x, chips[0].y - chips[1].y) >= 20);
  assert.equal(chips.find((chip) => chip.active)?.name, "Example Pilot");
});

test("dragging the pointer pans the chart", () => {
  const camera: Camera = { x: 0, y: 0, scale: 2 };
  const next = panBy(camera, 10, -4);
  assert.equal(next.x, -5);
  assert.equal(next.y, -2);
  const [px, py] = project(next, 0, 0, 100, 100);
  assert.equal(px, 60);
  assert.equal(py, 46);
});

test("zoom to fit frames the systems", () => {
  const camera = fitCamera(0, 0, 10, 20, 148, 248);
  assert.equal(camera.x, 5);
  assert.equal(camera.y, 10);
  assert.ok(camera.scale > 0);
});

test("the bundled New Eden span fits below the zoom ceiling and can zoom in", () => {
  const span = bundledSpan(path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../core/data/new_eden.bin"));
  const fitted = fitCamera(span.minX, span.minY, span.maxX, span.maxY, 900, 460);
  const limits = limitsForFit(fitted.scale);
  assert.ok(fitted.scale < limits.max, `fit ${fitted.scale} must sit under max ${limits.max}`);
  assert.ok(fitted.scale > limits.min);
  const closer = zoomAt(fitted, 450, 230, 900, 460, 1.12, limits);
  assert.ok(closer.scale > fitted.scale);
  const farther = zoomAt(fitted, 450, 230, 900, 460, 1 / 1.12, limits);
  assert.ok(farther.scale < fitted.scale);
});

function bundledSpan(file: string): { minX: number; minY: number; maxX: number; maxY: number } {
  const data = readFileSync(file);
  if (data.subarray(0, 4).toString() !== "NED1") {
    throw new Error("not the bundled New Eden table");
  }
  const count = data.readUInt32LE(4);
  let cursor = 12;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (let index = 0; index < count; index += 1) {
    const x = data.readFloatLE(cursor + 12);
    const y = data.readFloatLE(cursor + 16);
    cursor += 20;
    for (let field = 0; field < 3; field += 1) {
      const length = data.readUInt16LE(cursor);
      cursor += 2 + length;
    }
    minX = Math.min(minX, x);
    minY = Math.min(minY, y);
    maxX = Math.max(maxX, x);
    maxY = Math.max(maxY, y);
  }
  assert.ok(count > 5000);
  assert.ok(maxX - minX > 0 && maxY - minY > 0);
  return { minX, minY, maxX, maxY };
}

test("system search prefers a prefix and security bands stay distinct", () => {
  const systems = [
    { id: 1, name: "Jita" },
    { id: 2, name: "Perimeter" },
    { id: 3, name: "Niyabainen" },
  ];
  const found = suggestSystems(systems, "ni");
  assert.deepEqual(found.map((system) => system.name), ["Niyabainen"]);
  assert.equal(bandClass("The Forge", 0.9), "band-high");
  assert.equal(bandClass("The Citadel", 0.3), "band-low");
  assert.equal(bandClass("Delve", -0.1), "band-null");
  assert.equal(bandClass("Pochven", -1), "band-pochven");
});
