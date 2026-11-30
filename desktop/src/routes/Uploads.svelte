<script lang="ts">
  import { onMount } from "svelte";
  import type { PilotstatsReply } from "../lib/api";
  import { formatCount, formatIsk } from "../lib/numbers";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let { onapprove, onsession, oncompare, oninspect }: {
    onapprove: () => void;
    onsession: (id: number) => void;
    oncompare: (ids: number[]) => void;
    oninspect: (title: string, lines: string[], sessionId: number | null) => void;
  } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  let picked = $state<number[]>([]);
  let pendingDelete = $state<number | null>(null);
  let notice = $state("");
  const uploads = $derived(rows(record(reply?.body)?.uploads));

  async function load() {
    loading = true;
    reply = await loadCall({ op: "uploads" });
    loading = false;
  }

  function toggle(id: number) {
    if (picked.includes(id)) {
      picked = picked.filter((item) => item !== id);
      return;
    }
    if (picked.length >= 4) {
      notice = "Compare holds four sessions at a time.";
      return;
    }
    notice = "";
    picked = [...picked, id];
  }

  function open(row: Record<string, unknown>) {
    if (typeof row.id !== "number") {
      return;
    }
    oninspect(characterName(row.character) || `Session ${row.id}`, [
      text(row.activity_label),
      `Damage dealt: ${formatCount(row.damage_out) || "0"}`,
      `ISK/h: ${formatIsk(row.isk_per_hour, "ISK/h") || "—"}`,
    ].filter((line) => line.length > 0), row.id);
    onsession(row.id);
  }

  async function remove(id: number) {
    notice = "";
    const result = await loadCall({ op: "deleteUpload", id });
    pendingDelete = null;
    if (!result.ok) {
      notice = result.message ?? "That upload was not deleted.";
      return;
    }
    picked = picked.filter((item) => item !== id);
    await load();
  }

  onMount(load);
</script>

<section class="card wide">
  <h2>My Uploads</h2>
  <Gate {reply} {loading} {onapprove}>
    <div class="row">
      <button disabled={picked.length < 2} onclick={() => oncompare(picked)}>Compare {picked.length || ""}</button>
    </div>
    {#if notice}
      <p>{notice}</p>
    {/if}
    {#if uploads.length === 0}
      <p class="muted">No uploads for this account, or this server has not opened the uploads list.</p>
    {:else}
      <ul class="results">
        {#each uploads as row, index (eachKey(text(row.id), index))}
          <li>
            <label class="check">
              <input
                type="checkbox"
                checked={typeof row.id === "number" && picked.includes(row.id)}
                onchange={() => typeof row.id === "number" && toggle(row.id)}
              />
              <button class="linkish" onclick={() => open(row)}>{characterName(row.character) || text(row.source_filename)}</button>
            </label>
            <span class="muted">{formatCount(row.damage_out)} · {text(row.started)}</span>
            {#if pendingDelete === row.id}
              <button onclick={() => typeof row.id === "number" && remove(row.id)}>Delete this upload</button>
              <button onclick={() => (pendingDelete = null)}>Keep</button>
            {:else}
              <button onclick={() => typeof row.id === "number" && (pendingDelete = row.id)}>Delete</button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </Gate>
</section>
