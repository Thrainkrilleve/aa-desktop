import assert from "node:assert/strict";
import test from "node:test";
import { altBadges, altPill, isOnline, splitAlts } from "./alt-status.ts";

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

test("stale characters leave the online list and keep no distance", () => {
  const now = 1_000_000;
  const fresh = { name: "Example Pilot", online: true, updatedAt: now - 60, located: true, hostileJumps: 2, fromYou: 1 };
  const stale = { name: "Other Pilot", online: false, updatedAt: now - 21 * 60, located: true, hostileJumps: 4, fromYou: 3 };
  const quiet = { name: "Third Pilot", updatedAt: now - 21 * 60, located: true, hostileJumps: 1 };
  const split = splitAlts([fresh, stale, quiet], now);
  assert.deepEqual(split.online.map((alt) => alt.name), ["Example Pilot"]);
  assert.deepEqual(split.offline.map((alt) => alt.name), ["Other Pilot", "Third Pilot"]);
  assert.equal(isOnline(stale, now), false);
  assert.equal(altPill(stale), null);
  assert.deepEqual(altBadges(stale), []);
  assert.equal(altPill(fresh), "2j hostile");
});
