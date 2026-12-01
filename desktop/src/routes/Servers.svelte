<script lang="ts">
  import { onMount } from "svelte";
  import {
    api,
    type RuntimeConfig,
    type ServerPreview,
    type ServerView,
    type SessionView,
    type SoundEdit,
    type SoundPrefs,
    type UpdateView,
  } from "../lib/api";
  import { eachKey } from "../lib/each-key";
  import { TONES } from "../lib/sound-prefs";

  let {
    servers,
    active,
    session,
    config,
    update,
    busy,
    showAdd,
    name = $bindable(),
    url = $bindable(),
    preview,
    confirmRemove,
    diagnostics,
    onlookup,
    onadd,
    onrename,
    onsignin,
    onsignout,
    onremove,
    onconfirmremove,
    oncancelremove,
    ontoggledev,
    oncheckupdate,
    oninstallupdate,
    ondiagnostics,
    ondebug,
    ontestalert,
    onchooselogs,
    sound = null,
    onsound,
    onpreview,
    onpicksound,
    onshowadd,
  }: {
    servers: ServerView[];
    active: ServerView | null;
    session: SessionView | null;
    config: RuntimeConfig | null;
    update: UpdateView | null;
    busy: string;
    showAdd: boolean;
    name: string;
    url: string;
    preview: ServerPreview | null;
    confirmRemove: boolean;
    diagnostics: string;
    onlookup: () => void;
    onadd: () => void;
    onrename: (value: string) => void;
    onsignin: () => void;
    onsignout: () => void;
    onremove: () => void;
    onconfirmremove: (value: boolean) => void;
    oncancelremove: () => void;
    ontoggledev: (enabled: boolean) => void;
    oncheckupdate: () => void;
    oninstallupdate: () => void;
    ondiagnostics: () => void;
    ondebug: () => void;
    ontestalert: () => void;
    onchooselogs: () => void;
    sound?: SoundPrefs | null;
    onsound?: (edit: SoundEdit) => void;
    onpreview?: (kind: "hostile" | "capital") => void;
    onpicksound?: () => void;
    onshowadd: () => void;
  } = $props();

  let autostart = $state(false);
  let autostartError = $state("");
  let closeToTray = $state(false);

  function installLabel(current: UpdateView): string {
    if (current.downloadTotal && current.downloadTotal > 0) {
      const percent = Math.min(100, Math.round((100 * current.downloaded) / current.downloadTotal));
      return `Downloading ${percent}%`;
    }
    return "Downloading…";
  }

  onMount(() => {
    api
      .autostartEnabled()
      .then((enabled) => {
        autostart = enabled;
      })
      .catch(() => {
        autostart = false;
      });
    void api.intelCloseToTray().then((enabled) => {
      closeToTray = enabled;
    }).catch(() => {});
  });

  async function toggleAutostart(enabled: boolean) {
    autostartError = "";
    try {
      autostart = await api.setAutostart(enabled);
    } catch (caught) {
      autostartError = caught instanceof Error ? caught.message : "something went wrong";
      autostart = await api.autostartEnabled().catch(() => autostart);
    }
  }
</script>

