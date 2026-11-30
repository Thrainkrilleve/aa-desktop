<script lang="ts">
  import { onMount } from "svelte";
  import type { PilotstatsReply } from "../lib/api";
  import { formatCount, formatIsk, formatPercent, formatRate } from "../lib/numbers";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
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
        `Damage dealt: ${formatCount(loaded.damage_out) || "0"}`,
        `Reps given: ${formatCount(loaded.reps_given) || "0"}`,
        `ISK/h: ${formatIsk(loaded.isk_per_hour, "ISK/h") || "—"}`,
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
      <div class="stat-tiles">
        <div class="stat-tile"><span class="stat-label">Damage dealt</span><span class="stat-value">{formatCount(body.damage_out) || "0"}</span></div>
        <div class="stat-tile"><span class="stat-label">Damage taken</span><span class="stat-value">{formatCount(body.damage_in) || "0"}</span></div>
        <div class="stat-tile"><span class="stat-label">Reps given</span><span class="stat-value">{formatCount(body.reps_given) || "0"}</span></div>
        <div class="stat-tile"><span class="stat-label">Reps received</span><span class="stat-value">{formatCount(body.reps_received) || "0"}</span></div>
        <div class="stat-tile"><span class="stat-label">DPS</span><span class="stat-value">{formatRate(body.dps_out) || "—"}</span></div>
        <div class="stat-tile"><span class="stat-label">ISK/h</span><span class="stat-value">{formatIsk(body.isk_per_hour, "ISK/h") || "—"}</span></div>
      </div>
      <Timeline timeline={body.timeline} />
      {#if rows(body.weapons).length > 0}
        <h3>Weapons</h3>
        <ul class="results">
          {#each rows(body.weapons) as weapon, index (eachKey(`${text(weapon.weapon)}-${text(weapon.damage)}`, index))}
            <li>
              <span>{text(weapon.weapon) || "Weapon"}</span>
              <span class="muted">{formatCount(weapon.damage)} · {formatPercent(weapon.hit_rate) || "—"}% hits</span>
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
        <p>Payouts {formatIsk(links.payout_total) || "0 ISK"} · rats {formatCount(links.rat_total) || "0"} · hull {text(links.hull) || "—"}</p>
        {#if rows(links.kills).length > 0}
          <h3>Killmails</h3>
          <ul class="results">
            {#each rows(links.kills) as kill, index (eachKey(text(kill.killmail_id), index))}
              <li>
                <span>{characterName(kill.character) || "Kill"}</span>
                <span class="muted">{text(kill.victim_ship)} · {formatIsk(kill.total_value) || "—"}</span>
              </li>
            {/each}
          </ul>
        {/if}
      {/if}
    {/if}
  </Gate>
</section>
