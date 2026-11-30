import assert from "node:assert/strict";
import test from "node:test";
import { eachKey } from "./each-key.ts";
import { defaultOrigin, jumpLabel, stepText, type RouteHopView } from "./route-ui.ts";

test("the route list stays unique when a system is visited twice", () => {
  const hop: RouteHopView = {
    systemId: 30000142,
    name: "Jita",
    region: "The Forge",
    security: 0.9,
    bridge: false,
    hostile: false,
  };
  const bridge: RouteHopView = { ...hop, bridge: true, hostile: true };
  const hops = [hop, bridge];
  const keys = hops.map((item, index) => eachKey(item.systemId, index));
  assert.equal(new Set(keys).size, hops.length);
  assert.equal(stepText(hop), "Jita");
  assert.equal(stepText(bridge), "Jita · bridge · intel");
  assert.equal(jumpLabel(1), "1 jump");
  assert.equal(jumpLabel(4), "4 jumps");
});

test("origin defaults to the alt that has a system", () => {
  assert.equal(defaultOrigin([{ systemName: "" }, { systemName: "Perimeter" }]), "Perimeter");
  assert.equal(defaultOrigin([]), "");
});