<section class="card">
  <h2>This server</h2>
  {#if !active}
    <p>Add an Alliance Auth server to sign in.</p>
  {:else}
    <label for="server-name">Display name</label>
    <input id="server-name" type="text" bind:value={name} autocomplete="off" />
    <div class="row">
      <button onclick={() => onrename(name)} disabled={busy !== "" || name.trim() === ""}>Save name</button>
    </div>
    <p class="muted">{active.baseUrl}</p>
    {#if active.mixedScript}
      <div class="banner">This host mixes Unicode scripts. Compare {active.hostUnicode} with {active.hostAscii}.</div>
    {/if}
    {#if session?.warning}
      <div class="banner">{session.warning}</div>
    {/if}
    {#if session?.persistence === "session-only"}
      <div class="banner">This sign-in is kept in memory only. It ends when you quit the app. Nothing is written to a file.</div>
    {/if}
    {#if session?.signedIn}
      <p>
        Signed in as {session.mainCharacter ?? session.username}
        {#if session.stateName}
          · {session.stateName}
        {/if}
        {#if session.isSuperuser}
          · Superuser
        {/if}
        {#if session.isStaff}
          · Staff
        {/if}
      </p>
      {#if session.groups.length > 0}
        <p class="muted">Groups: {session.groups.join(", ")}</p>
      {/if}
      {#if session.smartGroups.length > 0}
        <p class="muted">Smart groups: {session.smartGroups.map((group) => group.name).join(", ")}</p>
      {/if}
      <p class="muted">Refresh token storage: {session.persistence === "keychain" ? "OS keychain" : "memory only"}</p>
      <div class="row">
        <button onclick={onsignout} disabled={busy !== ""}>{busy === "logout" ? "Signing out…" : "Sign out"}</button>
        <button onclick={() => onconfirmremove(true)}>Remove server</button>
      </div>
    {:else}
      <p>Sign in opens Alliance Auth in your system browser. The app never sees your password.</p>
      <div class="row">
        <button class="primary" onclick={onsignin} disabled={busy !== ""}>
          {busy === "login" ? "Waiting for the browser…" : "Sign in"}
        </button>
        <button onclick={() => onconfirmremove(true)}>Remove server</button>
      </div>
    {/if}
    {#if confirmRemove}
      <div class="banner">
        Remove {active.displayName}? The saved sign-in for this server is deleted from the keychain.
        <div class="row">
          <button class="danger" onclick={onremove} disabled={busy !== ""}>Remove</button>
          <button onclick={oncancelremove}>Cancel</button>
        </div>
      </div>
    {/if}
  {/if}
  <p class="muted">Admin pages and ESI scope grants open in the system browser. They are not shown inside this window.</p>
  <p class="muted">{servers.length} server{servers.length === 1 ? "" : "s"} saved. Switch from the icon rail.</p>
</section>

<section class="card">
  <h2>Add a server</h2>
  <p class="muted">Paste the origin, for example https://auth.example.com. The name comes from the site, and sign-in opens in your browser.</p>
  {#if !showAdd}
    <button onclick={onshowadd}>Add server</button>
  {:else}
    <label for="url">Alliance Auth URL</label>
    <input id="url" type="url" bind:value={url} placeholder="https://auth.example.com" autocomplete="off" />
    <div class="row">
      <button class="primary" onclick={onadd} disabled={busy !== "" || url.trim() === ""}>
        {busy === "add" ? "Waiting for the browser…" : "Sign in"}
      </button>
    </div>
  {/if}
</section>

{#if config?.canEnableHttpLocalhost}
  <section class="card">
    <label class="check">
      <input
        type="checkbox"
        checked={config.allowHttpLocalhost}
        onchange={(event) => ontoggledev(event.currentTarget.checked)}
      />
      <span>Development servers (localhost only)</span>
    </label>
  </section>
{/if}

<section class="card">
  <h2>Intel</h2>
  <p class="muted">The watcher reads EVE chat logs and gamelogs on this computer. Test Alert stays here, not on the map.</p>
  <div class="row">
    <button onclick={onchooselogs}>Choose EVE logs folder</button>
    <button onclick={ontestalert}>Test Alert</button>
  </div>
  {#if sound}
    <label class="check">Volume
      <input type="range" min="0" max="1" step="0.05" value={sound.volume} onchange={(event) => onsound?.({ volume: Number(event.currentTarget.value) })} />
    </label>
    <label class="check">Hostile sound
      <select value={sound.hostile} onchange={(event) => onsound?.({ hostile: event.currentTarget.value })}>
        {#each TONES as tone, index (eachKey(tone, index))}
          <option value={tone} disabled={tone === "custom" && !sound.custom}>{tone}</option>
        {/each}
      </select>
    </label>
    <label class="check">Capital / cyno sound
      <select value={sound.capital} onchange={(event) => onsound?.({ capital: event.currentTarget.value })}>
        {#each TONES as tone, index (eachKey(`${tone}-capital`, index))}
          <option value={tone} disabled={tone === "custom" && !sound.custom}>{tone}</option>
        {/each}
      </select>
    </label>
    <div class="row">
      <button type="button" onclick={() => onpreview?.("hostile")}>Preview hostile</button>
      <button type="button" onclick={() => onpreview?.("capital")}>Preview capital</button>
      <button type="button" onclick={onpicksound}>Choose custom sound</button>
    </div>
    <div class="row">
      <button type="button" onclick={() => onsound?.({ muteMinutes: 15 })}>Mute 15 min</button>
      <button type="button" onclick={() => onsound?.({ muteMinutes: 30 })}>Mute 30 min</button>
      <button type="button" onclick={() => onsound?.({ muteMinutes: 60 })}>Mute 60 min</button>
      <button type="button" onclick={() => onsound?.({ muteMinutes: 0, muted: false })}>Clear mute</button>
    </div>
    <p class="muted">Ping, deep, and soft are generated tones in the app. A custom file is copied into app data and is not a web page.</p>
  {/if}
</section>

<section class="card">
  <h2>App</h2>
  <label class="check">
    <input type="checkbox" checked={autostart} onchange={(event) => toggleAutostart(event.currentTarget.checked)} />
    <span>Start AA Desktop when I sign in to my computer (opens in the tray)</span>
  </label>
  {#if autostartError}
    <p class="muted">{autostartError}</p>
  {/if}
  <label class="check">
    <input
      type="checkbox"
      checked={closeToTray}
      onchange={(event) => {
        closeToTray = event.currentTarget.checked;
        void api.intelSetCloseToTray(closeToTray);
      }}
    />
    <span>Close button minimizes to the tray</span>
  </label>
  <p class="muted">
    {closeToTray
      ? "The window hides to the tray. Quit in the tray menu exits. The first time, a notice explains that."
      : "The close button and Alt+F4 quit. Quit in the tray menu always exits."}
  </p>
  {#if update}
    <p class="muted">AA Desktop {update.currentVersion}</p>
    <div class="row">
      <button onclick={oncheckupdate} disabled={update.installing}>Check for updates</button>
    </div>
    {#if update.status}
      <p class="muted">{update.status}</p>
    {/if}
    {#if update.available}
      <p>AA Desktop {update.available} is ready.</p>
      {#if update.notes}
        <pre class="notes">{update.notes}</pre>
      {/if}
      <p class="muted">The download is checked against this app's signing key before it installs. The app restarts only after you click Update & Restart.</p>
      <button class="primary" onclick={oninstallupdate} disabled={update.installing}>
        {update.installing ? installLabel(update) : "Update & Restart"}
      </button>
    {/if}
    {#if update.error}
      <p class="muted">{update.error}</p>
    {/if}
  {/if}
  <div class="row">
    <button onclick={ondiagnostics}>Copy diagnostics</button>
    <button type="button" onclick={ondebug}>Debug</button>
  </div>
  {#if diagnostics}
    <pre class="muted">{diagnostics}</pre>
  {/if}
</section>
