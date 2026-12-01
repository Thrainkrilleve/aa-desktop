import { invoke } from "@tauri-apps/api/core";

let debugMode = false;
let installed = false;
let lastKey = "";

export function setClientDebug(enabled: boolean): void {
  debugMode = enabled;
}

export async function forwardClientLog(
  level: string,
  module: string,
  message: string,
): Promise<number | null> {
  const text = message.replace(/\s+/g, " ").slice(0, 2000);
  if (!text) {
    return null;
  }
  try {
    return await invoke<number>("debug_log", { level, module, message: text });
  } catch {
    return null;
  }
}

function send(level: string, module: string, message: string): void {
  const key = `${module}\n${message}`;
  if (key === lastKey) {
    return;
  }
  lastKey = key;
  void forwardClientLog(level, module, message);
}

function textOf(value: unknown): string {
  if (value instanceof Error) {
    return value.stack || value.message;
  }
  return String(value);
}

/** Console errors, unhandled rejections, and Svelte's console reports. */
export function installClientLog(): void {
  if (installed || typeof window === "undefined") {
    return;
  }
  installed = true;
  window.addEventListener("error", (event) => {
    send("error", "window", event.message || "script error");
  });
  window.addEventListener("unhandledrejection", (event) => {
    send("error", "window", textOf(event.reason));
  });
  const original = console.error.bind(console);
  console.error = (...args: unknown[]) => {
    original(...args);
    send("error", "console", args.map(textOf).join(" "));
  };
  const warn = console.warn.bind(console);
  console.warn = (...args: unknown[]) => {
    warn(...args);
    if (debugMode) {
      send("warn", "console", args.map(textOf).join(" "));
    }
  };
}
