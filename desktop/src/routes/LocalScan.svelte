<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import {
    api,
    type DscanReport,
    type IntelAlt,
    type PilotAffiliation,
  } from "../lib/api";
  import { eachKey } from "../lib/each-key";
  import { nextScanId, pushScan, type ScanEntry } from "../lib/scan-ui";
  import { reportError } from "../lib/trouble";

  let { alts = [] }: { alts?: IntelAlt[] } = $props();

  let draft = $state("");
  let box = $state<HTMLTextAreaElement | null>(null);
  let watching = $state(false);
  let note = $state("");
  let report = $state<DscanReport | null>(null);
  let pilots = $state<PilotAffiliation[]>([]);
  let history = $state<ScanEntry[]>([]);
  let selected = $state(0);
  let snapshots = $state<Record<number, { report: DscanReport | null; pilots: PilotAffiliation[] }>>({});

  onMount(() => {
    const stops: Array<() => void> = [];
    void listen<ScanCapture>("scan-capture", (event) => {
      applyCapture(event.payload);
    }).then((unlisten) => {
      stops.push(unlisten);
    }).catch(() => {});
    void listen<string>("scan-fault", (event) => {
      note = event.payload;
      reportError("Clipboard watch", event.payload, null);
    }).then((unlisten) => {
      stops.push(unlisten);
    }).catch(() => {});
    return () => {
      for (const stop of stops) {
        stop();
      }
    };
  });

  type ScanCapture =
    | { kind: "dscan"; report: DscanReport }
    | { kind: "local"; names: string[] }
    | { kind: "unknown" };

  async function pasteNow() {
    note = "";
    try {
      const text = await api.scanReadClipboard();
      if (!text.trim()) {
        note = "The clipboard is empty.";
        return;
      }
      draft = text;
      await submit(text);
    } catch (error) {
      note = error instanceof Error ? error.message : "Clipboard read failed.";
    }
  }

  async function submit(text: string) {
    const body = text.trim() ? text : (box?.value ?? draft);
    if (!body.trim()) {
      note = "Paste a D-scan or local list first.";
      return;
    }
    note = "";
    try {
      const parsed = await api.scanParse(body);
      applyCapture(parsed);
    } catch (error) {
      note = error instanceof Error ? error.message : "Analyze failed.";
    }
  }

  function applyCapture(parsed: ScanCapture) {
    if (parsed.kind === "unknown") {
      note = "That clipboard text is not a D-scan or a local list.";
      return;
    }
    if (parsed.kind === "dscan") {
      report = parsed.report;
      pilots = [];
      const entry = remember("dscan", "D-Scan", parsed.report.summary);
      snapshots = { ...snapshots, [entry.id]: { report: parsed.report, pilots: [] } };
      return;
    }
    report = null;
    const entry = remember("local", "Local", `${parsed.names.length} pilots`);
    const id = entry.id;
    const unresolved = parsed.names.map((name) => blankPilot(name));
    snapshots = { ...snapshots, [id]: { report: null, pilots: unresolved } };
    pilots = unresolved;
    void api.scanResolve(parsed.names).then((view) => {
      snapshots = { ...snapshots, [id]: { report: null, pilots: view.pilots } };
      if (selected === id) {
        pilots = view.pilots;
        note = view.error ?? "";
      }
    }).catch(() => {
      if (selected === id) {
        note = "ESI is offline. Names are shown without corporation.";
        pilots = unresolved;
      }
    });
  }

  function blankPilot(name: string): PilotAffiliation {
    return {
      name,
      characterId: null,
      corporationId: null,
      corporation: null,
      allianceId: null,
      alliance: null,
      hostile: false,
    };
  }

  function remember(kind: "dscan" | "local", title: string, summary: string): ScanEntry {
    const entry = { id: nextScanId(history), kind, title, summary };
    history = pushScan(history, entry);
    selected = entry.id;
    return entry;
  }

  function showSaved(id: number) {
    const saved = snapshots[id];
    selected = id;
    if (!saved) {
      return;
    }
    report = saved.report;
    pilots = saved.pilots;
    note = "";
  }

  async function toggleWatch() {
    const next = !watching;
    try {
      const status = await api.scanWatch(next);
      watching = status.enabled;
      note = status.error ?? "";
      if (status.error) {
        reportError("Clipboard watch", status.error, null);
      }
    } catch (error) {
      watching = false;
      note = error instanceof Error ? error.message : "Clipboard watch could not start.";
    }
  }

  function onPaste(event: ClipboardEvent) {
    const text = event.clipboardData?.getData("text") || event.clipboardData?.getData("text/plain") || "";
    if (text.trim()) {
      event.preventDefault();
      draft = text;
      void submit(text);
      return;
    }
    // WebView2 often leaves clipboardData empty and inserts the text itself.
    setTimeout(() => {
      const live = box?.value ?? draft;
      if (live.trim()) {
        draft = live;
        void submit(live);
      }
    }, 0);
  }

  function groups(rows: PilotAffiliation[]): { label: string; rows: PilotAffiliation[] }[] {
    const buckets = new Map<string, PilotAffiliation[]>();
    for (const pilot of rows) {
      const label = pilot.alliance || pilot.corporation || "Unresolved";
      const list = buckets.get(label) ?? [];
      list.push(pilot);
      buckets.set(label, list);
    }
    return [...buckets.entries()].map(([label, list]) => ({ label, rows: list }));
  }
</script>

