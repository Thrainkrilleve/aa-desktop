import assert from "node:assert/strict";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { Window } from "happy-dom";
import { compile } from "svelte/compiler";

const here = path.dirname(fileURLToPath(import.meta.url));
const desktop = path.resolve(here, "../..");
const component = path.join(desktop, "src/routes/IntelMap.svelte");

test("Intel & Map renders duplicate ticker rows without throwing", async () => {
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
  globalThis.getComputedStyle = win.getComputedStyle.bind(win) as typeof getComputedStyle;

  const outDir = path.join(desktop, ".test-ssr");
  mkdirSync(outDir, { recursive: true });
  writeFileSync(
    path.join(outDir, "api-stub.mjs"),
    "export const api = { intelMap: async () => ({ systems: [], links: [] }) };\n",
  );
  const compiled = compile(readFileSync(component, "utf8"), {
    filename: "IntelMap.svelte",
    generate: "client",
    css: "external",
    dev: true,
  }).js.code
    .replaceAll(`from "../lib/api"`, `from "./api-stub.mjs"`)
    .replaceAll(`from "../lib/each-key"`, `from ${JSON.stringify(path.join(here, "each-key.ts"))}`)
    .replaceAll(`from "svelte"`, `from ${JSON.stringify(path.join(desktop, "node_modules/svelte/src/index-client.js"))}`);
  const compiledPath = path.join(outDir, "IntelMap.client.js");
  writeFileSync(compiledPath, compiled);

  const mod = await import(compiledPath);
  const { mount } = await import(path.join(desktop, "node_modules/svelte/src/index-client.js"));
  const target = document.createElement("div");
  document.body.appendChild(target);
  const row = { id: 1, jumps: 1, system: "Jita", detail: "hostile", at: 10, clear: false };
  mount(mod.default, {
    target,
    props: {
      alts: [],
      ticker: [row, { ...row }, { ...row, id: 1, system: "Jita", detail: "hostile", at: 10 }],
      rules: null,
      onrules: () => {},
    },
  });

  const items = target.querySelectorAll("li");
  assert.equal(items.length, 3);
  assert.match(target.textContent ?? "", /Intel & Map/);
  assert.match(target.textContent ?? "", /Jita/);
  assert.match(target.textContent ?? "", /hostile/);
});
