<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { beep } from "./lib/beep";
  import { playClip, toneFor, type SoundPrefs } from "./lib/sound-prefs";
  import { followNav, showsIntelDeck } from "./lib/navigate";
  import { keepSession, restoreOnLaunch, shouldLoadServerInfo } from "./lib/restore";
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
    type AlertRules,
    type SoundEdit,
    type IntelAlert,
    type IntelAlt,
    type IntelHealth,
    type IntelSnapshot,
    type TickerRow,
    type UpdateView,
    type WatchView,
  } from "./lib/api";
  import type { Route } from "./lib/routes";
  import { needsMasterPrompt, signedInLabel } from "./lib/account";
  import { sessionIdOf } from "./lib/pilotstats";
  import Compare from "./routes/Compare.svelte";
  import Dashboard from "./routes/Dashboard.svelte";
  import Events from "./routes/Events.svelte";
  import FleetDetail from "./routes/FleetDetail.svelte";
  import Fleets from "./routes/Fleets.svelte";
  import Leaderboard from "./routes/Leaderboard.svelte";
  import LogUploader from "./routes/LogUploader.svelte";
  import MyStats from "./routes/MyStats.svelte";
  import Privacy from "./routes/Privacy.svelte";
  import IntelMap from "./routes/IntelMap.svelte";
  import LocalScan from "./routes/LocalScan.svelte";
  import Debug from "./routes/Debug.svelte";
  import Servers from "./routes/Servers.svelte";
  import PerfOverlay from "./shell/PerfOverlay.svelte";
  import Timers from "./routes/Timers.svelte";
  import SessionDetail from "./routes/SessionDetail.svelte";
  import Uploads from "./routes/Uploads.svelte";
  import Inspector, { type Selection } from "./shell/Inspector.svelte";
  import ModuleRail from "./shell/ModuleRail.svelte";
  import type { HudView } from "./lib/hud";
  import { setPerfOverlay, subscribeOverlay } from "./lib/perf";
  import { dismissTrouble, onViewDetails, subscribeTrouble, viewDetails, type Trouble } from "./lib/trouble";
  import AlertStrip from "./shell/AlertStrip.svelte";
  import FlyHud from "./shell/FlyHud.svelte";
  import TopBar from "./shell/TopBar.svelte";
  import TelemetryBar from "./shell/TelemetryBar.svelte";

  let servers = $state<ServerView[]>([]);
  let session = $state<SessionView | null>(null);
  let links = $state<LauncherLink[]>([]);
  let modules = $state<ModuleView[]>([]);
  let config = $state<RuntimeConfig | null>(null);
  let error = $state("");
  let busy = $state("");
  let showAdd = $state(false);
  let masterPrompt = $state(false);
  let name = $state("");
  let url = $state("");
  let preview = $state<ServerPreview | null>(null);
  let confirmRemove = $state(false);
  let diagnostics = $state("");
  let update = $state<UpdateView | null>(null);
  let intelAlts = $state<IntelAlt[]>([]);
  let ticker = $state<TickerRow[]>([]);
  let intelRules = $state<AlertRules | null>(null);
  let intelHealth = $state<IntelHealth | null>(null);
  let alertText = $state("");
  let banner = $state<IntelAlert | null>(null);
  let bannerAt = $state(0);
  let unlistens: Array<() => void> = [];
  let workspace = $state<HTMLElement | null>(null);
  let restoring = $state(true);
  let restoreEpoch = 0;
  let watch = $state<WatchView | null>(null);
  let route = $state<Route>("dashboard");
  let toast = $state<Trouble | null>(null);
  let focusLog = $state<number | null>(null);
  let showPerf = $state(false);
  let focusAlt = $state<IntelAlt | null>(null);
  let sound = $state<SoundPrefs | null>(null);
  let flyOnly = $state(typeof window !== "undefined" && new URLSearchParams(window.location.search).get("fly") === "1");
  let hudOpen = $state(false);
  let nextHop = $state("");
  let hudSecurity = $state(0);
  let hudRegion = $state("");
  let sessionFocus = $state(0);
  let fleetFocus = $state(0);
  let compareIds = $state<number[]>([]);
  let selection = $state<Selection>(null);
  let inspectorOpen = $state(false);
  let narrow = $state(false);
  let updateTimer: ReturnType<typeof setInterval> | undefined;
  let watchTimer: ReturnType<typeof setInterval> | undefined;

  const active = $derived(servers.find((server) => server.active) ?? null);
  let namedFor = "";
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
    const timer = setInterval(() => {
      void refreshUpdate();
    }, 400);
    try {
      await api.updateInstall();
    } catch (caught) {
      fail(caught);
    } finally {
      clearInterval(timer);
      await refreshUpdate();
    }
  }

  $effect(() => {
    const id = active?.id ?? "";
    if (id !== namedFor) {
      namedFor = id;
      name = active?.displayName ?? "";
    }
  });

  const hudView = $derived.by((): HudView => {
    const alt = intelAlts.find((item) => item.systemName) ?? intelAlts[0];
    const hostile = ticker.find((row) => !row.clear);
    return {
      alt: alt?.name ?? "",
      system: alt?.systemName ?? "",
      security: hudSecurity,
      region: hudRegion,
      hostileJumps: hostile?.jumps ?? null,
      hostileText: hostile ? `${hostile.system} · ${hostile.detail}` : "",
      nextHop,
    };
  });

  $effect(() => {
    if (!hudOpen || flyOnly) {
      return;
    }
    const view = hudView;
    void api.hudPublish(view).catch(() => {});
  });

  onMount(() => {
    const stopTrouble = subscribeTrouble((item) => {
      toast = item;
    });
    const stopOverlay = subscribeOverlay((enabled) => {
      showPerf = enabled;
    });
    onViewDetails((logId) => {
      focusLog = logId;
      route = "debug";
    });
    void api.debugSettings().then((value) => {
      showPerf = value.overlay;
      setPerfOverlay(value.overlay);
    }).catch(() => {});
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
        const epoch = restoreEpoch;
        const restored = await restoreOnLaunch({
          servers: () => api.listServers(),
          session: () => api.session(),
        });
        servers = restored.servers;
        session = keepSession(session, restored.session, epoch !== restoreEpoch);
        if (session && shouldLoadServerInfo(session)) {
          await loadSignedIn();
        }
        await refreshWatch();
      } catch (caught) {
        fail(caught);
      } finally {
        restoring = false;
      }
    })();
    void api.intelSnapshot().then(applyIntel).catch(() => {});
    void api.intelSound().then((prefs) => {
      sound = prefs;
    }).catch(() => {});
    const onKey = (event: KeyboardEvent) => {
      if (event.ctrlKey && event.shiftKey && event.key.toLowerCase() === "m") {
        event.preventDefault();
        void updateSound({ muted: !(sound?.muted ?? false) });
      }
    };
    window.addEventListener("keydown", onKey);
    void Promise.all([
      listen<IntelHealth>("intel-health", (event) => {
        intelHealth = event.payload;
      }),
      listen<IntelAlt[]>("intel-alts", (event) => {
        intelAlts = event.payload;
      }),
      listen<TickerRow[]>("intel-ticker", (event) => {
        ticker = event.payload;
      }),
      listen<AlertRules>("intel-rules", (event) => {
        intelRules = event.payload;
      }),
      listen<SoundPrefs>("alert-sound", (event) => {
        sound = event.payload;
      }),
      listen<IntelAlert>("intel-alert", (event) => {
        banner = event.payload;
        bannerAt = Math.floor(Date.now() / 1000);
        alertText = `${event.payload.jumps}j ${event.payload.system} · ${event.payload.detail}`;
        if (event.payload.sound) {
          void playTone(event.payload.tone || "ping");
        }
      }),
      listen("hud-closed", () => {
        hudOpen = false;
      }),
      listen<SessionView>("auth-session", (event) => {
        restoreEpoch += 1;
        session = event.payload;
        restoring = false;
        if (shouldLoadServerInfo(event.payload)) {
          void loadSignedIn().catch((caught) => fail(caught));
        }
      }),
    ]).then((stops) => {
      unlistens = stops;
    });
    return () => {
      stopTrouble();
      stopOverlay();
      media.removeEventListener("change", applyWidth);
      window.removeEventListener("keydown", onKey);
      for (const stop of unlistens) {
        stop();
      }
    };
  });

  function applyIntel(snapshot: IntelSnapshot) {
    intelHealth = snapshot.health;
    intelAlts = snapshot.alts;
    ticker = snapshot.ticker;
    intelRules = snapshot.rules;
  }

  async function updateSound(edit: SoundEdit) {
    try {
      sound = await api.intelSound(edit);
    } catch (caught) {
      fail(caught);
    }
  }

  async function playTone(id: string) {
    try {
      const url = await api.intelSoundClip(id);
      await playClip(url, sound?.volume ?? 0.6);
    } catch {
      beep();
    }
  }

  async function previewSound(kind: "hostile" | "capital") {
    if (!sound) {
      return;
    }
    await playTone(toneFor(kind, sound));
  }

  async function pickSound() {
    try {
      sound = await api.intelPickSound();
    } catch (caught) {
      fail(caught);
    }
  }

  async function saveRules(next: AlertRules) {
    try {
      applyIntel(await api.intelSetRules(next));
    } catch (caught) {
      fail(caught);
    }
  }

  async function testAlert() {
    error = "";
    try {
      const alert = await api.intelTestAlert();
      alertText = `${alert.jumps}j ${alert.system} · ${alert.detail}`;
      if (alert.sound) {
        void playTone(alert.tone || "ping");
      }
    } catch (caught) {
      fail(caught);
    }
  }

  async function chooseLogs() {
    try {
      applyIntel(await api.intelChooseFolder());
    } catch (caught) {
      fail(caught);
    }
  }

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
    let createdId: string | null = null;
    try {
      const looked = await api.previewServer(url);
      preview = looked;
      const label = looked.siteName?.trim() || looked.hostUnicode;
      const created = await api.addServer(label, url);
      createdId = created.id;
      session = await api.signIn();
      showAdd = false;
      preview = null;
      url = "";
      await refreshServers();
      links = [];
      modules = [];
      if (session.signedIn) {
        await loadSignedIn();
      }
      await refreshWatch();
      masterPrompt = needsMasterPrompt(session);
    } catch (caught) {
      if (createdId) {
        try {
          await api.removeServer(createdId);
        } catch {
          // The server may already be gone if sign-in never started.
        }
        await refreshServers();
        session = await api.session().catch(() => session);
      }
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function loginMaster() {
    masterPrompt = false;
    await signOut();
    await signIn();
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
      masterPrompt = needsMasterPrompt(session);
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
    const id = sessionIdOf(result);
    if (id) {
      openSession(id);
    }
  }

  function openSession(id: number) {
    sessionFocus = id;
    route = "session";
    inspectorOpen = true;
  }

  function inspect(title: string, lines: string[], sessionId: number | null) {
    selection = { kind: "summary", title, lines, sessionId };
    inspectorOpen = true;
  }

  function openFleet(id: number) {
    fleetFocus = id;
    route = "fleet";
  }

  function downloadLabel(current: UpdateView): string {
    if (current.downloadTotal && current.downloadTotal > 0) {
      const percent = Math.min(100, Math.round((100 * current.downloaded) / current.downloadTotal));
      return `Downloading ${percent}%`;
    }
    return "Downloading…";
  }

  function openCompare(ids: number[]) {
    compareIds = ids;
    route = "compare";
  }

  async function approveRead() {
    error = "";
    busy = "read";
    try {
      modules = await api.pilotstatsEnableRead();
    } catch (caught) {
      fail(caught);
    } finally {
      busy = "";
    }
  }

  async function toggleHud() {
    hudOpen = !hudOpen;
    try {
      hudOpen = await api.hudSetOpen(hudOpen);
    } catch {
      hudOpen = false;
    }
  }

  async function openStatus() {
    error = "";
    try {
      await api.pilotstatsOpenPage("status");
    } catch (caught) {
      fail(caught);
    }
  }

  async function resync() {
    error = "";
    try {
      watch = await api.pilotstatsResync();
    } catch (caught) {
      fail(caught);
      await refreshWatch();
    }
  }
</script>

{#if flyOnly}
  <FlyHud />
{:else}
<div class="deck" class:inspector-closed={!inspectorOpen}>
  <ModuleRail
    server={active}
    {session}
    {restoring}
    {route}
    {links}
    {modules}
    {watching}
    alts={intelAlts}
    updateReady={Boolean(update?.available)}
    onnavigate={(next) => {
      route = followNav(next);
      workspace?.scrollTo(0, 0);
    }}
    onadmin={openAdmin}
    onstatus={openStatus}
    onfocusalt={(alt) => {
      focusAlt = alt;
      route = followNav("intel");
    }}
    {servers}
    onselect={select}
    onadd={addServer}
    onopen={async (id) => {
      error = "";
      try {
        await api.openLink(id);
      } catch (caught) {
        fail(caught);
      }
    }}
  />
  <TopBar
    {route}
    quiet={sound ? sound.muted || (sound.muteUntil !== null && Date.now() / 1000 < sound.muteUntil) : false}
    muteText={sound?.muted ? "Muted" : "Mute"}
    notes={ticker.filter((row) => !row.clear).length}
    onmute={() => void updateSound({ muted: !(sound?.muted ?? false) })}
    onjump={(query) => {
      const lowered = query.toLowerCase();
      if (lowered.includes("map") || lowered.includes("intel")) route = followNav("intel");
      else if (lowered.includes("scan") || lowered.includes("local")) route = "local";
      else if (lowered.includes("setting")) route = "settings";
      else if (lowered.includes("upload")) route = "uploader";
      else {
        route = followNav("intel");
        focusAlt = { name: query, characterId: null, systemId: null, systemName: query, ship: null, jumps: null, safe: false, located: true };
      }
    }}
  />
  <main class="workspace" bind:this={workspace} data-route={route}>
    <div class="workspace-bar">
      <button onclick={() => (inspectorOpen = !inspectorOpen)}>
        {inspectorOpen ? "Hide inspector" : "Show inspector"}
      </button>
      {#if narrow}
        <span class="muted">Narrow window: the inspector stays out of the way until you open it.</span>
      {/if}
    </div>
    {#if banner}
      <AlertStrip
        system={banner.system}
        jumps={banner.jumps}
        detail={banner.detail}
        at={bannerAt}
        onshow={() => {
          route = followNav("intel");
        }}
        ondismiss={() => (banner = null)}
      />
    {/if}
    {#if error}
      <div class="banner error">{error}</div>
    {/if}
    {#if masterPrompt && session?.signedIn}
      <div class="banner">
        <p>
          Signed in as {signedInLabel(session)}. If this isn't your master Alliance Auth account, sign out and log in with your main account.
        </p>
        <div class="row">
          <button class="primary" onclick={loginMaster} disabled={busy !== ""}>Log in with master account</button>
          <button onclick={() => (masterPrompt = false)}>Continue anyway</button>
        </div>
      </div>
    {/if}
    {#if update?.available}
      <div class="banner">
        <p>AA Desktop {update.available} is ready.</p>
        {#if update.notes}
          <pre class="notes">{update.notes}</pre>
        {/if}
        <div class="row">
          <button class="primary" onclick={installUpdate} disabled={update.installing}>
            {update.installing ? downloadLabel(update) : "Update & Restart"}
          </button>
        </div>
        {#if update.error}
          <p class="muted">{update.error}</p>
        {/if}
      </div>
    {/if}
    {#if alertText}
      <div class="banner">{alertText}</div>
    {/if}
    {#if route === "dashboard"}
      <Dashboard
        {session}
        {modules}
        {watch}
        alts={intelAlts}
        {ticker}
        intel={intelHealth}
        oncharacter={chooseCharacter}
        onupload={chooseUpload}
        onapprove={approveRead}
        onsession={openSession}
        onlocate={(alt) => {
          focusAlt = alt;
          route = followNav("intel");
        }}
        onmap={() => (route = followNav("intel"))}
        onuploads={() => (route = "uploads")}
      />
    {:else if route === "leaderboard"}
      <Leaderboard onapprove={approveRead} oninspect={inspect} />
    {:else if route === "my-stats"}
      <MyStats onapprove={approveRead} onsession={openSession} />
    {:else if route === "events"}
      <Events onapprove={approveRead} onsession={openSession} />
    {:else if route === "fleets"}
      <Fleets onapprove={approveRead} onfleet={openFleet} />
    {:else if route === "fleet"}
      {#key fleetFocus}
        <FleetDetail id={fleetFocus} onapprove={approveRead} onsession={openSession} />
      {/key}
    {:else if route === "uploads"}
      <Uploads onapprove={approveRead} onsession={openSession} oncompare={openCompare} oninspect={inspect} />
    {:else if route === "privacy"}
      <Privacy onapprove={approveRead} />
    {:else if route === "session"}
      {#key sessionFocus}
        <SessionDetail id={sessionFocus} onapprove={approveRead} oninspect={inspect} />
      {/key}
    {:else if route === "compare"}
      {#key compareIds.join("-")}
        <Compare ids={compareIds} onapprove={approveRead} />
      {/key}
    {:else if showsIntelDeck(route)}
      <IntelMap
        alts={intelAlts}
        {ticker}
        rules={intelRules}
        onrules={saveRules}
        signedIn={session?.signedIn ?? false}
        onhud={toggleHud}
        onroute={(hop) => (nextHop = hop)}
        onplace={(security, region) => {
          if (hudSecurity !== security || hudRegion !== region) {
            hudSecurity = security;
            hudRegion = region;
          }
        }}
        focusRequest={focusAlt}
      />
    {:else if route === "local"}
      <LocalScan alts={intelAlts} />
    {:else if route === "debug"}
      <Debug focusId={focusLog} />
    {:else if route === "timers"}
      <Timers />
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
        onrename={async (value) => {
          if (!active) {
            return;
          }
          error = "";
          busy = "rename";
          try {
            await api.renameServer(active.id, value);
            await refreshServers();
          } catch (caught) {
            fail(caught);
          } finally {
            busy = "";
          }
        }}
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
        ondebug={() => {
          route = "debug";
        }}
        ontestalert={testAlert}
        onchooselogs={chooseLogs}
        {sound}
        onsound={(edit) => void updateSound(edit)}
        onpreview={(kind) => void previewSound(kind)}
        onpicksound={() => void pickSound()}
        onshowadd={() => {
          showAdd = true;
          preview = null;
        }}
      />
    {/if}
  </main>
  {#if toast}
    <aside class="toast" role="alert">
      <p>{toast.title}</p>
      <p class="muted">{toast.detail}</p>
      <div class="row">
        <button type="button" onclick={() => viewDetails(toast?.logId ?? null)}>View details</button>
        <button type="button" onclick={dismissTrouble}>Dismiss</button>
      </div>
    </aside>
  {/if}
  {#if showPerf}
    <PerfOverlay />
  {/if}
  {#if inspectorOpen}
    <Inspector {selection} onclose={() => (inspectorOpen = false)} onsession={openSession} />
  {/if}
  <TelemetryBar
    server={active}
    {session}
    {watch}
    version={update?.currentVersion ?? ""}
    updateAvailable={Boolean(update?.available)}
    onuploader={() => {
      route = "uploader";
    }}
    ontoggle={toggleWatch}
    intel={intelHealth}
    onresync={resync}
    onsettings={() => {
      route = "settings";
    }}
    onhud={toggleHud}
    hudOpen={hudOpen}
    {sound}
    onmute={() => void updateSound({ muted: !(sound?.muted ?? false) })}
    onmuteFor={(minutes) => void updateSound({ muted: false, muteMinutes: minutes })}
  />
</div>
{/if}
