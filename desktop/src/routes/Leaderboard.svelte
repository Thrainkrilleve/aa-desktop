<script lang="ts">
  import { onMount } from "svelte";
  import type { PilotstatsReply } from "../lib/api";
  import { formatLeaderboardValue } from "../lib/numbers";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let { onapprove, oninspect }: {
    onapprove: () => void;
    oninspect: (title: string, lines: string[], sessionId: number | null) => void;
  } = $props();

  const ranges = [
    ["7d", "7 days"],
    ["30d", "30 days"],
    ["all", "All time"],
  ] as const;
  const activities = [
    ["", "All activities"],
    ["ratting", "Ratting"],
    ["incursion", "Incursion"],
    ["abyssal", "Abyssal"],
    ["mission", "Missions"],
    ["other", "Other"],
  ] as const;
  const groups = [
    ["", "Pilots"],
    ["corporation", "Corporations"],
    ["alliance", "Alliances"],
  ] as const;
  const sorts = [
    ["damage_out", "Damage dealt"],
    ["damage_in", "Damage received"],
    ["reps_given_total", "Reps given"],
    ["reps_received_total", "Reps received"],
    ["isk_per_hour", "ISK per hour"],
    ["payout_isk", "Payout ISK"],
    ["kills", "Kills"],
    ["losses", "Losses"],
  ] as const;

  let range = $state("30d");
  let activity = $state("");
  let group = $state("");
  let sort = $state("damage_out");
  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);

  const body = $derived(record(reply?.body));
  const pilots = $derived(rows(body?.rows));
  const grouped = $derived(rows(body?.groups));

  function linesFor(row: Record<string, unknown>): string[] {
    const lines = sorts.map(([key, label]) => {
      const value = formatLeaderboardValue(key, row[key]);
      return value ? `${label}: ${value}` : "";
    }).filter((line) => line.length > 0);
    const corp = characterName(row.character);
    if (corp) {
      lines.unshift(corp);
    }
    if (row.yours === true) {
      lines.unshift("This is you");
    }
    return lines;
  }

  function openRow(row: Record<string, unknown>) {
    const title = text(row.label) || "Pilot";
    oninspect(title, linesFor(row), null);
  }

  async function load() {
    loading = true;
    reply = await loadCall({ op: "leaderboard", range, activity, group, sort });
    loading = false;
  }

  onMount(load);
</script>

<section class="card wide">
  <h2>Leaderboard</h2>
  <div class="controls">
    <label>Range
      <select bind:value={range} onchange={load}>
        {#each ranges as [value, label], index (eachKey(value, index))}
          <option {value}>{label}</option>
        {/each}
      </select>
    </label>
    <label>Activity
      <select bind:value={activity} onchange={load}>
        {#each activities as [value, label], index (eachKey(value, index))}
          <option {value}>{label}</option>
        {/each}
      </select>
    </label>
    <label>Group
      <select bind:value={group} onchange={load}>
        {#each groups as [value, label], index (eachKey(value, index))}
          <option {value}>{label}</option>
        {/each}
      </select>
    </label>
    <label>Sort
      <select bind:value={sort} onchange={load}>
        {#each sorts as [value, label], index (eachKey(value, index))}
          <option {value}>{label}</option>
        {/each}
      </select>
    </label>
  </div>
  <Gate {reply} {loading} {onapprove}>
    {#if grouped.length > 0}
      <ul class="results">
        {#each grouped as row, index (eachKey(`${text(row.key)}-${text(row.label)}`, index))}
          <li>
            <button class="linkish" onclick={() => openRow(row)}>{text(row.label) || "Unknown"}</button>
            <span class="muted">{text(row.pilot_count)} pilots · {formatLeaderboardValue(sort, row[sort]) || formatLeaderboardValue("damage_out", row.damage_out)}</span>
          </li>
        {/each}
      </ul>
    {:else if pilots.length > 0}
      <ul class="results">
        {#each pilots as row, index (`${text(row.label)}-${index}`)}
          <li>
            <button class="linkish" onclick={() => openRow(row)}>
              {text(row.label) || "Pilot"}{row.yours === true ? " · you" : ""}
            </button>
            <span class="muted">{formatLeaderboardValue(sort, row[sort]) || formatLeaderboardValue("damage_out", row.damage_out)}</span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">No standings for this filter.</p>
    {/if}
  </Gate>
</section>
