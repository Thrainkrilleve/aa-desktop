<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    type ActivityView,
    type AlertRules,
    type AnsiblexBridge,
    type IntelAlt,
    type KillCount,
    type MapChart,
    type OverlayView,
    type RoutePlan,
    type Schematic,
    type SchematicCard,
    type SystemCard,
    type TickerRow,
    type WormholeJump,
    type WormholeView,
  } from "../lib/api";
  import { canvasPixels, pointerToCanvas } from "../lib/canvas-size";
  import {
    applyMenu,
    buildStarScene,
    cameraSettled,
    easeCamera,
    elbow,
    OVERLAYS,
    paintCanvas,
    paintLabels,
    paintWebGL,
    probeWebGL,
    RANGE_OPTIONS,
    toggleView,
    tooltipLine,
    type MenuAction,
    type OverlayMode,
  } from "../lib/map-engine";
  import { eachKey, tickerKey } from "../lib/each-key";
  import { reportError } from "../lib/trouble";
  import {
    bandClass,
    bandColor,
    clampScale,
    fitCamera,
    centeredCamera,
    focusScale,
    placeChips,
    limitsForFit,
    panBy,
    project,
    regionCenters,
    securityText,
    showRegionNames,
    showSystemNames,
    suggestSystems,
    zoomAt,
    type Camera,
    type ScaleLimits,
  } from "../lib/map-view";
  import { defaultOrigin, jumpLabel, stepText } from "../lib/route-ui";

  let {
    alts,
    ticker,
    rules,
    onrules,
    signedIn = false,
    onhud,
    onroute,
    onplace,
    focusRequest = null,
  }: {
    alts: IntelAlt[];
    ticker: TickerRow[];
    rules: AlertRules | null;
    onrules: (rules: AlertRules) => void;
    signedIn?: boolean;
    onhud?: () => void;
    onroute?: (nextHop: string) => void;
    onplace?: (security: number, region: string) => void;
    focusRequest?: IntelAlt | null;
  } = $props();

  let chart = $state<MapChart | null>(null);
  let query = $state("");
  let region = $state("All New Eden");
  let follow = $state(false);
  let followedName = $state("");
  let focusNote = $state("");
  let chipPortraits = $state<Record<string, boolean>>({});
  let showGates = $state(true);
  let showHostiles = $state(true);
  let showBridges = $state(true);
  let showKills = $state(false);
  let showHoles = $state(false);
  let layersOpen = $state(false);
  let routeOpen = $state(true);
  let tickerOpen = $state(true);
  let viewMode = $state<"cluster" | "region">("cluster");
  let overlay = $state<OverlayMode>("security");
  let rangeLy = $state(0);
  let avoided = $state<string[]>([]);
  let menu = $state<{ id: number; x: number; y: number } | null>(null);
  let tip = $state<{ x: number; y: number; text: string } | null>(null);
  let schematic = $state<Schematic | null>(null);
  let overlayRows = $state<OverlayView | null>(null);
  let searchBox = $state<HTMLInputElement | null>(null);
  let targetCamera = $state<Camera>({ x: 0, y: 0, scale: 1 });
  let gl: WebGL2RenderingContext | null = null;
  let backend = $state<"webgl" | "canvas">("canvas");
  let bridgesOpen = $state(false);
  let canvas = $state<HTMLCanvasElement | null>(null);
  let glCanvas = $state<HTMLCanvasElement | null>(null);
  let anim = 0;
  let stage = $state<HTMLElement | null>(null);
  let cssWidth = $state(900);
  let cssHeight = $state(460);
  let dpr = $state(1);
  let camera = $state<Camera>({ x: 0, y: 0, scale: 1 });
  let fitScale = $state(1);
  let limits = $state<ScaleLimits>({ min: 0.5, max: 80 });
  let bridgeNote = $state("");
  let syncedWhileSignedIn = false;
  let centers = $state<{ name: string; x: number; y: number }[]>([]);
  let selectedId = $state<number | null>(null);
  let card = $state<SystemCard | null>(null);
  let copied = $state(false);
  let origin = $state("");
  let destination = $state("");
  let originTouched = $state(false);
  let mode = $state("shortest");
  let plan = $state<RoutePlan | null>(null);
  let planError = $state("");
  let bridges = $state<AnsiblexBridge[]>([]);
  let bridgePaste = $state("");
  let kills = $state<KillCount[]>([]);
  let killError = $state("");
  let holes = $state<WormholeView | null>(null);
  let holeUrl = $state("");
  let holeEnabled = $state(false);
  let holeToken = $state("");
  let holeError = $state("");
  let pulse = $state(0);
  let followedId = 0;

  const rows = $derived((ticker ?? []).filter((row) => row && typeof row.system === "string"));
  const regions = $derived.by(() => {
    const names = new Set<string>();
    for (const system of chart?.systems ?? []) {
      names.add(system.region);
    }
    return ["All New Eden", ...[...names].sort()];
  });
  const originChoices = $derived(openChoices(origin, originTouched));
  const destinationChoices = $derived(openChoices(destination, destination.trim().length > 0));

  function openChoices(value: string, show: boolean) {
    if (!show) {
      return [];
    }
    const matches = suggestSystems(chart?.systems ?? [], value);
    if (matches.length === 1 && matches[0].name.toLowerCase() === value.trim().toLowerCase()) {
      return [];
    }
    return matches;
  }

  onMount(() => {
    void api.intelMap().then((loaded) => {
      chart = loaded;
      centers = regionCenters(loaded.systems);
      const framed = frame(loaded, "All New Eden");
      fitScale = framed.scale;
      limits = limitsForFit(framed.scale);
      aim(framed);
    }).catch(() => {
      chart = null;
    });
    void api.intelBridges(null).then((loaded) => {
      bridges = loaded;
    }).catch(() => {});
    void api.intelWormholes(null).then(applyHoles).catch(() => {});
    const surface = stage;
    const wheel = (event: WheelEvent) => {
      if (!surface || controlTarget(event.target)) {
        return;
      }
      event.preventDefault();
      const [x, y] = localPoint(surface, event.clientX, event.clientY);
      targetCamera = zoomAt(targetCamera, x, y, cssWidth, cssHeight, event.deltaY < 0 ? 1.12 : 1 / 1.12, limits);
      kick();
    };
    surface?.addEventListener("wheel", wheel, { passive: false });
    const resize = () => applyCanvasSize();
    const observer = new ResizeObserver(resize);
    if (stage) {
      observer.observe(stage);
    }
    resize();
    const beat = setInterval(() => {
      if (showKills) {
        pulse += 1;
      }
    }, 450);
    const onKey = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        searchBox?.focus();
        searchBox?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    gl = probeWebGL(glCanvas);
    backend = gl ? "webgl" : "canvas";
    return () => {
      surface?.removeEventListener("wheel", wheel);
      observer.disconnect();
      clearInterval(beat);
      window.removeEventListener("keydown", onKey);
      if (anim) {
        cancelAnimationFrame(anim);
      }
    };
  });

  $effect(() => {
    if (!follow || !chart) {
      return;
    }
    const alt = alts.find((item) => item.name === followedName) ?? alts.find((item) => item.active);
    const id = alt?.systemId ?? 0;
    if (!id || id === followedId) {
      return;
    }
    followedId = id;
    const system = chart.systems.find((item) => item.id === id);
    if (system) {
      glide(centeredCamera(system.x, system.y, clampScale(focusScale(fitScale), limits)));
    }
  });

  $effect(() => {
    if (!signedIn) {
      syncedWhileSignedIn = false;
      return;
    }
    if (syncedWhileSignedIn) {
      return;
    }
    syncedWhileSignedIn = true;
    void syncFromEsi();
  });

  $effect(() => {
    if (!originTouched && origin.trim().length === 0) {
      const next = defaultOrigin(alts);
      if (next) {
        origin = next;
      }
    }
  });

  $effect(() => {
    if (!showKills) {
      return;
    }
    void api.intelActivity().then((view: ActivityView) => {
      kills = view.counts;
      killError = view.error ?? "";
    }).catch(() => {
      killError = "activity is offline";
    });
  });

  $effect(() => {
    if (overlay === "security") {
      return;
    }
    void api.intelOverlay().then((view: OverlayView) => {
      overlayRows = view;
      killError = view.error ?? "";
    }).catch(() => {
      killError = "activity is offline";
    });
  });

  let paintQueued = false;

  $effect(() => {
    chart;
    camera;
    bridges;
    holes;
    plan;
    region;
    query;
    selectedId;
    overlay;
    rows;
    alts;
    followedId;
    focusNote;
    kills;
    overlayRows;
    rangeLy;
    showGates;
    showBridges;
    showHoles;
    showHostiles;
    fitScale;
    cssWidth;
    cssHeight;
    dpr;
    backend;
    viewMode;
    if (paintQueued) {
      return;
    }
    paintQueued = true;
    requestAnimationFrame(() => {
      paintQueued = false;
      draw();
    });
  });

  function frame(loaded: MapChart, regionName: string): Camera {
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const system of loaded.systems) {
      if (regionName !== "All New Eden" && system.region !== regionName) {
        continue;
      }
      minX = Math.min(minX, system.x);
      minY = Math.min(minY, system.y);
      maxX = Math.max(maxX, system.x);
      maxY = Math.max(maxY, system.y);
    }
    if (!Number.isFinite(minX)) {
      return { x: 0, y: 0, scale: 1 };
    }
    applyCanvasSize();
    const width = cssWidth || 900;
    const height = cssHeight || 460;
    const fitted = fitCamera(minX, minY, maxX, maxY, width, height);
    if (regionName === "All New Eden") {
      return fitted;
    }
    return { ...fitted, scale: clampScale(fitted.scale, limits) };
  }

  function fitAll(loaded: MapChart): Camera {
    return frame(loaded, region);
  }

  function zoomBy(factor: number) {
    targetCamera = zoomAt(targetCamera, cssWidth / 2, cssHeight / 2, cssWidth, cssHeight, factor, limits);
    kick();
  }

  function aim(next: Camera) {
    targetCamera = next;
    camera = next;
  }

  function glide(next: Camera) {
    targetCamera = next;
    kick();
  }

  function focusCharacter(alt: IntelAlt | null) {
    if (!alt || !alt.systemId || !chart) {
      focusNote = "Location unknown";
      followedId = 0;
      reportError("Location unknown", "That character has no system yet.", null);
      return;
    }
    const system = chart.systems.find((item) => item.id === alt.systemId);
    if (!system) {
      focusNote = "Location unknown";
      followedId = 0;
      reportError("Location unknown", "That character has no system yet.", null);
      return;
    }
    focusNote = "";
    follow = true;
    followedName = alt.name;
    followedId = system.id;
    region = "All New Eden";
    viewMode = "cluster";
    glide(centeredCamera(system.x, system.y, clampScale(focusScale(fitScale), limits)));
  }

  function kick() {
    if (anim) {
      return;
    }
    const step = () => {
      if (cameraSettled(camera, targetCamera)) {
        camera = targetCamera;
        anim = 0;
        return;
      }
      camera = easeCamera(camera, targetCamera, 0.28);
      anim = requestAnimationFrame(step);
    };
    anim = requestAnimationFrame(step);
  }

  $effect(() => {
    const next = plan && !plan.error && plan.hops.length > 1 ? plan.hops[1].name : "";
    onroute?.(next);
  });

  let focusedToken = "";

  $effect(() => {
    const request = focusRequest;
    if (!request || !chart) {
      return;
    }
    const token = `${request.name}:${request.systemId ?? 0}`;
    if (token === focusedToken) {
      return;
    }
    focusedToken = token;
    focusCharacter(request);
  });

  $effect(() => {
    const alt = alts.find((item) => item.systemId !== null) ?? alts[0];
    const system = chart?.systems.find((item) => item.id === alt?.systemId);
    onplace?.(system?.security ?? 0, system?.region ?? "");
  });

  function resetView() {
    region = "All New Eden";
    if (chart) {
      aim(frame(chart, "All New Eden"));
    }
  }

  function focusAlt() {
    const alt = alts.find((item) => item.active) ?? alts[0] ?? null;
    focusCharacter(alt);
  }

  function chipInitials(name: string): string {
    return name
      .split(/\s+/)
      .slice(0, 2)
      .map((part) => part.slice(0, 1))
      .join("")
      .toUpperCase();
  }

  const chips = $derived.by(() => {
    if (!chart || viewMode !== "cluster") {
      return [];
    }
    const points = [];
    for (const alt of alts) {
      if (alt.online === false || !alt.systemId) {
        continue;
      }
      const system = chart.systems.find((item) => item.id === alt.systemId);
      if (!system) {
        continue;
      }
      points.push({
        name: alt.name,
        worldX: system.x,
        worldY: system.y,
        active: alt.active === true || alt.name === followedName,
        system: system.name,
        characterId: alt.characterId,
      });
    }
    return placeChips(points, camera, cssWidth || 900, cssHeight || 460);
  });

  function applyCanvasSize() {
    if (!canvas || !stage) {
      return;
    }
    const box = canvasPixels(stage.clientWidth, stage.clientHeight || 420, window.devicePixelRatio || 1);
    cssWidth = box.cssWidth;
    cssHeight = box.cssHeight;
    dpr = box.dpr;
    for (const surface of [canvas, glCanvas]) {
      if (surface && (surface.width !== box.width || surface.height !== box.height)) {
        surface.width = box.width;
        surface.height = box.height;
      }
    }
  }

  function localPoint(surface: HTMLElement, clientX: number, clientY: number): [number, number] {
    const rect = surface.getBoundingClientRect();
    return pointerToCanvas(clientX, clientY, rect.left, rect.top, rect.width, rect.height, cssWidth, cssHeight);
  }

  let dragging = false;
  let moved = 0;
  let lastX = 0;
  let lastY = 0;

  function controlTarget(target: EventTarget | null): boolean {
    return target instanceof Element && !!target.closest("button, input, select, a, textarea, .menu, .hud");
  }

  function down(event: PointerEvent) {
    if (!canvas || controlTarget(event.target)) {
      return;
    }
    dragging = true;
    moved = 0;
    [lastX, lastY] = localPoint(stage ?? canvas, event.clientX, event.clientY);
    (stage ?? canvas)?.setPointerCapture(event.pointerId);
  }

  function move(event: PointerEvent) {
    if (!dragging || !stage) {
      hoverAt(event.clientX, event.clientY);
      return;
    }
    const [x, y] = localPoint(stage, event.clientX, event.clientY);
    const dx = x - lastX;
    const dy = y - lastY;
    moved += Math.abs(dx) + Math.abs(dy);
    lastX = x;
    lastY = y;
    if (dx !== 0 || dy !== 0) {
      follow = false;
    }
    targetCamera = panBy(targetCamera, dx, dy);
    camera = targetCamera;
  }

  function up(event: PointerEvent) {
    if (!dragging || !canvas) {
      dragging = false;
      return;
    }
    dragging = false;
    if (moved < 5) {
      const [x, y] = localPoint(canvas, event.clientX, event.clientY);
      pick(x, y);
    }
  }

  function pick(x: number, y: number) {
    if (!chart || !canvas) {
      return;
    }
    let best: { id: number; distance: number } | null = null;
    for (const system of chart.systems) {
      if (region !== "All New Eden" && system.region !== region) {
        continue;
      }
      const [px, py] = project(camera, system.x, system.y, cssWidth, cssHeight);
      const distance = Math.hypot(px - x, py - y);
      if (distance < 14 && (!best || distance < best.distance)) {
        best = { id: system.id, distance };
      }
    }
    if (!best) {
      selectedId = null;
      card = null;
      return;
    }
    selectedId = best.id;
    copied = false;
    void api.intelSystem(best.id).then((loaded) => {
      card = loaded;
    }).catch(() => {
      card = null;
    });
  }

  async function copyName(name: string) {
    try {
      await navigator.clipboard.writeText(name);
      copied = true;
    } catch {
      copied = false;
    }
  }

  async function planRoute() {
    planError = "";
    try {
      plan = await api.intelPlan(origin, destination, mode, avoided);
      planError = plan.error ?? "";
    } catch (caught) {
      plan = null;
      planError = caught instanceof Error ? caught.message : "no route";
    }
  }

  async function addBridges() {
    bridges = await api.intelBridges({ paste: bridgePaste });
    bridgePaste = "";
  }

  async function syncFromEsi() {
    bridgeNote = "";
    try {
      const synced = await api.intelSyncBridges();
      bridges = synced.bridges;
      const scopes = synced.scopesNeeded.length > 0 ? ` Needs ${synced.scopesNeeded.join(" and ")}.` : "";
      bridgeNote = `${synced.error ?? ""}${scopes}`.trim();
    } catch (caught) {
      bridgeNote = caught instanceof Error ? caught.message : "jump bridges could not be synced";
    }
  }

  async function dropBridge(bridge: AnsiblexBridge) {
    bridges = await api.intelBridges({ removeFrom: bridge.fromId, removeTo: bridge.toId });
  }

  function applyHoles(view: WormholeView) {
    holes = view;
    holeEnabled = view.enabled;
    holeUrl = view.baseUrl;
    holeError = view.error ?? "";
  }

  async function saveHoles() {
    holeError = "";
    try {
      const view = await api.intelWormholes({
        enabled: holeEnabled,
        baseUrl: holeUrl,
        token: holeToken.length > 0 ? holeToken : null,
      });
      holeToken = "";
      applyHoles(view);
    } catch (caught) {
      holeError = caught instanceof Error ? caught.message : "the chain server is offline";
    }
  }

  async function clearHoleToken() {
    const view = await api.intelWormholes({ token: "" });
    applyHoles(view);
  }

  function age(at: number): string {
    const seconds = Math.max(0, Math.floor(Date.now() / 1000) - at);
    if (seconds < 60) {
      return `${seconds}s`;
    }
    return `${Math.floor(seconds / 60)}m`;
  }

  function setChannel(name: string, watch: boolean, alert: boolean) {
    const channels = (rules?.channels ?? []).map((channel) =>
      channel.name === name ? { ...channel, watch, alert } : channel,
    );
    toggleRule({ channels });
  }

  function toggleRule(patch: Partial<AlertRules>) {
    if (!rules) {
      return;
    }
    onrules({ ...rules, ...patch });
  }

  function draw() {
    const loaded = chart;
    const surface = backend === "webgl" ? labelContext() : canvas?.getContext("2d") ?? null;
    if (!loaded || !surface || !Array.isArray(loaded.systems) || !Array.isArray(loaded.links)) {
      return;
    }
    const scene = buildStarScene({
      systems: loaded.systems.map((system) => ({
        id: system.id,
        name: system.name,
        region: system.region,
        security: system.security,
        x: system.x,
        y: system.y,
        lyX: system.lyX ?? 0,
        lyY: system.lyY ?? 0,
        lyZ: system.lyZ ?? 0,
        station: system.station,
      })),
      links: loaded.links,
      bridges,
      holes: holes?.jumps ?? [],
      route: plan && !plan.error ? plan.hops.map((hop) => ({ systemId: hop.systemId, bridge: hop.bridge })) : null,
      region,
      camera,
      fitScale,
      showGates,
      showBridges,
      showHoles,
      showHostiles,
      query,
      selectedId,
      overlay,
      kills: (overlayRows?.kills ?? kills).map((row) => ({
        systemId: row.systemId,
        ships: row.ships,
        pods: row.pods,
        npc: row.npc ?? 0,
      })),
      jumps: overlayRows?.jumps ?? [],
      sov: (overlayRows?.sovereignty ?? []).map((row) => ({ systemId: row.systemId, hue: row.hue })),
      ticker: rows.map((row) => ({ system: row.system, at: row.at, clear: row.clear })),
      alts,
      focusSystemId: focusNote
        ? null
        : followedId || alts.find((alt) => alt.active && alt.online !== false && alt.systemId)?.systemId || null,
      rangeLy,
      now: Date.now() / 1000,
      width: cssWidth,
      height: cssHeight,
      dpr,
    });
    const painted = backend === "webgl" && gl ? paintWebGL(gl, scene) : false;
    if (!painted) {
      const flat = canvas?.getContext("2d");
      if (flat) {
        paintCanvas(flat, scene);
        paintLabels(flat, scene);
      }
      return;
    }
    surface.setTransform(dpr, 0, 0, dpr, 0, 0);
    surface.clearRect(0, 0, cssWidth, cssHeight);
    paintLabels(surface, scene);
  }

  function labelContext(): CanvasRenderingContext2D | null {
    return canvas?.getContext("2d") ?? null;
  }

  function hoverAt(clientX: number, clientY: number) {
    if (!chart || !stage || viewMode !== "cluster") {
      tip = null;
      return;
    }
    const [x, y] = localPoint(stage, clientX, clientY);
    const system = systemAt(x, y);
    if (!system) {
      tip = null;
      return;
    }
    const kill = (overlayRows?.kills ?? kills).find((row) => row.systemId === system.id);
    const jump = overlayRows?.jumps.find((row) => row.systemId === system.id);
    const intel = rows.find((row) => !row.clear && row.system.toLowerCase() === system.name.toLowerCase());
    tip = {
      x: clientX,
      y: clientY,
      text: tooltipLine(
        system,
        kill ? { systemId: kill.systemId, ships: kill.ships, pods: kill.pods, npc: kill.npc ?? 0 } : undefined,
        jump,
        intel ? intel.detail : "",
      ),
    };
  }

  function systemAt(x: number, y: number) {
    if (!chart) {
      return null;
    }
    let best: { id: number; distance: number } | null = null;
    for (const system of chart.systems) {
      if (region !== "All New Eden" && system.region !== region) {
        continue;
      }
      const [px, py] = project(camera, system.x, system.y, cssWidth, cssHeight);
      const distance = Math.hypot(px - x, py - y);
      if (distance < 14 && (!best || distance < best.distance)) {
        best = { id: system.id, distance };
      }
    }
    return best ? chart.systems.find((system) => system.id === best?.id) ?? null : null;
  }

  function openMenu(event: MouseEvent) {
    if (!stage || viewMode !== "cluster" || controlTarget(event.target)) {
      return;
    }
    event.preventDefault();
    const [x, y] = localPoint(stage, event.clientX, event.clientY);
    const system = systemAt(x, y);
    menu = system ? { id: system.id, x: event.clientX, y: event.clientY } : null;
  }

  function runMenu(action: MenuAction) {
    const system = chart?.systems.find((item) => item.id === menu?.id);
    menu = null;
    if (!system) {
      return;
    }
    const next = applyMenu(
      {
        origin,
        destination,
        avoided,
        rangeLy,
        view: viewMode,
        region,
        copied: "",
        external: "",
      },
      action,
      system,
    );
    origin = next.origin;
    destination = next.destination;
    avoided = next.avoided;
    rangeLy = next.rangeLy;
    viewMode = next.view;
    if (next.region && next.region !== "All New Eden") {
      region = next.region;
    }
    if (action === "origin" || action === "destination") {
      originTouched = action === "origin" ? true : originTouched;
      routeOpen = true;
    }
    if (action === "copy") {
      void copyName(system.name);
    }
    if (next.external === "zkill") {
      void api.intelOpenZkill(system.id);
    }
    if (next.external === "dotlan") {
      void api.intelOpenDotlan(system.id);
    }
    if (next.view === "region") {
      void loadSchematic(region);
    }
    if (action === "range" || action === "origin") {
      selectedId = system.id;
    }
  }

  function jumpToQuery(event: KeyboardEvent) {
    if (event.key !== "Enter" || !chart) {
      return;
    }
    const exact = chart.systems.find((system) => system.name.toLowerCase() === query.trim().toLowerCase());
    const system = exact ?? suggestSystems(chart.systems, query)[0];
    if (!system) {
      return;
    }
    event.preventDefault();
    query = system.name;
    selectedId = system.id;
    region = "All New Eden";
    viewMode = "cluster";
    aim({ x: system.x, y: system.y, scale: clampScale(focusScale(fitScale), limits) });
    kick();
  }

  async function loadSchematic(name: string) {
    try {
      schematic = await api.intelSchematic(name);
    } catch {
      schematic = null;
    }
  }

  function useSchematic() {
    viewMode = toggleView(viewMode);
    if (viewMode === "region") {
      const selected = chart?.systems.find((system) => system.id === selectedId);
      const next = region !== "All New Eden" ? region : selected?.region ?? regions.find((name) => name !== "All New Eden") ?? "";
      if (next) {
        region = next;
        void loadSchematic(next);
      }
    }
  }

  function chooseCard(card: SchematicCard) {
    if (card.stub) {
      region = card.exitRegion;
      void loadSchematic(card.exitRegion);
      return;
    }
    selectedId = card.id;
    query = card.name;
  }

  function onRegion() {
    if (viewMode === "region" && region !== "All New Eden") {
      void loadSchematic(region);
      return;
    }
    if (chart) {
      aim(fitAll(chart));
    }
  }

  function schematicBox(cards: SchematicCard[]): string {
    let cols = 1;
    let rowsHigh = 1;
    for (const card of cards) {
      cols = Math.max(cols, card.col + 1);
      rowsHigh = Math.max(rowsHigh, card.row + 1);
    }
    return `0 0 ${cols * 168} ${rowsHigh * 52}`;
  }

  function cardPoint(id: number): [number, number] | null {
    const card = schematic?.cards.find((item) => item.id === id);
    if (!card) {
      return null;
    }
    return [card.col * 168 + 84, card.row * 52 + 28];
  }

  function markerFill(card: SchematicCard): string {
    const intel = rows.some((row) => !row.clear && row.system.toLowerCase() === card.name.toLowerCase());
    if (intel) {
      return "#EF4444";
    }
    if (card.station) {
      return "#38BDF8";
    }
    const holder = overlayRows?.sovereignty.find((row) => row.systemId === card.id);
    if (holder) {
      return `hsl(${holder.hue} 70% 55%)`;
    }
    return "#6B7C90";
  }