<section class="card scan">
  <h2>Local & D-Scan</h2>
  <p class="muted">Paste an EVE D-scan or local list. Nothing is read from memory. Clipboard watch stays off until you turn it on.</p>
  <div class="row">
    <button type="button" class="primary" onclick={pasteNow}>Paste</button>
    <button type="button" onclick={() => submit(box?.value ?? draft)}>Analyze</button>
    <button type="button" class:current={watching} aria-pressed={watching} onclick={toggleWatch}>
      {watching ? "Clipboard watch on" : "Clipboard watch"}
    </button>
  </div>
  {#if watching}
    <p class="muted">Watching the clipboard. Copy a D-scan or local list in EVE.</p>
  {/if}
  <textarea rows="4" placeholder="Ctrl+V a D-scan or local list" bind:this={box} bind:value={draft} onpaste={onPaste}></textarea>
  {#if note}<p class="muted">{note}</p>{/if}

  {#if history.length > 0}
    <ul class="hud-list">
      {#each history as entry, index (eachKey(entry.id, index))}
        <li>
          <button type="button" class="linkish" aria-current={selected === entry.id} onclick={() => showSaved(entry.id)}>
            {entry.title} · {entry.summary}
          </button>
        </li>
      {/each}
    </ul>
  {/if}

  {#if report}
    <p>{report.summary}</p>
    <p class="muted">{report.onGrid} on grid · {report.offGrid} off grid</p>
    <button type="button" onclick={() => navigator.clipboard.writeText(report?.summary ?? "")}>Copy summary</button>
    <ul class="class-list">
      {#each report.classes as row, index (eachKey(row.className, index))}
        <li>
          {@render hullMark(row.className)}
          <span>{row.className}</span>
          <span class="muted">{row.count}</span>
        </li>
      {/each}
    </ul>
  {/if}

  {#if pilots.length > 0}
    {#each groups(pilots) as group, index (eachKey(group.label, index))}
      <h3>{group.label} · {group.rows.length}</h3>
      <ul class="hud-list">
        {#each group.rows as pilot, index (eachKey(pilot.name, index))}
          <li>
            {pilot.name}
            {#if pilot.corporation}<span class="muted"> · {pilot.corporation}</span>{/if}
            {#if pilot.hostile}<span class="badge hostile">Hostile</span>{/if}
            {#if pilot.characterId}
              <button type="button" class="tiny" onclick={() => api.scanOpen("character", pilot.characterId ?? 0)}>zKill</button>
            {/if}
            {#if pilot.corporationId}
              <button type="button" class="tiny" onclick={() => api.scanOpen("corporation", pilot.corporationId ?? 0)}>Corp</button>
            {/if}
            {#if pilot.allianceId}
              <button type="button" class="tiny" onclick={() => api.scanOpen("alliance", pilot.allianceId ?? 0)}>Alliance</button>
            {/if}
          </li>
        {/each}
      </ul>
    {/each}
  {/if}

  <h3>Log locals</h3>
  <p class="muted">These names come from local chat logs, not the clipboard.</p>
  {#if alts.length === 0}
    <p class="muted">No local logs yet.</p>
  {:else}
    <ul class="alt-list">
      {#each alts as alt, index (eachKey(alt.name, index))}
        <li>{alt.name} · {alt.systemName || "unknown"}{alt.ship ? ` · ${alt.ship}` : ""}</li>
      {/each}
    </ul>
  {/if}
</section>

{#snippet hullMark(className: string)}
  <svg class="bracket" viewBox="0 0 18 18" aria-hidden="true">
    <path d="M1.5 6.5V1.5H6.5M11.5 1.5H16.5V6.5M16.5 11.5V16.5H11.5M6.5 16.5H1.5V11.5" fill="none" stroke="currentColor" stroke-width="1.3" />
    {#if className === "Capitals"}
      <rect x="6" y="6" width="6" height="6" fill="none" stroke="currentColor" stroke-width="1.2" />
    {:else if className === "Battleships"}
      <path d="M9 5.2V12.8M5.2 9H12.8" stroke="currentColor" stroke-width="1.2" />
    {:else if className === "Battlecruisers"}
      <path d="M5.5 9H12.5" stroke="currentColor" stroke-width="1.4" />
    {:else if className === "Cruisers"}
      <circle cx="9" cy="9" r="2.2" fill="none" stroke="currentColor" stroke-width="1.2" />
    {:else if className === "Destroyers"}
      <circle cx="6.5" cy="9" r="0.9" fill="currentColor" />
      <circle cx="11.5" cy="9" r="0.9" fill="currentColor" />
    {:else if className === "Frigates"}
      <circle cx="9" cy="9" r="1.1" fill="currentColor" />
    {:else if className === "Industrial"}
      <rect x="5.5" y="6.5" width="7" height="5" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="1.4 1.1" />
    {:else if className === "Structures"}
      <rect x="6.2" y="6.2" width="5.6" height="5.6" fill="currentColor" />
    {:else if className === "Capsules"}
      <circle cx="9" cy="9" r="2.4" fill="none" stroke="currentColor" stroke-width="1" />
    {/if}
  </svg>
{/snippet}

<style>
  .bracket {
    width: 18px;
    height: 18px;
    color: #38bdf8;
    margin-right: 0.35rem;
    vertical-align: middle;
  }
  .badge.hostile { border-color: #ef4444; color: #ef4444; margin-left: 0.35rem; }
  .class-list { list-style: none; padding: 0; }
</style>
