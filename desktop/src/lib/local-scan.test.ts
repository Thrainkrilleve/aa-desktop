import assert from "node:assert/strict";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { Window } from "happy-dom";
import { compile } from "svelte/compiler";

const here = path.dirname(fileURLToPath(import.meta.url));
const desktop = path.resolve(here, "../..");
const component = path.join(desktop, "src/routes/LocalScan.svelte");

test("Local and D-scan render duplicate rows and bracket marks", async () => {
  const win = new Window({ url: "http://127.0.0.1/" });
  globalThis.window = win as unknown as Window & typeof globalThis.window;
  globalThis.document = win.document as unknown as Document;
  for (const name of Object.getOwnPropertyNames(win)) {
    if (name === "navigator" || name === "window" || name === "document") {
      continue;
    }
    try {
      const value = (win as unknown as Record<string, unknown>)[name];
      if (value !== undefined && !(name in globalThis)) {
        (globalThis as Record<string, unknown>)[name] = value;
      }
    } catch {
      // Some host objects cannot be copied.
    }
  }
  Object.defineProperty(globalThis, "navigator", { value: win.navigator, configurable: true });
  globalThis.MutationObserver = win.MutationObserver as unknown as typeof MutationObserver;
  let clip = "Example Pilot\nExample Pilot\nOther Pilot";
  Object.defineProperty(win.navigator, "clipboard", {
    value: { readText: async () => clip },
    configurable: true,
  });

  const outDir = path.join(desktop, ".test-ssr");
  mkdirSync(outDir, { recursive: true });
  writeFileSync(
    path.join(outDir, "scan-api-stub.mjs"),
    `export const api = {
      scanParse: async (text) => {
        if (String(text).includes("\\t")) {
          return {
            kind: "dscan",
            report: {
              summary: "D-Scan: 2 Battleships",
              onGrid: 2,
              offGrid: 0,
              classes: [
                { className: "Battleships", count: 1 },
                { className: "Battleships", count: 1 },
              ],
            },
          };
        }
        return { kind: "local", names: ["Example Pilot", "Example Pilot", "Other Pilot"] };
      },
      scanResolve: async (names) => ({
        pilots: names.map((name) => ({
          name,
          characterId: null,
          corporationId: null,
          corporation: null,
          allianceId: null,
          alliance: null,
          hostile: false,
        })),
        error: null,
      }),
      scanReadClipboard: async () => navigator.clipboard.readText(),
      scanWatch: async (enabled) => ({ enabled, error: null }),
      scanOpen: async () => {},
    };\n`,
  );
  const compiled = compile(readFileSync(component, "utf8"), {
    filename: "LocalScan.svelte",
    generate: "client",
    css: "external",
    dev: true,
  }).js.code
    .replaceAll(`from "../lib/api"`, `from "./scan-api-stub.mjs"`)
    .replaceAll(/from "\.\.\/lib\/([^"]+)"/g, (_match, name: string) => {
      return `from ${JSON.stringify(path.join(here, `${name}.ts`))}`;
    })
    .replaceAll(`from "svelte"`, `from ${JSON.stringify(path.join(desktop, "node_modules/svelte/src/index-client.js"))}`)
    .replaceAll(
      `from "@tauri-apps/api/event"`,
      `from ${JSON.stringify(path.join(outDir, "event-stub.mjs"))}`,
    );
  writeFileSync(
    path.join(outDir, "event-stub.mjs"),
    `export function listen() { return Promise.reject(new Error("no tauri")); }\n`,
  );
  const compiledPath = path.join(outDir, "LocalScan.client.js");
  writeFileSync(compiledPath, compiled);

  const mod = await import(compiledPath);
  const client = path.join(desktop, "node_modules/svelte/src/index-client.js");
  const { mount, unmount } = await import(client);
  const target = document.createElement("div");
  document.body.appendChild(target);
  const mounted = mount(mod.default, { target, props: { alts: [] } });
  const text = () => target.textContent ?? "";
  assert.match(text(), /Clipboard watch stays off/);
  assert.equal(target.querySelector('[aria-pressed="true"]'), null);

  const paste = [...target.querySelectorAll("button")].find((button) => button.textContent === "Paste");
  assert.ok(paste);
  paste.click();
  await new Promise((resolve) => setTimeout(resolve, 40));
  const names = [...target.querySelectorAll("li")].map((item) => item.textContent ?? "");
  assert.equal(names.filter((line) => line.includes("Example Pilot")).length, 2);

  clip = "123\tAbaddon\tBattleship\t10 km";
  paste.click();
  await new Promise((resolve) => setTimeout(resolve, 40));
  assert.equal(target.querySelectorAll("svg.bracket").length, 2);
  assert.match(text(), /D-Scan: 2 Battleships/);
  assert.match(text(), /on grid/);

  const history = [...target.querySelectorAll("button")].find((button) =>
    (button.textContent ?? "").includes("Local"),
  );
  assert.ok(history);
  history.click();
  await new Promise((resolve) => setTimeout(resolve, 20));
  const restored = [...target.querySelectorAll("li")].map((item) => item.textContent ?? "");
  assert.equal(restored.filter((line) => line.includes("Example Pilot")).length, 2);

  unmount(mounted);
  await win.happyDOM.close();
});
