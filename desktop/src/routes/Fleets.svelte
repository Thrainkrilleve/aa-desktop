<script lang="ts">
  import { onMount } from "svelte";
  import { api, type PilotstatsReply } from "../lib/api";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let { onapprove, onfleet }: {
    onapprove: () => void;
    onfleet: (id: number) => void;
  } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  let pageError = $state("");
  const fleets = $derived(rows(record(reply?.body)?.fleets));

  async function track() {
    pageError = "";
    try {
      await api.pilotstatsOpenPage("fleet");
    } catch (caught) {
      pageError = caught instanceof Error ? caught.message : "Could not open the browser.";
    }
  }

  function open(row: Record<string, unknown>) {
    if (typeof row.id === "number") {
      onfleet(row.id);
    }
  }

  onMount(async () => {
    reply = await loadCall({ op: "fleets" });
    loading = false;
  });
</script>

<section class="card wide">
  <h2>Fleets</h2>
  <div class="row">
    <button onclick={track}>Grant fleet-boss ESI in browser</button>
  </div>
  <p class="muted">Tracking starts on the website at /pilotstats/fleets/track/. The roster and battle report open here.</p>
  {#if pageError}
    <p class="muted">{pageError}</p>
  {/if}
  <Gate {reply} {loading} {onapprove}>
    {#if fleets.length === 0}
      <p class="muted">No tracked fleets.</p>
    {:else}
      <ul class="results">
        {#each fleets as fleet, index (eachKey(text(fleet.id), index))}
          <li>
            <button class="linkish" onclick={() => open(fleet)}>
              {characterName(fleet.boss) || "Fleet"}{fleet.is_open === true ? " · open" : ""}
            </button>
            <span class="muted">{text(fleet.pilots)} pilots</span>
          </li>
        {/each}
      </ul>
    {/if}
  </Gate>
</section>
