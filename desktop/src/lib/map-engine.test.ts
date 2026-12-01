import assert from "node:assert/strict";
import test from "node:test";
import { eachKey } from "./each-key.ts";
import {
  applyMenu,
  buildStarScene,
  cameraSettled,
  easeCamera,
  heatColor,
  hostileTrails,
  hueRgb,
  idsInRange,
  lyDistance,
  OVERLAYS,
  probeWebGL,
  rendererKind,
  ringRadius,
  toggleAvoid,
  toggleView,
  tooltipLine,
  type EngineSystem,
  type MenuState,
} from "./map-engine.ts";

const jita: EngineSystem = {
  id: 1, name: "Jita", region: "The Forge", security: 0.9, x: 0.2, y: 0.4, lyX: 0, lyY: 0, lyZ: 0,
};
const near: EngineSystem = {
  id: 2, name: "Perimeter", region: "The Forge", security: 0.9, x: 0.24, y: 0.4, lyX: 2, lyY: 0, lyZ: 0,
};
const far: EngineSystem = {
  id: 3, name: "Amarr", region: "Domain", security: 1, x: 0.8, y: 0.1, lyX: 20, lyY: 0, lyZ: 0,
};

test("a missing WebGL context falls back to the canvas renderer", () => {
  assert.equal(rendererKind(null), "canvas");
  assert.equal(rendererKind({}), "canvas");
  assert.equal(rendererKind({ createShader: () => null }), "webgl");
  assert.equal(probeWebGL(null), null);
  assert.equal(probeWebGL({ getContext: () => null }), null);
  assert.equal(probeWebGL({ getContext: () => { throw new Error("no gpu"); } }), null);
});

test("light-year range uses 3D distance and the ring encloses those systems", () => {
  assert.equal(lyDistance(jita, near), 2);
  assert.deepEqual(idsInRange(jita, [jita, near, far], 5), [2]);
  assert.deepEqual(idsInRange(jita, [jita, near, far], 10), [2]);
  assert.ok((ringRadius(jita, [jita, near, far], 5) ?? 0) > 0.03);
  assert.equal(ringRadius(jita, [jita, near, far], 1), null);
});

test("overlay modes, trails, and menu actions stay duplicate-safe", () => {
  assert.equal(OVERLAYS[0].id, "security");
  assert.equal(OVERLAYS.map((item) => item.id).includes("sov"), true);
  assert.ok(heatColor(0, 10)[3] < heatColor(8, 10)[3] || heatColor(8, 10)[0] > heatColor(0, 10)[0]);
  assert.notDeepEqual(hueRgb(10), hueRgb(200));
  const trails = hostileTrails(
    [
      { system: "Jita", at: 100, clear: false },
      { system: "Perimeter", at: 130, clear: false },
      { system: "Jita", at: 100, clear: false },
    ],
    (left, right) => left === "Jita" && right === "Perimeter",
    160,
  );
  assert.equal(trails.length, 1);
  assert.equal(trails[0].from, "Jita");
  const base: MenuState = {
    origin: "", destination: "", avoided: ["Jita"], rangeLy: 0, view: "cluster", region: "All New Eden", copied: "", external: "",
  };
  const avoided = applyMenu(base, "avoid", { name: "Jita", region: "The Forge" });
  assert.deepEqual(avoided.avoided, []);
  const again = toggleAvoid(toggleAvoid([], "Jita"), "Jita");
  assert.deepEqual(again, []);
  const schematic = applyMenu(base, "schematic", { name: "Perimeter", region: "The Forge" });
  assert.equal(schematic.view, "region");
  assert.equal(schematic.region, "The Forge");
  assert.equal(toggleView("cluster"), "region");
  assert.equal(applyMenu(base, "range", jita).rangeLy, 7);
  assert.equal(applyMenu(base, "dotlan", jita).external, "dotlan");
  const keys = ["Jita", "Jita"].map((name, index) => eachKey(name, index));
  assert.equal(new Set(keys).size, 2);
  assert.match(tooltipLine(jita, { systemId: 1, ships: 2, pods: 1, npc: 4 }, { systemId: 1, jumps: 9 }, "hostile"), /Jita/);
  const ranged = buildStarScene({
    systems: [jita, near],
    links: [],
    bridges: [],
    holes: [],
    route: null,
    region: "All New Eden",
    camera: { x: near.x, y: near.y, scale: 400 },
    fitScale: 100,
    showGates: false,
    showBridges: false,
    showHoles: false,
    showHostiles: false,
    query: "",
    selectedId: jita.id,
    overlay: "security",
    kills: [],
    jumps: [],
    sov: [],
    ticker: [],
    alts: [{ systemId: near.id, active: true, online: true }],
    focusSystemId: near.id,
    rangeLy: 7,
    now: 0,
    width: 200,
    height: 100,
    dpr: 1,
  });
  assert.equal(ranged.rangeAnchor?.text, "7 LY");
  assert.equal(ranged.rangeAnchor?.x, near.x);
  assert.equal(ranged.rangeAnchor?.y, near.y);
  const unfocused = buildStarScene({
    systems: [jita],
    links: [],
    bridges: [],
    holes: [],
    route: null,
    region: "All New Eden",
    camera: { x: 0, y: 0, scale: 1 },
    fitScale: 1,
    showGates: false,
    showBridges: false,
    showHoles: false,
    showHostiles: false,
    query: "",
    selectedId: jita.id,
    overlay: "security",
    kills: [],
    jumps: [],
    sov: [],
    ticker: [],
    alts: [],
    rangeLy: 7,
    now: 0,
    width: 10,
    height: 10,
    dpr: 1,
  });
  assert.equal(unfocused.rangeAnchor, null);
});

test("the scene builder draws gates and keeps zoom easing centered", () => {
  const scene = buildStarScene({
    systems: [jita, near],
    links: [[1, 2]],
    bridges: [],
    holes: [],
    route: null,
    region: "All New Eden",
    camera: { x: 0.22, y: 0.4, scale: 400 },
    fitScale: 100,
    showGates: true,
    showBridges: false,
    showHoles: false,
    showHostiles: false,
    query: "",
    selectedId: null,
    overlay: "security",
    kills: [],
    jumps: [],
    sov: [],
    ticker: [],
    alts: [],
    rangeLy: 0,
    now: 0,
    width: 800,
    height: 400,
    dpr: 2,
  });
  assert.ok(scene.segments.length >= 1);
  assert.equal(scene.points.length, 2);
  const target = { x: 1, y: 2, scale: 10 };
  const step = easeCamera({ x: 0, y: 0, scale: 1 }, target, 0.5);
  assert.equal(step.x, 0.5);
  assert.equal(cameraSettled(target, target), true);
  assert.equal(cameraSettled(step, target), false);
});
