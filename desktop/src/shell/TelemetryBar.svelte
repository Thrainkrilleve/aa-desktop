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

<footer class="telemetry" title={quiet ? muteText : "Alerts on"}>
  <span title={`Watcher ${intel?.state ?? "idle"} · ${intel?.channels ?? 0} channels`}>
    <span class="status-dot" class:ok={intel?.state === "healthy"} class:bad={intel?.state === "degraded"}></span>
    Watcher
  </span>
  <span title={`Logs ${label}`}>
    <span class="status-dot" class:ok={label === "Watching"} class:warn={label === "Paused"}></span>
    Logs
  </span>
  <span title={watch?.status.parseVersion ? `Parser v${watch.status.parseVersion}${watch.status.parserBehind ? `, ${watch.status.parserBehind} behind` : " in sync"}` : "Parser not reported"}>
    <span class="status-dot" class:ok={!!watch?.status.parseVersion && !watch.status.parserBehind}></span>
    Parser
  </span>
  <span title={last ? `Last upload ${when(last.at)} · ${last.result}` : "No uploads yet"}>
    <span class="status-dot"></span>
    Upload
  </span>
  <span title={server ? `${server.hostUnicode} · ${session?.signedIn ? "signed in" : "signed out"}` : "No server"}>
    <span class="status-dot" class:ok={session?.signedIn}></span>
    {session?.signedIn ? "Signed in" : "Signed out"}
  </span>
  <details class="status-more">
    <summary>More</summary>
    {#if watch?.enabled}<button type="button" onclick={ontoggle}>{watch.paused ? "Resume" : "Pause"}</button>{/if}
    <button type="button" onclick={onuploader}>Uploader</button>
    <button type="button" onclick={onresync}>Re-sync</button>
    <button type="button" onclick={() => onhud?.()}>{hudOpen ? "Fly HUD on" : "Fly HUD"}</button>
    <button type="button" onclick={() => onmuteFor?.(15)}>Mute 15m</button>
    <button type="button" onclick={() => onmuteFor?.(30)}>Mute 30m</button>
    <button type="button" onclick={() => onmuteFor?.(60)}>Mute 60m</button>
  </details>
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
