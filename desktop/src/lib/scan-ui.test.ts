import assert from "node:assert/strict";
import test from "node:test";
import { eachKey } from "./each-key.ts";
import { nextScanId, pushScan, type ScanEntry } from "./scan-ui.ts";

test("recent scans stay unique when two copies share a title", () => {
  const first: ScanEntry = { id: 1, kind: "dscan", title: "D-Scan", summary: "1 BS" };
  const second: ScanEntry = { id: nextScanId([first]), kind: "dscan", title: "D-Scan", summary: "2 BS" };
  const history = pushScan([first], second);
  const keys = history.map((entry, index) => eachKey(entry.title, index));
  assert.equal(new Set(keys).size, history.length);
  assert.equal(history[0].id, 2);
  assert.equal(pushScan(history, { id: 3, kind: "local", title: "Local", summary: "1" }, 2).length, 2);
});
