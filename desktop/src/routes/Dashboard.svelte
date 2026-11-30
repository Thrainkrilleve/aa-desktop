<script lang="ts">
  import type { LinkedCharacter, ModuleView, PilotstatsReply, RecentResult, SessionView, WatchView } from "../lib/api";
  import { formatCount, formatIsk } from "../lib/numbers";
  import { loadCall, record, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let {
    session,
    modules,
    watch,
    oncharacter,
    onupload,
    onapprove,
    onsession,
  }: {
    session: SessionView | null;
    modules: ModuleView[];
    watch: WatchView | null;
    oncharacter: (character: LinkedCharacter) => void;
    onupload: (result: RecentResult) => void;
    onapprove: () => void;
    onsession: (id: number) => void;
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
</script>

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
    <ul class="results">
      {#each session.characters as character, index (eachKey(character.characterId, index))}
        <li>
          <button class="linkish" onclick={() => oncharacter(character)}>
            {character.characterName}{character.isMain ? " · main" : ""}
          </button>
          <span class="muted">
            {character.corporationName ?? "No corporation"}
            {#if character.allianceName}
              · {character.allianceName}
            {/if}
          </span>
        </li>
      {/each}
    </ul>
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
          <div class="stat-tile"><span class="stat-label">Damage dealt</span><span class="stat-value">{formatCount(widget.damage_out) || "0"}</span></div>
          <div class="stat-tile"><span class="stat-label">Reps given</span><span class="stat-value">{formatCount(widget.reps_given) || "0"}</span></div>
          <div class="stat-tile"><span class="stat-label">Uploads</span><span class="stat-value">{formatCount(widget.upload_count) || "0"}</span></div>
          <div class="stat-tile"><span class="stat-label">Payout ISK</span><span class="stat-value">{formatIsk(widget.payout_isk) || "0 ISK"}</span></div>
          <div class="stat-tile"><span class="stat-label">ISK/h</span><span class="stat-value">{formatIsk(widget.isk_per_hour, "ISK/h") || "—"}</span></div>
          <div class="stat-tile"><span class="stat-label">Kills</span><span class="stat-value">{formatCount(widget.kills) || "0"}</span></div>
          <div class="stat-tile"><span class="stat-label">Rank</span><span class="stat-value">{text(widget.rank) || "—"}</span></div>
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
  <h2>Watcher</h2>
  <p>{health}</p>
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
  <h2>Recent uploads</h2>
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
