<script lang="ts">
  import { onMount } from "svelte";
  import { api, type PilotstatsReply } from "../lib/api";
  import { loadCall, record, rows, text } from "../lib/pilotstats";
  import { eachKey } from "../lib/each-key";
  import Gate from "./Gate.svelte";

  let { onapprove }: { onapprove: () => void } = $props();

  let reply = $state<PilotstatsReply | null>(null);
  let loading = $state(true);
  let notice = $state("");
  let confirmWallet = $state(false);
  let pageError = $state("");
  const privacy = $derived(record(record(reply?.body)?.privacy) ?? record(reply?.body));
  const wallet = $derived(record(reply?.body)?.wallet);
  const fleet = $derived(record(reply?.body)?.fleet);

  async function load() {
    loading = true;
    reply = await loadCall({ op: "settings" });
    loading = false;
  }

  async function savePrivacy(hide: boolean) {
    notice = "";
    const result = await loadCall({ op: "privacy", hideFromLiveFeed: hide });
    if (!result.ok) {
      notice = result.message ?? "Privacy was not saved.";
      return;
    }
    await load();
  }

  async function saveWallet(optOut: boolean) {
    notice = "";
    confirmWallet = false;
    const result = await loadCall({ op: "walletOptOut", walletOptOut: optOut });
    if (!result.ok) {
      notice = result.message ?? "Wallet opt-out was not saved.";
      return;
    }
    const deleted = record(result.body)?.wallet_data_deleted === true;
    notice = deleted ? "Saved. Stored payouts for this account were deleted." : "Saved.";
    await load();
  }

  function requestOptOut(next: boolean) {
    if (next) {
      confirmWallet = true;
      return;
    }
    void saveWallet(false);
  }

  async function openPage(page: "wallet" | "fleet") {
    pageError = "";
    try {
      await api.pilotstatsOpenPage(page);
    } catch (caught) {
      pageError = caught instanceof Error ? caught.message : "Could not open the browser.";
    }
  }

  onMount(load);
</script>

<section class="card wide">
  <h2>Privacy & ESI</h2>
  <Gate {reply} {loading} {onapprove}>
    {#if privacy}
      <label class="check">
        <input
          type="checkbox"
          checked={privacy.hide_from_live_feed === true}
          onchange={(event) => {
            const input = event.currentTarget;
            if (input instanceof HTMLInputElement) {
              void savePrivacy(input.checked);
            }
          }}
        />
        Hide me from the live feed
      </label>
      <label class="check">
        <input
          type="checkbox"
          checked={privacy.wallet_opt_out === true}
          onchange={(event) => {
            const input = event.currentTarget;
            if (input instanceof HTMLInputElement) {
              requestOptOut(input.checked);
            }
          }}
        />
        Don't read my wallet
      </label>
      {#if confirmWallet}
        <div class="banner">
          <p>Opting out deletes the payouts Pilot Stats has stored for you. This is not undone by turning it back off.</p>
          <div class="row">
            <button class="primary" onclick={() => saveWallet(true)}>Delete stored payouts and opt out</button>
            <button onclick={() => (confirmWallet = false)}>Keep my payouts</button>
          </div>
        </div>
      {/if}
      {#if notice}
        <p>{notice}</p>
      {/if}
      <h3>Wallet</h3>
      <ul class="results">
        {#each rows(record(wallet)?.characters) as character, index (eachKey(text(character.character_id), index))}
          <li>
            <span>{text(character.name)}</span>
            <span class="muted">{character.connected === true ? "Token on file" : "Not connected"}</span>
          </li>
        {/each}
      </ul>
      <h3>Fleet boss</h3>
      <ul class="results">
        {#each rows(record(fleet)?.characters) as character, index (eachKey(text(character.character_id), index))}
          <li>
            <span>{text(character.name)}</span>
            <span class="muted">{character.connected === true ? "Token on file" : "Not connected"}</span>
          </li>
        {/each}
      </ul>
      <div class="row">
        <button onclick={() => openPage("wallet")}>Connect wallet in browser</button>
        <button onclick={() => openPage("fleet")}>Grant fleet ESI in browser</button>
      </div>
      {#if pageError}
        <p class="muted">{pageError}</p>
      {/if}
      <p class="muted">Those buttons open /pilotstats/wallet/connect/ and /pilotstats/fleets/track/ on this server. ESI consent stays in the browser.</p>
    {/if}
  </Gate>
</section>
