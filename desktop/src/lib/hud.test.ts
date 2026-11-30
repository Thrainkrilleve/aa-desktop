import assert from "node:assert/strict";
import test from "node:test";
import { dangerClass, hudText, type HudView } from "./hud.ts";

test("the fly strip names the alt, the danger, and the next hop", () => {
  const view: HudView = {
    alt: "Example Pilot",
    system: "Jita",
    security: 0.9,
    region: "The Forge",
    hostileJumps: 1,
    hostileText: "Perimeter · hostile",
    nextHop: "Perimeter",
  };
  assert.equal(hudText(view), "Example Pilot · Jita · 1j → Perimeter");
  assert.equal(dangerClass(1), "danger-hot");
  assert.equal(dangerClass(4), "danger-near");
  assert.equal(dangerClass(null), "danger-clear");
  assert.equal(
    hudText({ ...view, alt: "", system: "", hostileJumps: null, nextHop: "" }),
    "No alt · unknown · clear",
  );
});
