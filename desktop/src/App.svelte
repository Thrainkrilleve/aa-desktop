<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api, type LauncherLink, type ModuleView, type RuntimeConfig, type ServerPreview, type ServerView, type SessionView, type UpdateView } from "./lib/api";
  import PilotStats from "./PilotStats.svelte";

  let servers = $state<ServerView[]>([]);
  let session = $state<SessionView | null>(null);
  let links = $state<LauncherLink[]>([]);
  let modules = $state<ModuleView[]>([]);
  let config = $state<RuntimeConfig | null>(null);
  let error = $state("");
  let busy = $state("");
  let showAdd = $state(false);
  let name = $state("");
  let url = $state("");
  let preview = $state<ServerPreview | null>(null);
  let confirmRemove = $state(false);
  let diagnostics = $state("");
  let update = $state<UpdateView | null>(null);
  let updateTimer: ReturnType<typeof setInterval> | undefined;

  const active = $derived(servers.find((server) => server.active) ?? null);
  const pilotstats = $derived(modules.find((module) => module.id === "pilotstats") ?? null);

  async function loadSignedIn() {
    links = await api.launcher();
    modules = await api.modules();
  }

  function fail(caught: unknown) {
    error = caught instanceof Error ? caught.message : "something went wrong";
  }

  async function refreshServers() {
    servers = await api.listServers();
  }

  async function refreshSession() {
    session = await api.session();
    links = [];
    modules = [];
    if (session.signedIn) {
      await loadSignedIn();
    }
  }

  async function refreshUpdate() {
    try {
      update = await api.updateStatus();
    } catch {
      update = null;
    }
  }

  async function checkUpdate() {
    error = "";
    try {
      update = await api.updateCheck();
    } catch (caught) {
      fail(caught);
    }
  }

  async function installUpdate() {
    error = "";
    try {
      await api.updateInstall();
    } catch (caught) {
      fail(caught);
      await refreshUpdate();
    }
  }

  onMount(async () => {
    await refreshUpdate();
    // The core checks on its own every few hours; this only re-reads it.
    updateTimer = setInterval(refreshUpdate, 60_000);
    try {
      config = await api.runtimeConfig();
      await refreshServers();
      if (active) {
        await refreshSession();
      } else {
        session = await api.session();
      }
    } catch (caught) {
      fail(caught);
    }
  });

  onDestroy(() => {
    if (updateTimer) {
      clearInterval(updateTimer);
    }
  });

  async function select(id: string) {
    error = "";
    busy = "select";
    try {
      session = await api.selectServer(id);
      await refreshServers();
      links = [];
      modules = [];
      if (session.signedIn) {
        await loadSignedIn();
      }
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function lookUp() {
    error = "";
    preview = null;
    busy = "preview";
    try {
      preview = await api.previewServer(url);
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function confirmAdd() {
    error = "";
    busy = "add";
    try {
      await api.addServer(name, url);
      showAdd = false;
      preview = null;
      name = "";
      url = "";
      await refreshServers();
      await refreshSession();
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function signIn() {
    error = "";
    busy = "login";
    try {
      session = await api.signIn();
      links = [];
      modules = [];
      if (session.signedIn) {
        await loadSignedIn();
      }
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function signOut() {
    error = "";
    busy = "logout";
    try {
      session = await api.signOut();
      links = [];
      modules = [];
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function remove() {
    if (!active) {
      return;
    }
    error = "";
    busy = "remove";
    try {
      await api.removeServer(active.id);
      confirmRemove = false;
      await refreshServers();
      await refreshSession();
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function openLink(id: string) {
    error = "";
    try {
      await api.openLink(id);
    } catch (caught) {
      fail(caught);
    }
  }

  async function toggleDev(enabled: boolean) {
    error = "";
    try {
      config = await api.setAllowHttpLocalhost(enabled);
    } catch (caught) {
      fail(caught);
      config = await api.runtimeConfig();
    }
  }

  async function copyDiagnostics() {
    try {
      diagnostics = await api.diagnostics();
      await navigator.clipboard.writeText(diagnostics);
    } catch (caught) {
      fail(caught);
    }
  }
</script>

<div class="app">
  <aside class="rail">
    <h1>AA Desktop</h1>
    <p class="muted">Alliance Auth servers</p>
    {#each servers as server (server.id)}
      <button class="server" class:active={server.active} onclick={() => select(server.id)}>
        {server.displayName}
        <span class="host">{server.hostUnicode}</span>
      </button>
    {/each}
    <div class="row">
      <button onclick={() => { showAdd = !showAdd; preview = null; error = ""; }}>Add server</button>
    </div>
    {#if config?.canEnableHttpLocalhost}
      <label class="check">
        <input
          type="checkbox"
          checked={config.allowHttpLocalhost}
          onchange={(event) => toggleDev(event.currentTarget.checked)}
        />
        <span>Development servers (localhost only)</span>
      </label>
    {/if}
    {#if update}
      <p class="muted version">
        AA Desktop {update.currentVersion}
        {#if update.enabled}
          <button onclick={checkUpdate} disabled={update.installing}>Check for updates</button>
        {:else}
          <br />This build does not update itself.
        {/if}
      </p>
    {/if}
  </aside>

  <main class="main">
    {#if error}
      <div class="banner error">{error}</div>
    {/if}

    {#if update?.available}
      <section class="card">
        <h2>AA Desktop {update.available} is available</h2>
        {#if update.notes}
          <pre class="notes">{update.notes}</pre>
        {/if}
        <p class="muted">The download is checked against this app's signing key before it installs. The app restarts afterwards.</p>
        <div class="row">
          <button class="primary" onclick={installUpdate} disabled={update.installing}>
            {update.installing ? "Installing…" : "Install and restart"}
          </button>
        </div>
      </section>
    {:else if update?.error}
      <div class="banner">{update.error}</div>
    {/if}

    {#if showAdd}
      <section class="card">
        <h2>Add a server</h2>
        <p class="muted">Paste the origin, for example https://auth.example.com. The app checks TLS and shows the host before saving it.</p>
        <label for="name">Display name</label>
        <input id="name" type="text" bind:value={name} autocomplete="off" />
        <label for="url">Alliance Auth URL</label>
        <input id="url" type="url" bind:value={url} placeholder="https://auth.example.com" autocomplete="off" />
        <div class="row">
          <button onclick={lookUp} disabled={busy !== ""}>{busy === "preview" ? "Checking…" : "Check server"}</button>
        </div>
        {#if preview}
          <p>
            Host: {preview.hostUnicode}
            {#if preview.hostUnicode !== preview.hostAscii}
              ({preview.hostAscii})
            {/if}
          </p>
          <p>TLS: {preview.tls === "verified" ? "verified by the system trust store" : "development server, no TLS"}</p>
          <p>OIDC client: {preview.clientId}</p>
          {#each preview.warnings as warning}
            <div class="banner">{warning}</div>
          {/each}
          <div class="row">
            <button class="primary" onclick={confirmAdd} disabled={busy !== "" || name.trim() === ""}>Save server</button>
          </div>
        {/if}
      </section>
    {/if}

    {#if !active}
      <section class="card">
        <h2>No server yet</h2>
        <p>Add an Alliance Auth server to sign in and open the apps you can already see on the site.</p>
      </section>
    {:else}
      {#if session?.warning}
        <div class="banner">{session.warning}</div>
      {/if}
      {#if session?.persistence === "session-only"}
        <div class="banner">This sign-in is kept in memory only. It ends when you quit the app. Nothing is written to a file.</div>
      {/if}
      <section class="card">
        <h2>{active.displayName}</h2>
        <p>{active.baseUrl}</p>
        {#if active.mixedScript}
          <div class="banner">This host mixes Unicode scripts. Compare {active.hostUnicode} with {active.hostAscii}.</div>
        {/if}
        {#if session?.signedIn}
          <p>
            Signed in as {session.mainCharacter ?? session.username}
            {#if session.stateName}
              · {session.stateName}
            {/if}
          </p>
          <p class="muted">Refresh token storage: {session.persistence === "keychain" ? "OS keychain" : "memory only"}</p>
          <div class="row">
            <button onclick={signOut} disabled={busy !== ""}>{busy === "logout" ? "Signing out…" : "Sign out"}</button>
            <button onclick={() => { confirmRemove = true; }}>Remove server</button>
          </div>
        {:else}
          <p>Sign in opens Alliance Auth in your system browser. The app never sees your password.</p>
          <div class="row">
            <button class="primary" onclick={signIn} disabled={busy !== ""}>
              {busy === "login" ? "Waiting for the browser…" : "Sign in"}
            </button>
            <button onclick={() => { confirmRemove = true; }}>Remove server</button>
          </div>
        {/if}
        {#if confirmRemove}
          <div class="banner">
            Remove {active.displayName}? The saved sign-in for this server is deleted from the keychain.
            <div class="row">
              <button class="danger" onclick={remove} disabled={busy !== ""}>Remove</button>
              <button onclick={() => { confirmRemove = false; }}>Cancel</button>
            </div>
          </div>
        {/if}
      </section>

      {#if session?.signedIn}
        <section class="card apps">
          <h2>Apps</h2>
          <p class="muted">These are the Alliance Auth menu items you can see. Each one opens in the system browser.</p>
          {#if links.length === 0}
            <p>No apps are visible for this account.</p>
          {/if}
          {#each links as link (link.id)}
            <button onclick={() => openLink(link.id)}>
              <span>{link.label}</span>
              {#if link.count !== null}
                <span>{link.count}</span>
              {/if}
            </button>
          {/each}
        </section>
        {#if pilotstats}
          {#key active.id}
            <PilotStats module={pilotstats} />
          {/key}
        {/if}
      {/if}
    {/if}

    <div class="row">
      <button onclick={copyDiagnostics}>Copy diagnostics</button>
    </div>
    {#if diagnostics}
      <pre class="muted">{diagnostics}</pre>
    {/if}
  </main>
</div>
