<script lang="ts">
  import type { LinkedCharacter, ModuleView, RecentResult, SessionView, WatchView } from "../lib/api";

  let {
    session,
    modules,
    watch,
    oncharacter,
    onupload,
  }: {
    session: SessionView | null;
    modules: ModuleView[];
    watch: WatchView | null;
    oncharacter: (character: LinkedCharacter) => void;
    onupload: (result: RecentResult) => void;
  } = $props();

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
      {#each session.characters as character (character.characterId)}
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
  <h2>Watcher</h2>
  <p>{health}</p>
</section>

<section class="card">
  <h2>Desktop modules</h2>
  {#if modules.length === 0}
    <p class="muted">No desktop modules are available for this account.</p>
  {:else}
    <ul class="results">
      {#each modules as module (module.id)}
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
      {#each watch.recent as result (result.file + result.at)}
        <li>
          <button class="linkish" onclick={() => onupload(result)}>{result.character ?? result.file}</button>
          <span class="muted">{result.result} · {when(result.at)}</span>
        </li>
      {/each}
    </ul>
  {/if}
</section>
