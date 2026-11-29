<script lang="ts">
  import { onMount } from "svelte";
  import type { PilotstatsReply } from "../lib/api";
  import { loadCall, record, rows, text } from "../lib/pilotstats";
  import Gate from "./Gate.svelte";

  let { onapprove, onsession }: {
    onapprove: () => void;
    onsession: (id: number) => void;
  } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  const body = $derived(record(reply?.body));
  const weeks = $derived(rows(body?.weeks));
  const weapons = $derived(rows(body?.weapons));
  const records = $derived(record(body?.records));

  function openRecord(key: string) {
    const row = record(records?.[key]);
    const id = row?.id;
    if (typeof id === "number") {
      onsession(id);
    }
  }

  onMount(async () => {
    reply = await loadCall({ op: "myStats" });
    loading = false;
  });
</script>

<section class="card wide">
  <h2>My Stats</h2>
  <Gate {reply} {loading} {onapprove}>
    {#if body}
      <div class="tiles">
        <div class="tile"><span class="muted">This week damage</span>{text(record(body.this_week)?.damage_out) || "0"}</div>
        <div class="tile"><span class="muted">Last week damage</span>{text(record(body.last_week)?.damage_out) || "0"}</div>
        <div class="tile"><span class="muted">Wallet</span>{body.wallet_connected === true ? "Connected" : "Not connected"}</div>
      </div>
      <h3>12 weeks</h3>
      {#if weeks.length === 0}
        <p class="muted">No weekly trend yet.</p>
      {:else}
        <ul class="results">
          {#each weeks as week (text(week.week))}
            <li>
              <span>{text(week.week)}</span>
              <span class="muted">{text(week.sessions)} sessions · {text(week.damage_out)} damage · {text(week.isk_per_hour) || "—"} ISK/h</span>
            </li>
          {/each}
        </ul>
      {/if}
      <h3>Records</h3>
      <div class="row">
        <button onclick={() => openRecord("damage")}>Best damage</button>
        <button onclick={() => openRecord("dps")}>Best DPS</button>
        <button onclick={() => openRecord("isk_per_hour")}>Best ISK/h</button>
      </div>
      {#if weapons.length > 0}
        <h3>Weapons</h3>
        <ul class="results">
          {#each weapons as weapon (`${text(weapon.weapon)}-${text(weapon.damage)}`)}
            <li>
              <span>{text(weapon.weapon) || "Weapon"}</span>
              <span class="muted">{text(weapon.damage)} · {text(weapon.share)}%</span>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </Gate>
</section>