</script>

<div class="intel map-bleed">
  <h2 class="sr">Intel & Map</h2>
  <div class="map-stage" role="application" aria-label="New Eden map" bind:this={stage}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointerleave={() => { dragging = false; tip = null; }}
    oncontextmenu={openMenu}>
  <canvas bind:this={glCanvas} class="star-map" class:hidden={backend !== "webgl" || viewMode !== "cluster"}></canvas>
  <canvas bind:this={canvas} class="star-map" class:labels={backend === "webgl"} class:hidden={viewMode !== "cluster"}></canvas>
  {#if viewMode === "cluster"}
    {#each chips as chip, index (eachKey(chip.name, index))}
      <button
        type="button"
        class="map-chip"
        class:active={chip.active}
        style={`left:${chip.x}px;top:${chip.y}px`}
        title={`${chip.name} · ${chip.system}`}
        onclick={() => focusCharacter(alts.find((alt) => alt.name === chip.name) ?? null)}
      >
        {#if chip.characterId && !chipPortraits[chip.name]}
          <img
            src={`https://images.evetech.net/characters/${chip.characterId}/portrait?size=64`}
            alt=""
            width="32"
            height="32"
            onerror={() => (chipPortraits = { ...chipPortraits, [chip.name]: true })}
          />
        {:else}
          <span>{chipInitials(chip.name)}</span>
        {/if}
        <span class="chip-name">{chip.name}</span>
      </button>
    {/each}
  {/if}
  {#if focusNote}
    <p class="map-toast" role="status">{focusNote}</p>
  {/if}
  {#if viewMode === "region" && schematic}
    <svg class="schematic" viewBox={schematicBox(schematic.cards)}>
      {#each schematic.links as link, index (eachKey(`${link.fromId}-${link.toId}`, index))}
        {@const from = cardPoint(link.fromId)}
        {@const to = cardPoint(link.toId)}
        {#if from && to}
          <polyline points={elbow(from[0], from[1], to[0], to[1])} fill="none" stroke={link.bridge ? "#38BDF8" : "#8AA0B8"} stroke-dasharray={link.bridge ? "7 4" : undefined} />
        {/if}
      {/each}
      {#each schematic.cards as card, index (eachKey(card.id, index))}
        <g class="schema-card" role="button" tabindex="0" transform={`translate(${card.col * 168 + 8}, ${card.row * 52 + 8})`} onclick={() => chooseCard(card)} onkeydown={(event) => { if (event.key === "Enter") chooseCard(card); }}>
          <rect width="152" height="40" rx="5" />
          <text x="8" y="17">{card.name}</text>
          <text x="8" y="31" class="sub">{card.stub ? card.exitRegion : securityText(card.security)}</text>
          <circle cx="138" cy="20" r="4" fill={markerFill(card)} />
        </g>
      {/each}
    </svg>
  {/if}
  <div class="intel-bar float-bar">
    <input type="search" placeholder="Ctrl+K system" bind:this={searchBox} bind:value={query} onkeydown={jumpToQuery} />
    <select bind:value={region} onchange={() => onRegion()}>
      {#each regions as name, index (eachKey(name, index))}
        <option value={name}>{name}</option>
      {/each}
    </select>
    <label class="check"><input type="checkbox" bind:checked={follow} /> Follow Alt</label>
    <button class="tiny" type="button" onclick={() => (layersOpen = !layersOpen)}>Layers</button>
    {#if layersOpen}
      <label class="check"><input type="checkbox" bind:checked={showGates} /> Gates</label>
      <label class="check"><input type="checkbox" bind:checked={showHostiles} /> Hostiles</label>
      <label class="check"><input type="checkbox" bind:checked={showBridges} /> Ansiblex</label>
      <label class="check"><input type="checkbox" bind:checked={showKills} /> zKill Activity</label>
      <label class="check"><input type="checkbox" bind:checked={showHoles} /> Wormhole chains</label>
    {/if}
    <button class="tiny" type="button" onclick={() => zoomBy(1.12)} aria-label="Zoom in">+</button>
    <button class="tiny" type="button" onclick={() => zoomBy(1 / 1.12)} aria-label="Zoom out">−</button>
    <button class="tiny" type="button" onclick={() => chart && aim(fitAll(chart))}>Zoom to fit</button>
    <button class="tiny" type="button" onclick={resetView}>Reset view</button>
    <button class="tiny" type="button" onclick={focusAlt}>Focus alt</button>
    <button class="tiny" type="button" onclick={useSchematic}>{viewMode === "region" ? "Cluster" : "Region schematic"}</button>
    <select bind:value={overlay} aria-label="Overlay">
      {#each OVERLAYS as item, index (eachKey(item.id, index))}
        <option value={item.id}>{item.label}</option>
      {/each}
    </select>
    <select aria-label="Jump range" value={rangeLy} onchange={(event) => (rangeLy = Number(event.currentTarget.value))}>
      {#each RANGE_OPTIONS as ly, index (eachKey(ly, index))}
        <option value={ly}>{ly === 0 ? "Jump range" : `${ly} LY`}</option>
      {/each}
    </select>
    <button class="tiny" type="button" onclick={() => onhud?.()}>Fly HUD</button>
    {#if backend === "webgl"}<span class="muted">WebGL</span>{:else}<span class="muted">Canvas</span>{/if}
  </div>
    {#if card}
      <aside class="hud">
        <p class="hud-name">{card.name}</p>
        <p class="muted">{card.region} · <span class="sec-dot {bandClass(card.region, card.security)}"></span> {securityText(card.security)}</p>
        {#if card.alts.length === 0}
          <p class="muted">No online alt has a system yet.</p>
        {:else}
          <ul class="hud-list">
            {#each card.alts as alt, index (eachKey(alt.name, index))}
              <li>{alt.name} · {alt.jumps === null ? "no route" : jumpLabel(alt.jumps)}</li>
            {/each}
          </ul>
        {/if}
        {#if card.hits.length > 0}
          <p class="muted">Recent intel</p>
          <ul class="hud-list">
            {#each card.hits as row, index (tickerKey(row, index))}
              <li>{row.clear ? "clr" : "hostile"} · {row.detail}</li>
            {/each}
          </ul>
        {/if}
        {#if showKills}
          <p class="muted">{card.kills} recent ship and pod kills</p>
        {/if}
        <div class="row">
          <button type="button" onclick={() => { origin = card?.name ?? origin; originTouched = true; routeOpen = true; }}>Set Origin</button>
          <button type="button" onclick={() => { destination = card?.name ?? destination; routeOpen = true; }}>Set Destination</button>
        </div>
        <div class="row">
          <button type="button" onclick={() => card && copyName(card.name)}>Copy System Name</button>
          <button type="button" onclick={() => card && api.intelOpenZkill(card.id)}>zKillboard</button>
        </div>
        {#if copied}<p class="muted">Copied.</p>{/if}
      </aside>
    {/if}
    {#if tip}
      <div class="tip" style:left="{tip.x + 14}px" style:top="{tip.y + 14}px">{tip.text}</div>
    {/if}
    {#if menu}
      {@const picked = menu}
      {@const system = chart?.systems.find((item) => item.id === picked.id)}
      {#if system}
        <div class="menu" style:left="{menu.x}px" style:top="{menu.y}px">
          <button type="button" onclick={() => runMenu("origin")}>Set Origin</button>
          <button type="button" onclick={() => runMenu("destination")}>Set Destination</button>
          <button type="button" onclick={() => runMenu("avoid")}>Avoid System</button>
          <button type="button" onclick={() => runMenu("range")}>Show Jump Range (LY)</button>
          <button type="button" onclick={() => runMenu("schematic")}>Open Region Schematic</button>
          <button type="button" onclick={() => runMenu("copy")}>Copy System Name</button>
          <button type="button" onclick={() => runMenu("zkill")}>Open on zKillboard</button>
          <button type="button" onclick={() => runMenu("dotlan")}>Open on DOTLAN</button>
        </div>
      {/if}
    {/if}
  </div>
  {#if killError && showKills}<p class="muted">{killError}</p>{/if}

  <section class="route-bar">
    <button type="button" class="tiny" onclick={() => (routeOpen = !routeOpen)}>{routeOpen ? "Hide route" : "Route"}</button>
    {#if routeOpen}
      <div class="route-fields">
        <label>Origin
          <input type="text" bind:value={origin} oninput={() => (originTouched = true)} placeholder="System" />
        </label>
        {#if originChoices.length > 0 && originTouched}
          <ul class="suggest">
            {#each originChoices as system, index (eachKey(system.id, index))}
              <li><button type="button" onclick={() => { origin = system.name; originTouched = true; }}>{system.name}</button></li>
            {/each}
          </ul>
        {/if}
        <label>Destination
          <input type="text" bind:value={destination} placeholder="System" />
        </label>
        {#if destinationChoices.length > 0}
          <ul class="suggest">
            {#each destinationChoices as system, index (eachKey(system.id, index))}
              <li><button type="button" onclick={() => (destination = system.name)}>{system.name}</button></li>
            {/each}
          </ul>
        {/if}
        <label>Mode
          <select bind:value={mode}>
            <option value="shortest">Shortest</option>
            <option value="safer">Safer / High-Sec</option>
            <option value="avoid">Avoid Hostile Intel Systems</option>
          </select>
        </label>
        <button type="button" class="primary" onclick={planRoute}>Plan</button>
      </div>
      {#if avoided.length > 0}
        <ul class="hud-list">
          {#each avoided as name, index (eachKey(name, index))}
            <li>Avoid {name} <button type="button" class="tiny" onclick={() => (avoided = avoided.filter((item) => item !== name))}>Remove</button></li>
          {/each}
        </ul>
      {/if}
      {#if planError}<p class="muted">{planError}</p>{/if}
      {#if plan && !plan.error}
        <p>{jumpLabel(plan.jumps)}</p>
        <ol class="route-steps">
          {#each plan.hops as hop, index (eachKey(hop.systemId, index))}
            <li>
              <span class="sec-dot {bandClass(hop.region, hop.security)}"></span>
              {stepText(hop)}
            </li>
          {/each}
        </ol>
      {/if}
    {/if}
  </section>

  <details class="fold" bind:open={bridgesOpen}>
    <summary>Ansiblex jump bridges</summary>
    <textarea bind:value={bridgePaste} rows="3" placeholder="Jita » Perimeter"></textarea>
    <div class="row">
      <button type="button" onclick={addBridges}>Add bridges</button>
      <button type="button" onclick={syncFromEsi}>Sync from ESI</button>
    </div>
    {#if bridgeNote}<p class="muted">{bridgeNote}</p>{/if}
    {#if bridges.length === 0}
      <p class="muted">No bridges saved on this computer.</p>
    {:else}
      <ul class="hud-list">
        {#each bridges as bridge, index (eachKey(`${bridge.fromId}-${bridge.toId}`, index))}
          <li>
            {bridge.fromName} » {bridge.toName}
            <span class="muted">{bridge.source === "esi" ? "ESI" : "Manual"}</span>
            <button type="button" class="tiny" onclick={() => dropBridge(bridge)}>Remove</button>
          </li>
        {/each}
      </ul>
    {/if}
  </details>

  <details class="fold">
    <summary>Wormhole chains</summary>
    <p class="muted">Off until you add your own chain server. The token stays in the OS keychain.</p>
    <label class="check"><input type="checkbox" bind:checked={holeEnabled} /> Enabled</label>
    <input type="url" bind:value={holeUrl} placeholder="https://chains.example.com" />
    <input type="password" bind:value={holeToken} placeholder="Optional token" autocomplete="off" />
    <div class="row">
      <button type="button" onclick={saveHoles}>Save chains</button>
      <button type="button" onclick={clearHoleToken}>Clear token</button>
    </div>
    {#if holeError}<p class="muted">{holeError}</p>{/if}
    {#if holes && holes.jumps.length > 0}
      <ul class="hud-list">
        {#each holes.jumps as jump, index (eachKey(`${jump.fromName}-${jump.toName}`, index))}
          <li>{jump.fromName} » {jump.toName}{jump.name ? ` · ${jump.name}` : ""}</li>
        {/each}
      </ul>
    {/if}
  </details>

  <details class="fold" bind:open={tickerOpen}>
  <summary>Intel ticker</summary>
  <div class="intel-drawer">
    <section>
      <h2>Intel Ticker (Live)</h2>
      {#if rows.length === 0}
        <p class="muted">No intel lines yet.</p>
      {:else}
        <ul class="ticker">
          {#each rows as row, index (tickerKey(row, index))}
            <li class:clear={row.clear} class:hot={row.jumps !== null && row.jumps <= (rules?.maxJumps ?? 5)}>
              <span class="jump">{row.clear ? "clr" : row.jumps === null ? "—" : `${row.jumps}j`}</span>
              {row.history ? "history · " : ""}{row.system} · {row.detail} · {age(row.at)}
            </li>
          {/each}
        </ul>
      {/if}
    </section>
    <section>
      <h2>Alert Rules</h2>
      {#if rules}
        <label class="check">Within
          <input class="jumps" type="number" min="0" max="30" value={rules.maxJumps} onchange={(event) => toggleRule({ maxJumps: Number(event.currentTarget.value) })} />
          jumps
        </label>
        <label class="check"><input type="checkbox" checked={rules.capitals} onchange={(event) => toggleRule({ capitals: event.currentTarget.checked })} /> Capitals</label>
        <label class="check"><input type="checkbox" checked={rules.cyno} onchange={(event) => toggleRule({ cyno: event.currentTarget.checked })} /> Cyno</label>
        <label class="check"><input type="checkbox" checked={rules.sound} onchange={(event) => toggleRule({ sound: event.currentTarget.checked })} /> Sound</label>
        <label class="check"><input type="checkbox" checked={rules.notify} onchange={(event) => toggleRule({ notify: event.currentTarget.checked })} /> Desktop notification</label>
        {#each rules.channels ?? [] as channel, index (eachKey(channel.name, index))}
          <label class="check">{channel.name}
            <input type="checkbox" checked={channel.watch} onchange={(event) => setChannel(channel.name, event.currentTarget.checked, channel.alert)} /> Watch
            <input type="checkbox" checked={channel.alert} onchange={(event) => setChannel(channel.name, channel.watch, event.currentTarget.checked)} /> Alert
          </label>
        {/each}
      {:else}
        <p class="muted">Rules load with the watcher.</p>
      {/if}
    </section>
  </div>
  </details>
</div>
