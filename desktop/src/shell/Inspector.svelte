<script lang="ts">
  import type { LinkedCharacter, RecentResult, ServerView } from "../lib/api";
  import { eachKey } from "../lib/each-key";
  import { sessionIdOf } from "../lib/pilotstats";

  export type Selection =
    | { kind: "character"; character: LinkedCharacter }
    | { kind: "upload"; result: RecentResult }
    | { kind: "server"; server: ServerView }
    | { kind: "summary"; title: string; lines: string[]; sessionId: number | null }
    | null;

  let {
    selection,
    onclose,
    onsession,
  }: {
    selection: Selection;
    onclose: () => void;
    onsession: (id: number) => void;
  } = $props();

  function when(value: string): string {
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
  }
</script>

<aside class="inspector" aria-label="Quick inspector">
  <div class="inspector-head">
    <h2>Inspector</h2>
    <button onclick={onclose}>Close</button>
  </div>
  {#if !selection}
    <p class="muted">Select a character, an upload, or a server.</p>
  {:else if selection.kind === "character"}
    <p class="inspector-title">{selection.character.characterName}</p>
    <p>{selection.character.isMain ? "Main character" : "Linked character"}</p>
    <p class="muted">
      {selection.character.corporationName ?? "No corporation"}
      {#if selection.character.corporationTicker}
        [{selection.character.corporationTicker}]
      {/if}
    </p>
    <p class="muted">
      {selection.character.allianceName ?? "No alliance"}
      {#if selection.character.allianceTicker}
        [{selection.character.allianceTicker}]
      {/if}
    </p>
  {:else if selection.kind === "upload"}
    <p class="inspector-title">{selection.result.character ?? selection.result.file}</p>
    <p>{selection.result.result}</p>
    {#if selection.result.newLines !== null}
      <p class="muted">{selection.result.newLines} new lines</p>
    {/if}
    <p class="muted">{when(selection.result.at)}</p>
    <p class="muted">{selection.result.file}</p>
    {#if sessionIdOf(selection.result)}
      <div class="row">
        <button onclick={() => onsession(sessionIdOf(selection.result) as number)}>Open session</button>
      </div>
    {/if}
  {:else if selection.kind === "summary"}
    <p class="inspector-title">{selection.title}</p>
    {#each selection.lines as line, index (eachKey(line, index))}
      <p>{line}</p>
    {/each}
    {#if selection.sessionId}
      <div class="row">
        <button onclick={() => onsession(selection.sessionId as number)}>Open session</button>
      </div>
    {/if}
  {:else}
    <p class="inspector-title">{selection.server.displayName}</p>
    <p>{selection.server.hostUnicode}</p>
    {#if selection.server.hostUnicode !== selection.server.hostAscii}
      <p class="muted">{selection.server.hostAscii}</p>
    {/if}
    <p class="muted">{selection.server.baseUrl}</p>
    {#if selection.server.development}
      <p class="muted">Development server, no TLS</p>
    {/if}
  {/if}
</aside>
