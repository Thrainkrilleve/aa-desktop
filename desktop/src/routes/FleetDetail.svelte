<script lang="ts">
  import { onMount } from "svelte";
  import type { PilotstatsReply } from "../lib/api";
  import { formatCount, formatRate } from "../lib/numbers";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let { id, onapprove, onsession }: {
    id: number;
    onapprove: () => void;
    onsession: (id: number) => void;
  } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  const body = $derived(record(reply?.body));
  const report = $derived(record(body?.report));

  async function load(fleetId: number) {
    loading = true;
    reply = await loadCall({ op: "fleet", id: fleetId });
    loading = false;
  }

  onMount(() => load(id));
</script>

<section class="card wide">
  <h2>Fleet</h2>
  <Gate {reply} {loading} {onapprove}>
    {#if body}
      <p>{characterName(body.boss) || "Fleet"} · {body.is_open === true ? "open" : "closed"}</p>
      {#if record(body.coverage)}
        <p class="muted">
          On Auth {text(record(body.coverage)?.on_auth)} · with a log {text(record(body.coverage)?.with_log)} ·
          not on Auth {text(record(body.coverage)?.not_on_auth)}
        </p>
      {/if}
      <h3>Roster</h3>
      <ul class="results">
        {#each rows(body.roster) as member, index (eachKey(text(member.eve_character_id), index))}
          <li>
            <span>{characterName(member.character) || text(member.eve_character_id)}</span>
            <span class="muted">{rows(member.hulls).map((hull) => text(hull.name)).filter(Boolean).join(", ") || "No hull"}</span>
          </li>
        {/each}
      </ul>
      {#if report}
        <h3>Battle report</h3>
        <ul class="results">
          {#each rows(report.pilots) as pilot, index (eachKey(`${characterName(pilot.character)}-${text(pilot.dps)}`, index))}
            <li>
              <button class="linkish" onclick={() => {
                const session = rows(pilot.sessions)[0];
                if (session && typeof session.id === "number") {
                  onsession(session.id);
                }
              }}>{characterName(pilot.character) || "Pilot"}</button>
              <span class="muted">{formatCount(record(pilot.totals)?.damage_out)} damage · {formatRate(pilot.dps) || "—"} DPS</span>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </Gate>
</section>
