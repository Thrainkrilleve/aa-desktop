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
    type RoutePlan,
    type SystemCard,
    type TickerRow,
    type WormholeJump,
    type WormholeView,
  } from "../lib/api";
  import { canvasPixels, pointerToCanvas } from "../lib/canvas-size";
  import { eachKey, tickerKey } from "../lib/each-key";
  import {
    bandClass,
    bandColor,
    clampScale,
    fitCamera,
    focusScale,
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
  }: {
    alts: IntelAlt[];
    ticker: TickerRow[];
    rules: AlertRules | null;
    onrules: (rules: AlertRules) => void;
    signedIn?: boolean;
    onhud?: () => void;
    onroute?: (nextHop: string) => void;
    onplace?: (security: number, region: string) => void;
  } = $props();

  let chart = $state<MapChart | null>(null);
  let query = $state("");
  let region = $state("All New Eden");
  let follow = $state(false);
  let showGates = $state(true);
  let showHostiles = $state(true);
  let showBridges = $state(true);
  let showKills = $state(false);
  let showHoles = $state(false);
  let layersOpen = $state(false);
  let routeOpen = $state(true);
  let bridgesOpen = $state(false);
  let canvas = $state<HTMLCanvasElement | null>(null);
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
      camera = framed;
    }).catch(() => {
      chart = null;
    });
    void api.intelBridges(null).then((loaded) => {
      bridges = loaded;
    }).catch(() => {});
    void api.intelWormholes(null).then(applyHoles).catch(() => {});
    const surface = canvas;
    const wheel = (event: WheelEvent) => {
      if (!surface) {
        return;
      }
      event.preventDefault();
      const [x, y] = localPoint(surface, event.clientX, event.clientY);
      camera = zoomAt(camera, x, y, cssWidth, cssHeight, event.deltaY < 0 ? 1.12 : 1 / 1.12, limits);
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
    return () => {
      surface?.removeEventListener("wheel", wheel);
      observer.disconnect();
      clearInterval(beat);
    };
  });

  $effect(() => {
    if (!follow || !chart) {
      return;
    }
    const alt = alts.find((item) => item.systemId !== null);
    const id = alt?.systemId ?? 0;
    if (!id || id === followedId) {
      return;
    }
    followedId = id;
    const system = chart.systems.find((item) => item.id === id);
    if (system) {
      camera = { x: system.x, y: system.y, scale: clampScale(focusScale(fitScale), limits) };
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
    draw();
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
    camera = zoomAt(camera, cssWidth / 2, cssHeight / 2, cssWidth, cssHeight, factor, limits);
  }

  $effect(() => {
    const next = plan && !plan.error && plan.hops.length > 1 ? plan.hops[1].name : "";
    onroute?.(next);
  });

  $effect(() => {
    const alt = alts.find((item) => item.systemId !== null) ?? alts[0];
    const system = chart?.systems.find((item) => item.id === alt?.systemId);
    onplace?.(system?.security ?? 0, system?.region ?? "");
  });

  function resetView() {
    region = "All New Eden";
    if (chart) {
      camera = frame(chart, "All New Eden");
    }
  }

  function focusAlt() {
    const alt = alts.find((item) => item.systemId !== null);
    const system = chart?.systems.find((item) => item.id === alt?.systemId);
    if (!system) {
      return;
    }
    follow = true;
    followedId = system.id;
    camera = { x: system.x, y: system.y, scale: clampScale(focusScale(fitScale), limits) };
  }

  function applyCanvasSize() {
    if (!canvas || !stage) {
      return;
    }
    const box = canvasPixels(stage.clientWidth, stage.clientHeight || 420, window.devicePixelRatio || 1);
    cssWidth = box.cssWidth;
    cssHeight = box.cssHeight;
    dpr = box.dpr;
    if (canvas.width !== box.width || canvas.height !== box.height) {
      canvas.width = box.width;
      canvas.height = box.height;
    }
  }

  function localPoint(surface: HTMLCanvasElement, clientX: number, clientY: number): [number, number] {
    const rect = surface.getBoundingClientRect();
    return pointerToCanvas(clientX, clientY, rect.left, rect.top, rect.width, rect.height, cssWidth, cssHeight);
  }

  let dragging = false;
  let moved = 0;
  let lastX = 0;
  let lastY = 0;

  function down(event: PointerEvent) {
    if (!canvas) {
      return;
    }
    dragging = true;
    moved = 0;
    [lastX, lastY] = localPoint(canvas, event.clientX, event.clientY);
    canvas.setPointerCapture(event.pointerId);
  }

  function move(event: PointerEvent) {
    if (!dragging || !canvas) {
      return;
    }
    const [x, y] = localPoint(canvas, event.clientX, event.clientY);
    const dx = x - lastX;
    const dy = y - lastY;
    moved += Math.abs(dx) + Math.abs(dy);
    lastX = x;
    lastY = y;
    camera = panBy(camera, dx, dy);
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
      const [px, py] = project(camera, system.x, system.y, canvas.width, canvas.height);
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
      plan = await api.intelPlan(origin, destination, mode);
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

  function toggleRule(patch: Partial<AlertRules>) {
    if (!rules) {
      return;
    }
    onrules({ ...rules, ...patch });
  }

  function draw() {
    const surface = canvas;
    const loaded = chart;
    if (!surface || !loaded || !Array.isArray(loaded.systems) || !Array.isArray(loaded.links)) {
      return;
    }
    const context = surface.getContext("2d");
    if (!context) {
      return;
    }
    applyCanvasSize();
    context.setTransform(dpr, 0, 0, dpr, 0, 0);
    context.imageSmoothingEnabled = true;
    context.lineCap = "round";
    context.lineJoin = "round";
    const width = cssWidth;
    const height = cssHeight;
    context.clearRect(0, 0, width, height);
    context.fillStyle = "#090C12";
    context.fillRect(0, 0, width, height);
    const point = new Map<number, [number, number]>();
    const byId = new Map(loaded.systems.map((system) => [system.id, system] as const));
    const byName = new Map(loaded.systems.map((system) => [system.name.toLowerCase(), system] as const));
    for (const system of loaded.systems) {
      if (region !== "All New Eden" && system.region !== region) {
        continue;
      }
      point.set(system.id, project(camera, system.x, system.y, width, height));
    }
    const onScreen = (pair: [number, number] | undefined) =>
      !!pair && pair[0] >= -30 && pair[1] >= -30 && pair[0] <= width + 30 && pair[1] <= height + 30;
    if (showGates) {
      context.strokeStyle = "#1B2432";
      context.lineWidth = 1;
      context.setLineDash([]);
      for (const [from, to] of loaded.links) {
        const a = point.get(from);
        const b = point.get(to);
        if (!onScreen(a) && !onScreen(b)) {
          continue;
        }
        if (!a || !b) {
          continue;
        }
        context.beginPath();
        context.moveTo(a[0], a[1]);
        context.lineTo(b[0], b[1]);
        context.stroke();
      }
    }
    if (showBridges) {
      context.strokeStyle = "#38BDF8";
      context.lineWidth = 1.4;
      context.setLineDash([7, 4]);
      for (const bridge of bridges) {
        const a = point.get(bridge.fromId);
        const b = point.get(bridge.toId);
        if (!a || !b) {
          continue;
        }
        context.beginPath();
        context.moveTo(a[0], a[1]);
        context.lineTo(b[0], b[1]);
        context.stroke();
      }
      context.setLineDash([]);
    }
    if (showHoles && holes) {
      context.strokeStyle = "#A78BFA";
      context.setLineDash([2, 4]);
      for (const jump of holes.jumps) {
        const from = byName.get(jump.fromName.toLowerCase());
        const to = byName.get(jump.toName.toLowerCase());
        const a = from ? point.get(from.id) : undefined;
        const b = to ? point.get(to.id) : undefined;
        if (!a || !b) {
          continue;
        }
        context.beginPath();
        context.moveTo(a[0], a[1]);
        context.lineTo(b[0], b[1]);
        context.stroke();
      }
      context.setLineDash([]);
    }
    if (plan && !plan.error) {
      context.lineWidth = 2.4;
      context.strokeStyle = "#38BDF8";
      context.shadowColor = "#38BDF8";
      context.shadowBlur = 8;
      for (let index = 1; index < plan.hops.length; index += 1) {
        const previous = byId.get(plan.hops[index - 1].systemId);
        const next = byId.get(plan.hops[index].systemId);
        const a = previous ? point.get(previous.id) : undefined;
        const b = next ? point.get(next.id) : undefined;
        if (!a || !b) {
          continue;
        }
        context.setLineDash(plan.hops[index].bridge ? [7, 4] : []);
        context.beginPath();
        context.moveTo(a[0], a[1]);
        context.lineTo(b[0], b[1]);
        context.stroke();
      }
      context.setLineDash([]);
      context.shadowBlur = 0;
    }
    const needle = query.trim().toLowerCase();
    const labelGrid = new Set<string>();
    for (const system of loaded.systems) {
      const at = point.get(system.id);
      if (!onScreen(at) || !at) {
        continue;
      }
      context.fillStyle = bandColor(system.region, system.security);
      const hit = needle.length > 0 && (system.name.toLowerCase().includes(needle) || system.region.toLowerCase().includes(needle));
      context.globalAlpha = needle.length === 0 || hit ? 0.95 : 0.18;
      context.beginPath();
      context.arc(at[0], at[1], hit || system.id === selectedId ? 3.2 : 1.5, 0, Math.PI * 2);
      context.fill();
      if (showSystemNames(camera.scale, fitScale)) {
        const cell = `${Math.floor(at[0] / 52)}:${Math.floor(at[1] / 16)}`;
        const important = system.id === selectedId || hit;
        if (important || !labelGrid.has(cell)) {
          labelGrid.add(cell);
          context.globalAlpha = 0.9;
          context.fillStyle = "#E7EDF5";
          context.font = "11px Segoe UI, sans-serif";
          context.fillText(system.name, at[0] + 4, at[1] - 4);
        }
      }
    }
    context.globalAlpha = 1;
    if (showRegionNames(camera.scale, fitScale)) {
      context.fillStyle = "#9AABBE";
      context.font = "12px Segoe UI, sans-serif";
      for (const center of centers) {
        if (region !== "All New Eden" && center.name !== region) {
          continue;
        }
        const at = project(camera, center.x, center.y, width, height);
        if (!onScreen(at)) {
          continue;
        }
        context.fillText(center.name, at[0], at[1]);
      }
    }
    if (showHostiles) {
      const now = Date.now() / 1000;
      for (const row of rows) {
        if (row.clear) {
          continue;
        }
        const system = byName.get(row.system.toLowerCase());
        const at = system ? point.get(system.id) : undefined;
        if (!at) {
          continue;
        }
        const ageSeconds = Math.max(0, now - row.at);
        context.globalAlpha = Math.max(0.15, 1 - ageSeconds / 900);
        context.strokeStyle = "#EF4444";
        context.shadowColor = "#EF4444";
        context.shadowBlur = 6;
        context.lineWidth = 1;
        context.beginPath();
        context.arc(at[0], at[1], 6, 0, Math.PI * 2);
        context.stroke();
      }
      context.globalAlpha = 1;
      context.shadowBlur = 0;
    }
    if (showKills) {
      const wobble = 1 + (pulse % 2) * 1.5;
      for (const count of kills) {
        const at = point.get(count.systemId);
        if (!at) {
          continue;
        }
        const total = count.ships + count.pods;
        context.globalAlpha = 0.55;
        context.strokeStyle = "#F59E0B";
        context.lineWidth = 1;
        context.beginPath();
        context.arc(at[0], at[1], 5 + Math.min(10, Math.log2(total + 1) * 2) + wobble, 0, Math.PI * 2);
        context.stroke();
      }
      context.globalAlpha = 1;
    }
    for (const alt of alts) {
      const at = alt.systemId === null ? undefined : point.get(alt.systemId);
      if (!at) {
        continue;
      }
      context.strokeStyle = "#38BDF8";
      context.shadowColor = "#38BDF8";
      context.shadowBlur = 8;
      context.lineWidth = 2;
      context.beginPath();
      context.arc(at[0], at[1], 7, 0, Math.PI * 2);
      context.stroke();
    }
    context.shadowBlur = 0;
    if (selectedId !== null) {
      const at = point.get(selectedId);
      if (at) {
        context.strokeStyle = "#E7EDF5";
        context.lineWidth = 1.5;
        context.beginPath();
        context.arc(at[0], at[1], 9, 0, Math.PI * 2);
        context.stroke();
      }
    }
  }
</script>

<div class="intel">
  <h2>Intel & Map</h2>
  <div class="intel-bar">
    <input type="search" placeholder="System or region" bind:value={query} />
    <select bind:value={region} onchange={() => chart && (camera = fitAll(chart))}>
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
    <button class="tiny" type="button" onclick={() => chart && (camera = fitAll(chart))}>Zoom to fit</button>
    <button class="tiny" type="button" onclick={resetView}>Reset view</button>
    <button class="tiny" type="button" onclick={focusAlt}>Focus alt</button>
    <button class="tiny" type="button" onclick={() => onhud?.()}>Fly HUD</button>
  </div>
  <div class="map-stage" bind:this={stage}>
    <canvas bind:this={canvas} class="star-map" onpointerdown={down} onpointermove={move} onpointerup={up} onpointerleave={up}></canvas>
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
              {row.system} · {row.detail} · {age(row.at)}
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
      {:else}
        <p class="muted">Rules load with the watcher.</p>
      {/if}
    </section>
  </div>
</div>
