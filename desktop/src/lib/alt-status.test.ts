import assert from "node:assert/strict";
import test from "node:test";
import { altBadges } from "./alt-status.ts";

test("unknown location is not safe, and hostile distance is separate from you", () => {
  assert.deepEqual(altBadges({ located: false, active: false, hostileJumps: 0 }), ["Unknown"]);
  assert.deepEqual(altBadges({ located: true, active: true, fromYou: 0, hostileJumps: 0 }), [
    "You",
    "Hostile in system",
  ]);
  assert.deepEqual(altBadges({ located: true, active: false, fromYou: 3, hostileJumps: null }), [
    "3j from you",
  ]);
  assert.deepEqual(altBadges({ located: true, active: false, fromYou: 1, hostileJumps: 2 }), [
    "1j from you",
    "2j to hostile",
  ]);
});
