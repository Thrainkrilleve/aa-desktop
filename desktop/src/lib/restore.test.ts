import assert from "node:assert/strict";
import test from "node:test";
import { keepSession, restoreOnLaunch, shouldLoadServerInfo } from "./restore.ts";

test("a saved server signs back in when the first read is still signed out", async () => {
  let reads = 0;
  const result = await restoreOnLaunch({
    servers: async () => [{ active: true }],
    session: async () => {
      reads += 1;
      return { signedIn: reads >= 2 };
    },
    wait: async () => {},
  });
  assert.equal(result.session.signedIn, true);
  assert.ok(reads >= 2);
});

test("no saved server does not keep asking", async () => {
  let reads = 0;
  const result = await restoreOnLaunch({
    servers: async () => [],
    session: async () => {
      reads += 1;
      return { signedIn: false };
    },
    wait: async () => {},
  });
  assert.equal(reads, 1);
  assert.equal(result.session.signedIn, false);
  assert.equal(shouldLoadServerInfo(result.session), false);
});

test("a late signed-in restore is kept and still loads server info", () => {
  const painted = { signedIn: true, username: "pilot" };
  const earlier = { signedIn: false, username: null };
  const kept = keepSession(painted, earlier, true);
  assert.equal(kept.signedIn, true);
  assert.equal(kept.username, "pilot");
  assert.equal(shouldLoadServerInfo(kept), true);
  assert.equal(keepSession(null, earlier, false).signedIn, false);
});
