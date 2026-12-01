import { invoke } from "@tauri-apps/api/core";
import { forwardClientLog } from "./client-log";
import { noteIpc } from "./perf";
import { reportError } from "./trouble";
import type { SoundPrefs } from "./sound-prefs";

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
  siteName: string | null;
};

export type LinkedCharacter = {
  characterId: number;
  characterName: string;
  corporationId: number | null;
  corporationName: string | null;
  corporationTicker: string | null;
  allianceId: number | null;
  allianceName: string | null;
  allianceTicker: string | null;
  isMain: boolean;
};

export type SessionView = {
  signedIn: boolean;
  persistence: string;
  username: string | null;
  mainCharacter: string | null;
  stateName: string | null;
  warning: string | null;
  scopes: string[];
  characters: LinkedCharacter[];
  isStaff: boolean;
  isSuperuser: boolean;
  groups: string[];
  authGroups: NamedGroup[];
  smartGroups: NamedGroup[];
};

export type NamedGroup = {
  id: number | null;
  name: string;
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

export type ModuleScope = { name: string; description: string; granted: boolean };

export type ModuleView = {
  id: string;
  name: string;
  version: string;
  scopes: ModuleScope[];
  enabled: boolean;
};

export type WatchState =
  | "off"
  | "paused"
  | "watching"
  | "throttled"
  | "needs_consent"
  | "forbidden"
  | "signed_out"
  | "module_off"
  | "folder_missing"
  | "error";

export type WatchStatus = {
  state: WatchState;
  message: string | null;
  lastScan: string | null;
  retryAt: string | null;
  sent: number;
  parseVersion: number | null;
  parserBehind: number;
};

export type RecentResult = {
  file: string;
  character: string | null;
  result: string;
  newLines: number | null;
  sessionPath: string | null;
  at: string;
};

export type WatchView = {
  enabled: boolean;
  includeOlder: boolean;
  folder: string | null;
  folderIsDefault: boolean;
  paused: boolean;
  status: WatchStatus;
  recent: RecentResult[];
};

export type PilotstatsCall =
  | { op: "leaderboard"; range?: string; activity?: string; group?: string; sort?: string }
  | { op: "dashboard" }
  | { op: "myStats" }
  | { op: "session"; id: number }
  | { op: "compare"; ids: number[] }
  | { op: "events" }
  | { op: "fleets" }
  | { op: "fleet"; id: number }
  | { op: "settings" }
  | { op: "uploads" }
  | { op: "privacy"; hideFromLiveFeed: boolean }
  | { op: "walletOptOut"; walletOptOut: boolean }
  | { op: "deleteUpload"; id: number };

export type PilotstatsReply = {
  ok: boolean;
  status: number;
  body: unknown;
  error: string | null;
  message: string | null;
};

export type UpdateView = {
  currentVersion: string;
  enabled: boolean;
  available: string | null;
  notes: string | null;
  status: string | null;
  checkedAt: number | null;
  error: string | null;
  installing: boolean;
  downloaded: number;
  downloadTotal: number | null;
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
  noteIpc();
  try {
    return await invoke<T>(command, args);
  } catch (error) {
    const text = message(error);
    if (command !== "debug_log") {
      const logId = await forwardClientLog("error", "ipc", `${command}: ${text}`);
      reportError(command, text, logId);
    }
    throw new Error(text);
  }
}

export const api = {
  listServers: () => call<ServerView[]>("list_servers"),
  previewServer: (url: string) => call<ServerPreview>("preview_server", { url }),
  addServer: (name: string, url: string) => call<ServerView>("add_server", { name, url }),
  renameServer: (id: string, name: string) => call<ServerView>("rename_server", { id, name }),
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
  openAdmin: () => call<void>("open_admin"),
  diagnostics: () => call<string>("diagnostics"),
  modules: () => call<ModuleView[]>("modules"),
  pilotstatsView: () => call<WatchView>("pilotstats_view"),
  pilotstatsSetAuto: (enabled: boolean) => call<WatchView>("pilotstats_set_auto", { enabled }),
  pilotstatsChooseFolder: () => call<WatchView>("pilotstats_choose_folder"),
  pilotstatsDefaultFolder: () => call<WatchView>("pilotstats_default_folder"),
  pilotstatsSetIncludeOlder: (include: boolean) =>
    call<WatchView>("pilotstats_set_include_older", { include }),
  pilotstatsSetPaused: (paused: boolean) => call<WatchView>("pilotstats_set_paused", { paused }),
  pilotstatsOpenSession: (path: string) => call<void>("pilotstats_open_session", { path }),
  pilotstatsCall: (request: PilotstatsCall) => call<PilotstatsReply>("pilotstats_call", { call: request }),
  pilotstatsEnableRead: () => call<ModuleView[]>("pilotstats_enable_read"),
  pilotstatsOpenPage: (page: "status" | "wallet" | "fleet") =>
    call<void>("pilotstats_open_page", { page }),
  pilotstatsResync: () => call<WatchView>("pilotstats_resync"),
  autostartEnabled: () => call<boolean>("autostart_enabled"),
  setAutostart: (enabled: boolean) => call<boolean>("set_autostart", { enabled }),
  updateStatus: () => call<UpdateView>("update_status"),
  updateCheck: () => call<UpdateView>("update_check"),
  updateInstall: () => call<void>("update_install"),
  intelSnapshot: () => call<IntelSnapshot>("intel_snapshot"),
  intelMap: () => call<MapChart>("intel_map"),
  intelSetRules: (rules: AlertRules) => call<IntelSnapshot>("intel_set_rules", { rules }),
  intelChooseFolder: () => call<IntelSnapshot>("intel_choose_folder"),
  intelTestAlert: () => call<IntelAlert>("intel_test_alert"),
  intelSound: (edit?: SoundEdit | null) => call<SoundPrefs>("intel_sound", { edit: edit ?? null }),
  intelPickSound: () => call<SoundPrefs>("intel_pick_sound"),
  intelSoundClip: (id: string) => call<string>("intel_sound_clip", { id }),
  intelCloseToTray: () => call<boolean>("intel_close_to_tray"),
  intelSetCloseToTray: (enabled: boolean) => call<boolean>("intel_set_close_to_tray", { enabled }),
  intelPortrait: (characterId: number) => call<string | null>("intel_portrait", { characterId }),
  intelBridges: (edit?: BridgeEdit | null) => call<AnsiblexBridge[]>("intel_bridges", { edit: edit ?? null }),
  intelSyncBridges: () => call<BridgeSync>("intel_sync_bridges"),
  intelPlan: (origin: string, destination: string, mode: string, avoid: string[] = []) =>
    call<RoutePlan>("intel_plan", { request: { origin, destination, mode, avoid } }),
  intelSystem: (systemId: number) => call<SystemCard | null>("intel_system", { systemId }),
  intelActivity: () => call<ActivityView>("intel_activity"),
  intelOverlay: () => call<OverlayView>("intel_overlay"),
  intelSchematic: (region: string) => call<Schematic>("intel_schematic", { region }),
  intelOpenZkill: (systemId: number) => call<void>("intel_open_zkill", { systemId }),
  intelOpenDotlan: (systemId: number) => call<void>("intel_open_dotlan", { systemId }),
  intelWormholes: (edit?: WormholeEdit | null) => call<WormholeView>("intel_wormholes", { edit: edit ?? null }),
  scanParse: (text: string) => call<ScanCapture>("scan_parse", { text }),
  scanReadClipboard: () => call<string>("scan_read_clipboard"),
  scanWatch: (enabled: boolean) => call<WatchToggle>("scan_watch", { enabled }),
  scanResolve: (names: string[]) => call<LocalView>("scan_resolve", { names }),
  scanOpen: (kind: string, id: number) => call<void>("scan_open", { kind, id }),
  hudSetOpen: (open: boolean) => call<boolean>("hud_set_open", { open }),
  hudFocusMain: () => call<void>("hud_focus_main"),
  hudDismiss: () => call<void>("hud_dismiss"),
  hudPublish: (view: HudView) => call<void>("hud_publish", { view }),
  debugSettings: () => call<DebugSettings>("debug_settings"),
  debugSet: (debugMode: boolean, level: string, overlay: boolean) =>
    call<DebugSettings>("debug_set", { debugMode, level, overlay }),
  debugTail: () => call<DebugLine[]>("debug_tail"),
  debugOpenLogs: () => call<void>("debug_open_logs"),
  debugCopy: (renderer: string, gpu: string) => call<CopyBundle>("debug_copy", { renderer, gpu }),
  debugExport: (renderer: string, gpu: string) => call<ExportBundle>("debug_export", { renderer, gpu }),
  debugTest: (name: string) => call<SelfTest>("debug_test", { name }),
};

export type WatchToggle = { enabled: boolean; error: string | null };

export type DebugSettings = {
  debugMode: boolean;
  level: string;
  overlay: boolean;
  logDir: string;
};

export type DebugLine = {
  id: number;
  at: string;
  level: string;
  module: string;
  message: string;
};

export type CopyBundle = { text: string; error: string | null };
export type ExportBundle = { path: string | null; error: string | null };
export type SelfTest = { ok: boolean; detail: string };

export type IntelHealth = {
  state: string;
  channels: number;
  alts: number;
  lastEvent: number | null;
  detail: string;
};

export type IntelAlt = {
  name: string;
  characterId: number | null;
  systemId: number | null;
  systemName: string;
  ship: string | null;
  jumps: number | null;
  safe: boolean;
  active?: boolean;
  fromYou?: number | null;
  hostileJumps?: number | null;
  located?: boolean;
  updatedAt?: number | null;
  online?: boolean;
};

export type TickerRow = {
  id?: number;
  jumps: number | null;
  system: string;
  detail: string;
  at: number;
  clear: boolean;
  history?: boolean;
};

export type ChannelWatch = { name: string; watch: boolean; alert: boolean };

export type AlertRules = {
  maxJumps: number;
  pinnedSystemId: number | null;
  capitals: boolean;
  cyno: boolean;
  sound: boolean;
  notify: boolean;
  channels?: ChannelWatch[];
};

export type IntelSnapshot = {
  health: IntelHealth;
  alts: IntelAlt[];
  ticker: TickerRow[];
  rules: AlertRules;
  folder: string | null;
};

export type MapPoint = {
  id: number;
  name: string;
  region: string;
  security: number;
  x: number;
  y: number;
  lyX?: number;
  lyY?: number;
  lyZ?: number;
  station?: boolean;
};

export type MapChart = {
  systems: MapPoint[];
  links: [number, number][];
};

export type BridgeEdit = {
  paste?: string | null;
  removeFrom?: number | null;
  removeTo?: number | null;
};

export type AnsiblexBridge = {
  fromId: number;
  toId: number;
  fromName: string;
  toName: string;
  source?: string;
  oneWay?: boolean;
};

export type BridgeSync = {
  bridges: AnsiblexBridge[];
  error: string | null;
  scopesNeeded: string[];
};

export type RouteHop = {
  systemId: number;
  name: string;
  region: string;
  security: number;
  bridge: boolean;
  hostile: boolean;
};

export type RoutePlan = {
  jumps: number;
  hops: RouteHop[];
  error: string | null;
};

export type KillCount = {
  systemId: number;
  ships: number;
  pods: number;
  npc?: number;
};

export type JumpCount = { systemId: number; jumps: number };
export type SovRow = { systemId: number; holderId: number; hue: number };

export type ActivityView = {
  counts: KillCount[];
  error: string | null;
};

export type OverlayView = {
  kills: KillCount[];
  jumps: JumpCount[];
  sovereignty: SovRow[];
  error: string | null;
};

export type SchematicCard = {
  id: number;
  name: string;
  region: string;
  security: number;
  col: number;
  row: number;
  stub: boolean;
  exitRegion: string;
  station: boolean;
};

export type SchematicLink = { fromId: number; toId: number; bridge: boolean };

export type Schematic = {
  region: string;
  cards: SchematicCard[];
  links: SchematicLink[];
};

export type WormholeEdit = {
  enabled?: boolean | null;
  baseUrl?: string | null;
  token?: string | null;
};

export type WormholeJump = {
  fromName: string;
  toName: string;
  name: string;
};

export type WormholeView = {
  enabled: boolean;
  baseUrl: string;
  hasToken: boolean;
  jumps: WormholeJump[];
  error: string | null;
};

export type AltJump = {
  name: string;
  jumps: number | null;
};

export type SystemCard = {
  id: number;
  name: string;
  region: string;
  security: number;
  alts: AltJump[];
  hits: TickerRow[];
  kills: number;
};

export type DscanHit = {
  typeId: number;
  name: string;
  group: string;
  className: string;
  distanceM: number | null;
  onGrid: boolean;
};

export type ClassCount = {
  className: string;
  count: number;
};

export type DscanReport = {
  hits: DscanHit[];
  classes: ClassCount[];
  onGrid: number;
  offGrid: number;
  summary: string;
};

export type ScanCapture =
  | { kind: "dscan"; report: DscanReport }
  | { kind: "local"; names: string[] }
  | { kind: "unknown" };

export type PilotAffiliation = {
  name: string;
  characterId: number | null;
  corporationId: number | null;
  corporation: string | null;
  allianceId: number | null;
  alliance: string | null;
  hostile: boolean;
};

export type LocalView = {
  pilots: PilotAffiliation[];
  error: string | null;
};

export type HudView = {
  alt: string;
  system: string;
  security: number;
  region: string;
  hostileJumps: number | null;
  hostileText: string;
  nextHop: string;
};

export type IntelAlert = {
  systemId: number;
  system: string;
  jumps: number;
  detail: string;
  sound: boolean;
  notify: boolean;
  test: boolean;
  tone?: string;
};

export type SoundEdit = {
  muted?: boolean | null;
  muteMinutes?: number | null;
  volume?: number | null;
  hostile?: string | null;
  capital?: string | null;
};

export type { SoundPrefs };
