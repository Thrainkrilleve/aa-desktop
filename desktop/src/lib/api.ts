import { invoke } from "@tauri-apps/api/core";

export type ServerView = {
  id: string;
  displayName: string;
  baseUrl: string;
  hostUnicode: string;
  hostAscii: string;
  mixedScript: boolean;
  development: boolean;
  createdAt: string;
  active: boolean;
};

export type ServerPreview = {
  baseUrl: string;
  hostUnicode: string;
  hostAscii: string;
  mixedScript: boolean;
  development: boolean;
  tls: string;
  clientId: string;
  warnings: string[];
};

export type SessionView = {
  signedIn: boolean;
  persistence: string;
  username: string | null;
  mainCharacter: string | null;
  stateName: string | null;
  warning: string | null;
  scopes: string[];
};

export type LauncherLink = {
  id: string;
  label: string;
  path: string;
  order: number;
  count: number | null;
};

export type RuntimeConfig = {
  allowHttpLocalhost: boolean;
  canEnableHttpLocalhost: boolean;
};

type CommandError = { message: string };

function message(error: unknown): string {
  if (typeof error === "string") {
    return error;
  }
  if (error && typeof error === "object" && "message" in error) {
    const value = (error as CommandError).message;
    if (typeof value === "string" && value.length > 0) {
      return value;
    }
  }
  return "something went wrong";
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    throw new Error(message(error));
  }
}

export const api = {
  listServers: () => call<ServerView[]>("list_servers"),
  previewServer: (url: string) => call<ServerPreview>("preview_server", { url }),
  addServer: (name: string, url: string) => call<ServerView>("add_server", { name, url }),
  removeServer: (id: string) => call<void>("remove_server", { id }),
  selectServer: (id: string) => call<SessionView>("select_server", { id }),
  runtimeConfig: () => call<RuntimeConfig>("runtime_config"),
  setAllowHttpLocalhost: (enabled: boolean) =>
    call<RuntimeConfig>("set_allow_http_localhost", { enabled }),
  session: () => call<SessionView>("session"),
  signIn: () => call<SessionView>("sign_in"),
  signOut: () => call<SessionView>("sign_out"),
  launcher: () => call<LauncherLink[]>("launcher"),
  openLink: (id: string) => call<void>("open_link", { id }),
  diagnostics: () => call<string>("diagnostics"),
};
