import assert from "node:assert/strict";
import test from "node:test";
import { eachKey, tickerKey } from "./each-key.ts";

test("repeated values still get different list keys", () => {
  assert.notEqual(eachKey("Members", 0), eachKey("Members", 1));
  assert.notEqual(eachKey(undefined, 0), eachKey(undefined, 1));
});

test("ticker rows that share a second, system, and detail stay unique", () => {
  const row = { id: 1, at: 10, system: "Jita", detail: "hostile" };
  assert.notEqual(tickerKey(row, 0), tickerKey(row, 1));
  assert.notEqual(tickerKey({ id: undefined }, 0), tickerKey({ id: undefined }, 1));
});
