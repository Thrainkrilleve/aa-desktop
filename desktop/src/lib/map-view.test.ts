import assert from "node:assert/strict";
import test from "node:test";
import { bandClass, fitCamera, panBy, project, suggestSystems, zoomAt, type Camera } from "./map-view.ts";

function worldAt(camera: Camera, screenX: number, screenY: number, width: number, height: number): [number, number] {
  return [
    camera.x + (screenX - width / 2) / camera.scale,
    camera.y - (screenY - height / 2) / camera.scale,
  ];
}

test("wheel zoom stays centered on the cursor", () => {
  const camera: Camera = { x: 10, y: 20, scale: 2 };
  const next = zoomAt(camera, 30, 40, 200, 100, 2);
  const before = worldAt(camera, 30, 40, 200, 100);
  const after = worldAt(next, 30, 40, 200, 100);
  assert.ok(Math.abs(before[0] - after[0]) < 1e-9);
  assert.ok(Math.abs(before[1] - after[1]) < 1e-9);
  assert.equal(next.scale, 4);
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
