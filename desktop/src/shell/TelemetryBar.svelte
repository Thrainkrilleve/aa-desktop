<script lang="ts">
  import type { ServerView, SessionView, WatchView } from "../lib/api";

  let {
    server,
    session,
    watch,
    onuploader,
    ontoggle,
    onresync,
  }: {
    server: ServerView | null;
    session: SessionView | null;
    watch: WatchView | null;
    onuploader: () => void;
    ontoggle: () => void;
    onresync: () => void;
  } = $props();

  const label = $derived.by(() => {
    if (!watch?.enabled) {
      return "Idle";
    }
    if (watch.paused || watch.status.state === "paused") {
      return "Paused";
    }
    if (watch.status.state === "watching") {
      return "Watching";
    }
    return "Idle";
  });

  const last = $derived(watch?.recent[0] ?? null);

  function when(value: string): string {
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? value : date.toLocaleString();
  }
</script>

<footer class="telemetry">
  <span class="telemetry-item">
    Logs: {label}
    {#if watch?.enabled}
      <button class="tiny" onclick={ontoggle}>{watch.paused ? "Resume" : "Pause"}</button>
    {/if}
    <button class="tiny" onclick={onuploader}>Uploader</button>
  </span>
  <span class="telemetry-item">
    {#if watch?.status.parseVersion}
      Parser v{watch.status.parseVersion}
      {#if watch.status.parserBehind > 0}
        · {watch.status.parserBehind} logs to re-sync
      {:else}
        · in sync
      {/if}
      <button class="tiny" onclick={onresync}>Re-sync</button>
    {:else}
      Parser not reported
      <button class="tiny" onclick={onresync}>Re-sync</button>
    {/if}
  </span>
  <span class="telemetry-item">
    {#if last}
      Last upload {when(last.at)} · {last.result}
    {:else if watch?.status.lastScan}
      Last scan {when(watch.status.lastScan)}
    {:else}
      No uploads yet
    {/if}
  </span>
  <span class="telemetry-item">
    {#if server}
      {server.hostUnicode}
      · {session?.signedIn ? "signed in" : "signed out"}
    {:else}
      No server
    {/if}
  </span>
</footer>
