import assert from "node:assert/strict";
import test from "node:test";
import { canvasPixels, pointerToCanvas } from "./canvas-size.ts";

test("a HiDPI canvas is the CSS box times the device pixel ratio", () => {
  const box = canvasPixels(420, 56, 2);
  assert.equal(box.width, 840);
  assert.equal(box.height, 112);
  assert.equal(box.dpr, 2);
  const fallback = canvasPixels(10, 10, 0);
  assert.equal(fallback.dpr, 1);
});

test("pointer mapping stays in CSS pixels when the bitmap is scaled", () => {
  const [x, y] = pointerToCanvas(150, 40, 50, 10, 200, 60, 400, 120);
  assert.equal(x, 200);
  assert.equal(y, 60);
});
