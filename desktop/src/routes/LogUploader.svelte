<script lang="ts">
  import type { ModuleView, RecentResult } from "../lib/api";
  import PilotStats from "../PilotStats.svelte";

  let {
    module,
    signedIn,
    onselect,
  }: {
    module: ModuleView | null;
    signedIn: boolean;
    onselect: (result: RecentResult) => void;
  } = $props();
</script>

{#if !signedIn}
  <section class="card">
    <h2>Log Uploader</h2>
    <p>Sign in on Servers & Settings before uploading combat logs.</p>
  </section>
{:else if !module}
  <section class="card">
    <h2>Log Uploader</h2>
    <p class="muted">Pilot Stats is not available for this account on this server.</p>
  </section>
{:else}
  <PilotStats {module} {onselect} />
{/if}
