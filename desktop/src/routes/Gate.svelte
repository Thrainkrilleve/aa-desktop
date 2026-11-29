<script lang="ts">
  import type { Snippet } from "svelte";
  import type { PilotstatsReply } from "../lib/api";

  let {
    reply,
    loading,
    onapprove,
    children,
  }: {
    reply: PilotstatsReply | null;
    loading: boolean;
    onapprove: () => void;
    children: Snippet;
  } = $props();
</script>

{#if loading}
  <p class="muted">Loading from this server…</p>
{:else if !reply}
  <p class="muted">Nothing loaded.</p>
{:else if !reply.ok}
  <p>{reply.message ?? "Pilot Stats did not answer."}</p>
  {#if reply.error === "needs_consent" || reply.error === "not_enabled"}
    <div class="row">
      <button class="primary" onclick={onapprove}>Approve read access</button>
    </div>
    <p class="muted">This asks the browser to grant Pilot Stats read access alongside upload access.</p>
  {/if}
{:else}
  {@render children()}
{/if}
