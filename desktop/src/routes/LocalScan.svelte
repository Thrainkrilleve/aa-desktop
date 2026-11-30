<script lang="ts">
  import type { IntelAlt } from "../lib/api";
  import { eachKey } from "../lib/each-key";

  let { alts }: { alts: IntelAlt[] } = $props();
</script>

<section class="card">
  <h2>Local</h2>
  <p class="muted">Systems come from each alt's local chat log. D-scan is not read from memory.</p>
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
