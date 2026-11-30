<script lang="ts">
  import type { IntelAlt, IntelHealth, LinkedCharacter, ModuleView, PilotstatsReply, RecentResult, SessionView, TickerRow, WatchView } from "../lib/api";
  import { altBadges } from "../lib/alt-status";
  import { formatCount, formatIsk } from "../lib/numbers";
  import { alertSummary, sparkline, sparkPoints } from "../lib/overview";
  import { loadCall, record, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let {
    session,
    modules,
    watch,
    alts = [],
    ticker = [],
    intel = null,
    oncharacter,
    onupload,
    onapprove,
    onsession,
    onlocate,
    onmap,
    onuploads,
  }: {
    session: SessionView | null;
    modules: ModuleView[];
    watch: WatchView | null;
    alts?: IntelAlt[];
    ticker?: TickerRow[];
    intel?: IntelHealth | null;
    oncharacter: (character: LinkedCharacter) => void;
    onupload: (result: RecentResult) => void;
    onapprove: () => void;
    onsession: (id: number) => void;
    onlocate?: (alt: IntelAlt) => void;
    onmap?: () => void;
    onuploads?: () => void;
  } = $props();

  let summary = $state<PilotstatsReply | null>(null);
  let summaryLoading = $state(false);
  const widget = $derived(record(summary?.body));

  $effect(() => {
    if (!session?.signedIn) {
      summary = null;
      summaryLoading = false;
      return;
    }
    let current = true;
    summaryLoading = true;
    void loadCall({ op: "dashboard" }).then((loaded) => {
      if (current) {
        summary = loaded;
        summaryLoading = false;
      }
    });
    return () => {
      current = false;
    };
  });

  const health = $derived.by(() => {
    if (!watch) {
      return "Log watcher has not reported yet.";
    }
    if (!watch.enabled) {
      return "Log watcher is idle.";
    }
    if (watch.paused) {
      return "Log watcher is paused.";
    }
    return watch.status.message ?? watch.status.state;
  });

  function when(value: string): string {
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
  }

  function altFor(name: string): IntelAlt | undefined {
    return alts.find((alt) => alt.name.toLowerCase() === name.toLowerCase());
  }

  function age(at: number): string {
    const seconds = Math.max(0, Math.floor(Date.now() / 1000) - at);
    return seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}m`;
  }

  const tiles = $derived.by(() => {
    const row = widget;
    if (!row) {
      return [];
    }
    return [
      { label: "Damage dealt", value: formatCount(row.damage_out) || "0", series: sparkline(row, ["damage_series", "damage_out_series"]) },
      { label: "Reps given", value: formatCount(row.reps_given) || "0", series: sparkline(row, ["reps_series"]) },
      { label: "Uploads", value: formatCount(row.upload_count) || "0", series: sparkline(row, ["upload_series"]) },
      { label: "Payout ISK", value: formatIsk(row.payout_isk) || "0 ISK", series: sparkline(row, ["payout_series"]) },
      { label: "ISK/h", value: formatIsk(row.isk_per_hour, "ISK/h") || "—", series: sparkline(row, ["isk_series"]) },
      { label: "Kills", value: formatCount(row.kills) || "0", series: sparkline(row, ["kill_series"]) },
      { label: "Rank", value: text(row.rank) || "—", series: sparkline(row, ["rank_series"]) },
    ];
  });
</script>

<div class="overview">
<section class="card">
  <h2>Characters</h2>
  {#if !session?.signedIn}
    <p class="muted">Sign in on Servers & Settings to load the characters linked to this account.</p>
  {:else if session.characters.length === 0}
    <p class="muted">
      {session.mainCharacter
        ? `Signed in as ${session.mainCharacter}. This server did not list linked characters.`
        : "This account has no linked characters in the desktop session."}
    </p>
  {:else}
    <table class="overview-table">
      <thead>
        <tr><th>Name</th><th>Corporation</th><th>Location</th><th>Status</th><th></th></tr>
      </thead>
      <tbody>
        {#each session.characters as character, index (eachKey(character.characterId, index))}
          {@const alt = altFor(character.characterName)}
          {@const badges = altBadges(alt ?? { located: false })}
          <tr>
            <td><button class="linkish" onclick={() => oncharacter(character)}>{character.characterName}</button></td>
            <td class="muted">{character.corporationName ?? "No corporation"}{character.allianceName ? ` · ${character.allianceName}` : ""}</td>
            <td>{alt?.located === false || !alt?.systemName ? "Unknown" : alt.systemName}</td>
            <td>
              {#each badges as badge, index (eachKey(badge, index))}
                <span class="pill" class:you={badge === "You"} class:unknown={badge === "Unknown"} class:hostile={badge.includes("hostile") || badge.includes("Hostile")}>{badge}</span>
              {/each}
            </td>
            <td>{#if alt?.systemId}<button type="button" onclick={() => onlocate?.(alt)}>Locate</button>{/if}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
</section>

<section class="card">
  <h2>Pilot Stats</h2>
  {#if !session?.signedIn}
    <p class="muted">Sign in to load the dashboard widget.</p>
  {:else}
    <Gate reply={summary} loading={summaryLoading} {onapprove}>
      {#if widget}
        <div class="stat-tiles">
          {#each tiles as tile, index (eachKey(tile.label, index))}
            <div class="stat-tile">
              <span class="stat-label">{tile.label}</span>
              <span class="stat-value">{tile.value}</span>
              {#if tile.series}
                <svg class="spark" viewBox="0 0 72 22" aria-hidden="true"><polyline points={sparkPoints(tile.series)} fill="none" stroke="currentColor" stroke-width="1.4" /></svg>
              {/if}
            </div>
          {/each}
        </div>
        {#if record(widget.last_session) && typeof record(widget.last_session)?.id === "number"}
          <button onclick={() => onsession(record(widget.last_session)?.id as number)}>
            Open last session
          </button>
        {/if}
      {/if}
    </Gate>
  {/if}
</section>

<section class="card">
  <h2>System status</h2>
  <div class="status-grid">
    <p><span class="stat-label">Watcher</span><br />{intel?.state ?? "idle"} · {intel?.channels ?? 0} channels</p>
    <p><span class="stat-label">Logs</span><br />{health}</p>
    <p><span class="stat-label">Parser</span><br />{watch?.status.parseVersion ? `v${watch.status.parseVersion}` : "not reported"}{watch?.status.parserBehind ? ` · ${watch.status.parserBehind} behind` : ""}</p>
    <p><span class="stat-label">Signed in</span><br />{session?.signedIn ? (session.mainCharacter ?? session.username ?? "yes") : "signed out"}</p>
  </div>
</section>

<section class="card">
  <h2>Live intel</h2>
  {#if ticker.length === 0}
    <p class="muted">No intel lines yet.</p>
  {:else}
    <ul class="results">
      {#each ticker.slice(0, 8) as row, index (eachKey(row.id ?? row.system, index))}
        <li>
          <span class="pill" class:hostile={!row.clear} class:clear={row.clear}>{row.clear ? "Clear" : "Hostile"}</span>
          {row.system}
          <span class="muted">{alertSummary(row.detail)}</span>
          <span class="num">{row.jumps === null ? "—" : `${row.jumps}j`} · {age(row.at)}</span>
          <button type="button" onclick={() => onmap?.()}>Open map</button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<section class="card">
  <h2>Desktop modules</h2>
  {#if modules.length === 0}
    <p class="muted">No desktop modules are available for this account.</p>
  {:else}
    <ul class="results">
      {#each modules as module, index (eachKey(module.id, index))}
        <li>
          <span>{module.name}</span>
          <span class="muted">{module.enabled ? "on" : "off"} · {module.version}</span>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<section class="card">
  <h2>Recent sessions</h2>
  <button type="button" class="linkish" onclick={() => onuploads?.()}>View all</button>
  {#if !watch || watch.recent.length === 0}
    <p class="muted">No uploads recorded for this server.</p>
  {:else}
    <ul class="results">
      {#each watch.recent as result, index (eachKey(result.file + result.at, index))}
        <li>
          <button class="linkish" onclick={() => onupload(result)}>{result.character ?? result.file}</button>
          <span class="muted">{result.result} · {when(result.at)}</span>
        </li>
      {/each}
    </ul>
  {/if}
</section>
</div>
