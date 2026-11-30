import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const src = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

function svelteFiles(dir: string): string[] {
  const found: string[] = [];
  for (const name of readdirSync(dir)) {
    const full = path.join(dir, name);
    if (statSync(full).isDirectory()) {
      found.push(...svelteFiles(full));
    } else if (name.endsWith(".svelte")) {
      found.push(full);
    }
  }
  return found;
}

test("every keyed each includes the row index", () => {
  const files = svelteFiles(src);
  assert.ok(files.length > 0);
  for (const file of files) {
    const lines = readFileSync(file, "utf8").split("\n");
    for (const line of lines) {
      if (!line.includes("{#each")) {
        continue;
      }
      const key = line.match(/\((.*)\)\s*\}/);
      assert.ok(key, `${file} has an each without a key: ${line.trim()}`);
      assert.match(key[1], /index/, `${path.relative(src, file)}: ${line.trim()}`);
    }
  }
});
