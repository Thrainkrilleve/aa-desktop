<script lang="ts">
  import type { ServerView } from "../lib/api";
  import { eachKey } from "../lib/each-key";

  let {
    servers,
    onselect,
    onadd,
  }: {
    servers: ServerView[];
    onselect: (id: string) => void;
    onadd: () => void;
  } = $props();

  function mark(name: string): string {
    const words = name.trim().split(/\s+/).filter(Boolean);
    if (words.length >= 2) {
      return `${words[0]?.[0] ?? ""}${words[1]?.[0] ?? ""}`.toUpperCase();
    }
    const letters = name.trim().slice(0, 2).toUpperCase();
    return letters || "?";
  }
</script>

<nav class="server-rail" aria-label="Servers">
  {#each servers as server, index (eachKey(server.id, index))}
    <button
      class="tile"
      class:active={server.active}
      title={server.displayName}
      aria-current={server.active ? "true" : undefined}
      onclick={() => onselect(server.id)}
    >
      {mark(server.displayName)}
    </button>
  {/each}
  <button class="tile add" title="Add a server" onclick={onadd}>+</button>
</nav>
