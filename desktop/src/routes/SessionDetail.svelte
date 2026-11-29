<script lang="ts">
  import { onMount } from "svelte";
  import type { PilotstatsReply } from "../lib/api";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import Gate from "./Gate.svelte";
  import Timeline from "./Timeline.svelte";

  let { id, onapprove, oninspect }: {
    id: number;
    onapprove: () => void;
    oninspect: (title: string, lines: string[], sessionId: number | null) => void;
  } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  const body = $derived(record(reply?.body));
  const links = $derived(record(body?.links));

  async function load(sessionId: number) {
    loading = true;
    reply = await loadCall({ op: "session", id: sessionId });
    loading = false;
    const loaded = record(reply.body);
    if (reply.ok && loaded) {
      oninspect(characterName(loaded.character) || `Session ${sessionId}`, [
        text(loaded.activity_label),
        `Damage dealt: ${text(loaded.damage_out) || "0"}`,
        `Reps given: ${text(loaded.reps_given) || "0"}`,
        `ISK/h: ${text(loaded.isk_per_hour) || "—"}`,
        text(loaded.duration),
      ].filter((line) => line.length > 0), sessionId);
    }
  }

  onMount(() => load(id));
</script>

<section class="card wide">
  <h2>Session</h2>
  <Gate {reply} {loading} {onapprove}>
    {#if body}
      <p class="inspector-title">{characterName(body.character) || "Session"}</p>
      <p class="muted">{text(body.activity_label) || text(body.activity)} · {text(body.duration)}</p>
      <div class="tiles">
        <div class="tile"><span class="muted">Damage dealt</span>{text(body.damage_out) || "0"}</div>
        <div class="tile"><span class="muted">Damage taken</span>{text(body.damage_in) || "0"}</div>
        <div class="tile"><span class="muted">Reps given</span>{text(body.reps_given) || "0"}</div>
        <div class="tile"><span class="muted">Reps received</span>{text(body.reps_received) || "0"}</div>
        <div class="tile"><span class="muted">DPS</span>{text(body.dps_out) || "—"}</div>
        <div class="tile"><span class="muted">ISK/h</span>{text(body.isk_per_hour) || "—"}</div>
      </div>
      <Timeline timeline={body.timeline} />
      {#if rows(body.weapons).length > 0}
        <h3>Weapons</h3>
        <ul class="results">
          {#each rows(body.weapons) as weapon (`${text(weapon.weapon)}-${text(weapon.damage)}`)}
            <li>
              <span>{text(weapon.weapon) || "Weapon"}</span>
              <span class="muted">{text(weapon.damage)} · {text(weapon.hit_rate)}% hits</span>
            </li>
          {/each}
        </ul>
      {/if}
      {#if rows(body.feed).length > 0}
        <h3>Feed</h3>
        <ul class="results">
          {#each rows(body.feed).slice(0, 40) as line, index (`${text(line.ts)}-${index}`)}
            <li>
              <span>{text(line.kind)} {text(line.amount)}</span>
              <span class="muted">{text(line.party)} · {text(line.ts)}</span>
            </li>
          {/each}
        </ul>
      {/if}
      {#if links}
        <h3>Linked</h3>
        <p>Payouts {text(links.payout_total) || "0"} · rats {text(links.rat_total) || "0"} · hull {text(links.hull) || "—"}</p>
        {#if rows(links.kills).length > 0}
          <h3>Killmails</h3>
          <ul class="results">
            {#each rows(links.kills) as kill (text(kill.killmail_id))}
              <li>
                <span>{characterName(kill.character) || "Kill"}</span>
                <span class="muted">{text(kill.victim_ship)} · {text(kill.total_value)}</span>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    {/if}
  </Gate>
</section>
