<script lang="ts">
  import type { IntelHealth, ServerView, SessionView, WatchView } from "../lib/api";
  import { muteLabel, silenced, type SoundPrefs } from "../lib/sound-prefs";
  import { version as packaged } from "../../package.json";

  let {
    server,
    session,
    watch,
    intel = null,
    version = "",
    updateAvailable = false,
    onuploader,
    ontoggle,
    onresync,
    onsettings,
    onhud,
    hudOpen = false,
    sound = null,
    onmute,
    onmuteFor,
  }: {
    server: ServerView | null;
    session: SessionView | null;
    watch: WatchView | null;
    intel?: IntelHealth | null;
    version?: string;
    updateAvailable?: boolean;
    onuploader: () => void;
    ontoggle: () => void;
    onresync: () => void;
    onsettings: () => void;
    onhud?: () => void;
    hudOpen?: boolean;
    sound?: SoundPrefs | null;
    onmute?: () => void;
    onmuteFor?: (minutes: number) => void;
  } = $props();

  const quiet = $derived(sound ? silenced(sound, Date.now() / 1000) : false);
  const muteText = $derived(sound ? muteLabel(sound, Date.now() / 1000) : "Mute");

  const versionLabel = $derived.by(() => {
    const value = (version || packaged).trim();
    if (!value) {
      return "";
    }
    return value.startsWith("v") ? value : `v${value}`;
  });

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
  <span class="telemetry-item watcher">
    Watcher {intel?.state === "healthy" ? "Healthy" : intel?.state === "degraded" ? "Degraded" : "Idle"}
    · {intel?.channels ?? 0} channels · {intel?.alts ?? 0} alts
  </span>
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
  <span class="telemetry-item" class:muted-on={quiet}>
    <button class="tiny" type="button" aria-pressed={quiet} onclick={() => onmute?.()}>{muteText}</button>
    <button class="tiny" type="button" onclick={() => onmuteFor?.(15)}>15m</button>
    <button class="tiny" type="button" onclick={() => onmuteFor?.(30)}>30m</button>
    <button class="tiny" type="button" onclick={() => onmuteFor?.(60)}>60m</button>
  </span>
  <button class="tiny" type="button" onclick={() => onhud?.()}>{hudOpen ? "Fly HUD on" : "Fly HUD"}</button>
  <button
    class="linkish telemetry-version"
    onclick={onsettings}
    aria-label={updateAvailable ? `${versionLabel}, update available. Open settings.` : `${versionLabel}. Open settings.`}
  >
    {versionLabel}
    {#if updateAvailable}
      <span class="update-pip" aria-hidden="true"></span>
    {/if}
  </button>
</footer>
