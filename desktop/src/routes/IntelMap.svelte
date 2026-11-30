<script lang="ts">
  import { onMount } from "svelte";
  import { eachKey, tickerKey } from "../lib/each-key";
  import {
    api,
    type AlertRules,
    type IntelAlt,
    type MapChart,
    type TickerRow,
  } from "../lib/api";

  let {
    alts,
    ticker,
    rules,
    onrules,
  }: {
    alts: IntelAlt[];
    ticker: TickerRow[];
    rules: AlertRules | null;
    onrules: (rules: AlertRules) => void;
  } = $props();

  let chart = $state<MapChart | null>(null);
  let query = $state("");
  let region = $state("All New Eden");
  let follow = $state(true);
  let showGates = $state(true);
  let showHostiles = $state(true);
  let layersOpen = $state(false);
  let canvas = $state<HTMLCanvasElement | null>(null);

  const rows = $derived((ticker ?? []).filter((row) => row && typeof row.system === "string"));

  const regions = $derived.by(() => {
    const names = new Set<string>();
    for (const system of chart?.systems ?? []) {
      names.add(system.region);
    }
    return ["All New Eden", ...[...names].sort()];
  });

  onMount(() => {
    void api.intelMap().then((loaded) => {
      chart = loaded;
    }).catch(() => {
      chart = null;
    });
  });

  $effect(() => {
    draw(chart, canvas, alts, ticker, query, region, follow, showGates, showHostiles);
  });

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

  function draw(
    loaded: MapChart | null,
    surface: HTMLCanvasElement | null,
    pilots: IntelAlt[],
    rows: TickerRow[],
    needleText: string,
    regionName: string,
    followAlt: boolean,
    gates: boolean,
    hostiles: boolean,
  ) {
    if (!surface || !loaded || !Array.isArray(loaded.systems) || !Array.isArray(loaded.links)) {
      return;
    }
    const context = surface.getContext("2d");
    if (!context) {
      return;
    }
    const width = surface.width;
    const height = surface.height;
    context.clearRect(0, 0, width, height);
    context.fillStyle = "#090C12";
    context.fillRect(0, 0, width, height);
    const visible = loaded.systems.filter((system) => regionName === "All New Eden" || system.region === regionName);
    if (visible.length === 0) {
      return;
    }
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const system of visible) {
      minX = Math.min(minX, system.x);
      minY = Math.min(minY, system.y);
      maxX = Math.max(maxX, system.x);
      maxY = Math.max(maxY, system.y);
    }
    const focus = followAlt ? pilots.find((alt) => alt.systemId !== null) : undefined;
    const focusPoint = focus ? loaded.systems.find((system) => system.id === focus.systemId) : undefined;
    const span = Math.max(maxX - minX, maxY - minY, 0.001);
    const project = (x: number, y: number): [number, number] => {
      const px = 24 + ((x - minX) / span) * (width - 48);
      const py = height - 24 - ((y - minY) / span) * (height - 48);
      if (!focusPoint) {
        return [px, py];
      }
      const cx = 24 + ((focusPoint.x - minX) / span) * (width - 48);
      const cy = height - 24 - ((focusPoint.y - minY) / span) * (height - 48);
      return [width / 2 + (px - cx) * 0.35, height / 2 + (py - cy) * 0.35];
    };
    const at = new Map(visible.map((system) => [system.id, project(system.x, system.y)] as const));
    if (gates) {
      context.strokeStyle = "#1B2432";
      context.lineWidth = 1;
      for (const [from, to] of loaded.links) {
        const a = at.get(from);
        const b = at.get(to);
        if (!a || !b) {
          continue;
        }
        context.beginPath();
        context.moveTo(a[0], a[1]);
        context.lineTo(b[0], b[1]);
        context.stroke();
      }
    }
    const needle = needleText.trim().toLowerCase();
    for (const system of visible) {
      const point = at.get(system.id);
      if (!point) {
        continue;
      }
      context.fillStyle = system.region === "Pochven" ? "#A78BFA" : system.security >= 0.5 ? "#38BDF8" : system.security > 0 ? "#F59E0B" : "#EF4444";
      const hit = needle.length > 0 && (system.name.toLowerCase().includes(needle) || system.region.toLowerCase().includes(needle));
      context.globalAlpha = needle.length === 0 || hit ? 0.95 : 0.2;
      context.beginPath();
      context.arc(point[0], point[1], hit ? 3.2 : 1.4, 0, Math.PI * 2);
      context.fill();
    }
    context.globalAlpha = 1;
    if (hostiles) {
      const now = Date.now() / 1000;
      for (const row of rows) {
        if (row.clear) {
          continue;
        }
        const system = loaded.systems.find((item) => item.name === row.system);
        const point = system ? at.get(system.id) : undefined;
        if (!point) {
          continue;
        }
        const ageSeconds = Math.max(0, now - row.at);
        context.globalAlpha = Math.max(0.15, 1 - ageSeconds / 900);
        context.strokeStyle = "#EF4444";
        context.lineWidth = 1;
        context.beginPath();
        context.arc(point[0], point[1], 6, 0, Math.PI * 2);
        context.stroke();
      }
      context.globalAlpha = 1;
    }
    for (const alt of pilots) {
      const system = loaded.systems.find((item) => item.id === alt.systemId);
      const point = system ? at.get(system.id) : undefined;
      if (!point) {
        continue;
      }
      context.strokeStyle = "#38BDF8";
      context.lineWidth = 2;
      context.beginPath();
      context.arc(point[0], point[1], 7, 0, Math.PI * 2);
      context.stroke();
    }
  }
</script>

<div class="intel">
  <h2>Intel & Map</h2>
  <div class="intel-bar">
    <input type="search" placeholder="System or region" bind:value={query} />
    <select bind:value={region}>
      {#each regions as name, index (eachKey(name, index))}
        <option value={name}>{name}</option>
      {/each}
    </select>
    <label class="check"><input type="checkbox" bind:checked={follow} /> Follow Alt</label>
    <button class="tiny" onclick={() => (layersOpen = !layersOpen)}>Layers</button>
    {#if layersOpen}
      <label class="check"><input type="checkbox" bind:checked={showGates} /> Gates</label>
      <label class="check"><input type="checkbox" bind:checked={showHostiles} /> Hostiles</label>
    {/if}
  </div>
  <canvas bind:this={canvas} class="star-map" width="900" height="460"></canvas>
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
