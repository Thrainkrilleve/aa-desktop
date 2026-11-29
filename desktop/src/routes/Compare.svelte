<script lang="ts">
  import { onMount } from "svelte";
  import type { PilotstatsReply } from "../lib/api";
  import { formatCompareValue, formatCount, formatIsk } from "../lib/numbers";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import Gate from "./Gate.svelte";

  let { ids, onapprove }: { ids: number[]; onapprove: () => void } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  const body = $derived(record(reply?.body));

  async function load(next: number[]) {
    loading = true;
    reply = await loadCall({ op: "compare", ids: next });
    loading = false;
  }

  onMount(() => load(ids));
</script>

<section class="card wide">
  <h2>Compare</h2>
  <Gate {reply} {loading} {onapprove}>
    {#if body}
      <ul class="results">
        {#each rows(body.sessions) as session (text(session.id))}
          <li>
            <span>{characterName(session.character) || `Session ${text(session.id)}`}</span>
            <span class="muted">{formatCount(session.damage_out)} damage · {formatIsk(session.isk_per_hour, "ISK/h") || "—"}</span>
          </li>
        {/each}
      </ul>
      <ul class="results">
        {#each rows(body.rows) as row (`${text(row.label)}-${text(row.group)}`)}
          <li>
            <span>{text(row.label)}</span>
            <span class="muted">{Array.isArray(row.values) ? row.values.map((value) => formatCompareValue(row.kind, value)).join(" · ") : ""}</span>
          </li>
        {/each}
      </ul>
    {/if}
  </Gate>
</section>
