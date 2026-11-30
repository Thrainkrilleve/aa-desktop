<script lang="ts">
  import { onMount } from "svelte";
  import { api, type PilotstatsReply } from "../lib/api";
  import { formatIsk } from "../lib/numbers";
  import { characterName, loadCall, record, rows, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let { onapprove, onsession }: {
    onapprove: () => void;
    onsession: (id: number) => void;
  } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  let pageError = $state("");
  const body = $derived(record(reply?.body));
  const privacy = $derived(record(body?.privacy));
  const wallet = $derived(record(body?.wallet));

  async function openPage(page: "wallet" | "fleet") {
    pageError = "";
    try {
      await api.pilotstatsOpenPage(page);
    } catch (caught) {
      pageError = caught instanceof Error ? caught.message : "Could not open the browser.";
    }
  }

  function openFeed(row: Record<string, unknown>) {
    if (typeof row.session_id === "number") {
      onsession(row.session_id);
    }
  }

  onMount(async () => {
    reply = await loadCall({ op: "events" });
    loading = false;
  });
</script>

<section class="card wide">
  <h2>Events</h2>
  <Gate {reply} {loading} {onapprove}>
    {#if body}
      <p class="muted">
        Live feed {privacy?.hide_from_live_feed === true ? "hidden for you" : "visible"} ·
        wallet opt-out {privacy?.wallet_opt_out === true ? "on" : "off"}
      </p>
      <div class="row">
        <button onclick={() => openPage("wallet")}>Connect wallet in browser</button>
        <button onclick={() => openPage("fleet")}>Grant fleet ESI in browser</button>
      </div>
      {#if pageError}
        <p class="muted">{pageError}</p>
      {/if}
      {#if wallet && rows(wallet.characters).some((row) => row.connected !== true)}
        <p class="muted">A wallet token is not on file for every character. Connect wallet opens /pilotstats/wallet/connect/.</p>
      {/if}
      <h3>Feed</h3>
      {#if rows(body.feed).length === 0}
        <p class="muted">No recent feed lines. Pilots who opted out are left out.</p>
      {:else}
        <ul class="results">
          {#each rows(body.feed).slice(0, 40) as line, index (`${text(line.session_id)}-${index}`)}
            <li>
              <button class="linkish" onclick={() => openFeed(line)}>
                {text(line.character_name)} · {text(line.kind)} {text(line.amount)}
              </button>
              <span class="muted">{text(line.party)}</span>
            </li>
          {/each}
        </ul>
      {/if}
      <h3>Killmails</h3>
      {#if rows(body.killmails).length === 0}
        <p class="muted">No recent killmails.</p>
      {:else}
        <ul class="results">
          {#each rows(body.killmails) as kill, index (eachKey(`${text(kill.killmail_id)}-${text(kill.is_victim)}`, index))}
            <li>
              <span>{characterName(kill.character) || "Pilot"}{kill.is_victim === true ? " · loss" : ""}</span>
              <span class="muted">{text(kill.victim_ship)} · {formatIsk(kill.total_value) || "—"}</span>
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </Gate>
</section>
