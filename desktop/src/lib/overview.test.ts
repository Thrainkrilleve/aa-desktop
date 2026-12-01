import assert from "node:assert/strict";
import test from "node:test";
import { alertSummary, numberSeries, sparkline, sparkPoints } from "./overview.ts";

test("sparklines use a real series and alert text drops the raw log stamp", () => {
  assert.equal(numberSeries([1]), null);
  assert.deepEqual(numberSeries([1, 2, 3]), [1, 2, 3]);
  assert.equal(sparkline({ damage_out: 10 }, ["damage_series"]), null);
  assert.deepEqual(sparkline({ damage_series: [1, 4, 2] }, ["damage_series"]), [1, 4, 2]);
  assert.equal(
    alertSummary("hostile · [ 2026.11.30 23:16:27 ] (None) Jumping from Hirtamon to Ansila"),
    "hostile · (None) Jumping from Hirtamon to Ansila",
  );
  const points = sparkPoints([0, 10]);
  assert.match(points, /0\.0,/);
  assert.match(points, /72\.0,/);
});
