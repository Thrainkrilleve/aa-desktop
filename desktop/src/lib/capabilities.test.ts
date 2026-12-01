import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const desktop = path.resolve(here, "../..");
const tauri = path.join(desktop, "src-tauri");

const HUD_ONLY = new Set(["hud_focus_main", "hud_dismiss"]);

function commandsIn(source: string): string[] {
  const found: string[] = [];
  for (const match of source.matchAll(/(?:call|invoke)(?:<[^>\n]*>)?\(\s*"([a-z0-9_]+)"/g)) {
    found.push(match[1]);
  }
  return found;
}

function allow(command: string): string {
  return `allow-${command.replaceAll("_", "-")}`;
}

test("every frontend command is registered and granted to its window", () => {
  const api = readFileSync(path.join(desktop, "src/lib/api.ts"), "utf8");
  const client = readFileSync(path.join(desktop, "src/lib/client-log.ts"), "utf8");
  const build = readFileSync(path.join(tauri, "build.rs"), "utf8");
  const lib = readFileSync(path.join(tauri, "src/lib.rs"), "utf8");
  const main = readFileSync(path.join(tauri, "capabilities/main.json"), "utf8");
  const hud = readFileSync(path.join(tauri, "capabilities/hud.json"), "utf8");
  const scan = readFileSync(path.join(desktop, "src/routes/LocalScan.svelte"), "utf8");
  const commands = [...new Set([...commandsIn(api), ...commandsIn(client)])];
  assert.ok(commands.includes("scan_parse"));
  assert.ok(commands.includes("scan_read_clipboard"));
  assert.ok(commands.includes("debug_log"));
  assert.equal(new Set(commands).size, commands.length);

  for (const command of commands) {
    assert.ok(build.includes(`"${command}"`), `${command} missing from build.rs`);
    assert.ok(lib.includes(`::${command}`), `${command} missing from the invoke handler`);
    const permission = allow(command);
    if (HUD_ONLY.has(command)) {
      assert.ok(hud.includes(`"${permission}"`), `${permission} missing from the HUD window`);
    } else {
      assert.ok(main.includes(`"${permission}"`), `${permission} missing from the main window`);
    }
  }

  assert.ok(!main.includes("clipboard-manager"));
  assert.ok(!hud.includes("clipboard-manager"));
  assert.ok(!scan.includes("navigator.clipboard.readText"));
  assert.ok(scan.includes("scanReadClipboard"));
});
