<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import {
    api,
    type LauncherLink,
    type LinkedCharacter,
    type ModuleView,
    type RecentResult,
    type RuntimeConfig,
    type ServerPreview,
    type ServerView,
    type SessionView,
    type UpdateView,
    type WatchView,
  } from "./lib/api";
  import type { Route } from "./lib/routes";
  import Dashboard from "./routes/Dashboard.svelte";
  import LogUploader from "./routes/LogUploader.svelte";
  import ReadShell from "./routes/ReadShell.svelte";
  import Servers from "./routes/Servers.svelte";
  import Inspector, { type Selection } from "./shell/Inspector.svelte";
  import ModuleRail from "./shell/ModuleRail.svelte";
  import ServerRail from "./shell/ServerRail.svelte";
  import TelemetryBar from "./shell/TelemetryBar.svelte";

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
  let watch = $state<WatchView | null>(null);
  let route = $state<Route>("dashboard");
  let selection = $state<Selection>(null);
  let inspectorOpen = $state(true);
  let narrow = $state(false);
  let updateTimer: ReturnType<typeof setInterval> | undefined;
  let watchTimer: ReturnType<typeof setInterval> | undefined;

  const active = $derived(servers.find((server) => server.active) ?? null);
  const pilotstats = $derived(modules.find((module) => module.id === "pilotstats") ?? null);
  const watching = $derived(Boolean(watch?.enabled && !watch.paused && watch.status.state === "watching"));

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

  async function refreshWatch() {
    if (!active) {
      watch = null;
      return;
    }
    try {
      watch = await api.pilotstatsView();
    } catch {
      watch = null;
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

  onMount(() => {
    const media = window.matchMedia("(max-width: 1080px)");
    const applyWidth = () => {
      narrow = media.matches;
      if (media.matches) {
        inspectorOpen = false;
      }
    };
    applyWidth();
    media.addEventListener("change", applyWidth);
    updateTimer = setInterval(refreshUpdate, 60_000);
    watchTimer = setInterval(refreshWatch, 10_000);
    void (async () => {
      await refreshUpdate();
      try {
        config = await api.runtimeConfig();
        await refreshServers();
        if (active) {
          await refreshSession();
        } else {
          session = await api.session();
        }
        await refreshWatch();
      } catch (caught) {
        fail(caught);
      }
    })();
    return () => media.removeEventListener("change", applyWidth);
  });

  onDestroy(() => {
    if (updateTimer) {
      clearInterval(updateTimer);
    }
    if (watchTimer) {
      clearInterval(watchTimer);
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
      const chosen = servers.find((server) => server.id === id) ?? null;
      selection = chosen ? { kind: "server", server: chosen } : null;
      await refreshWatch();
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  function addServer() {
    route = "settings";
    showAdd = true;
    preview = null;
    error = "";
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
      await refreshWatch();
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
      await refreshWatch();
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
      await refreshWatch();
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
      selection = null;
      await refreshServers();
      await refreshSession();
      await refreshWatch();
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function openAdmin() {
    error = "";
    try {
      await api.openAdmin();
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

  async function toggleWatch() {
    if (!watch?.enabled) {
      route = "uploader";
      return;
    }
    error = "";
    try {
      watch = await api.pilotstatsSetPaused(!watch.paused);
    } catch (caught) {
      fail(caught);
      await refreshWatch();
    }
  }

  function chooseCharacter(character: LinkedCharacter) {
    selection = { kind: "character", character };
    inspectorOpen = true;
  }

  function chooseUpload(result: RecentResult) {
    selection = { kind: "upload", result };
    inspectorOpen = true;
  }
</script>

<div class="deck" class:inspector-closed={!inspectorOpen}>
  <ServerRail {servers} onselect={select} onadd={addServer} />
  <ModuleRail
    server={active}
    {session}
    {route}
    {links}
    {watching}
    onnavigate={(next) => {
      route = next;
    }}
    onadmin={openAdmin}
  />
  <main class="workspace">
    <div class="workspace-bar">
      <button onclick={() => (inspectorOpen = !inspectorOpen)}>
        {inspectorOpen ? "Hide inspector" : "Show inspector"}
      </button>
      {#if narrow}
        <span class="muted">Narrow window: the inspector stays out of the way until you open it.</span>
      {/if}
    </div>
    {#if error}
      <div class="banner error">{error}</div>
    {/if}
    {#if route === "dashboard"}
      <Dashboard {session} {modules} {watch} oncharacter={chooseCharacter} onupload={chooseUpload} />
    {:else if route === "leaderboard"}
      <ReadShell
        title="Leaderboard"
        detail="The Pilot Stats leaderboard will read this server's desktop API. That read endpoint is not wired in this build."
      />
    {:else if route === "my-stats"}
      <ReadShell
        title="My Stats"
        detail="Your Pilot Stats summary will read this server's desktop API. That read endpoint is not wired in this build."
      />
    {:else if route === "uploader"}
      {#key active?.id ?? "none"}
        <LogUploader module={pilotstats} signedIn={session?.signedIn ?? false} onselect={chooseUpload} />
      {/key}
    {:else}
      <Servers
        {servers}
        {active}
        {session}
        {config}
        {update}
        {busy}
        {showAdd}
        bind:name
        bind:url
        {preview}
        {confirmRemove}
        {diagnostics}
        onlookup={lookUp}
        onadd={confirmAdd}
        onsignin={signIn}
        onsignout={signOut}
        onremove={remove}
        onconfirmremove={(value) => {
          confirmRemove = value;
        }}
        oncancelremove={() => {
          confirmRemove = false;
        }}
        ontoggledev={toggleDev}
        oncheckupdate={checkUpdate}
        oninstallupdate={installUpdate}
        ondiagnostics={copyDiagnostics}
        onshowadd={() => {
          showAdd = true;
          preview = null;
        }}
      />
    {/if}
  </main>
  {#if inspectorOpen}
    <Inspector {selection} onclose={() => (inspectorOpen = false)} />
  {/if}
  <TelemetryBar
    server={active}
    {session}
    {watch}
    onuploader={() => {
      route = "uploader";
    }}
    ontoggle={toggleWatch}
  />
</div>
