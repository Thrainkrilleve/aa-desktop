<script lang="ts">
  import type { IntelAlt, LauncherLink, ModuleView, ServerView, SessionView, WatchView } from "../lib/api";
  import { api } from "../lib/api";
  import { eachKey } from "../lib/each-key";
  import { followNav } from "../lib/navigate";
  import { routeTitle, type Route } from "../lib/routes";

  let {
    server,
    session,
    restoring = false,
    route,
    links,
    modules,
    watching,
    alts = [],
    updateReady = false,
    onnavigate,
    onadmin,
    onstatus,
    onopen,
  }: {
    server: ServerView | null;
    session: SessionView | null;
    restoring?: boolean;
    route: Route;
    links: LauncherLink[];
    modules: ModuleView[];
    watching: boolean;
    alts?: IntelAlt[];
    updateReady?: boolean;
    onnavigate: (route: Route) => void;
    onadmin: () => void;
    onstatus: () => void;
    onopen: (id: string) => void;
  } = $props();

  const hasPilot = $derived(modules.some((module) => module.id === "pilotstats"));
  let portraits = $state<Record<string, string>>({});
  const canAdmin = $derived(Boolean(session?.signedIn && (session.isStaff || session.isSuperuser)));

  const webOnly = $derived(
    links.filter((link) => {
      const blob = `${link.label} ${link.path}`.toLowerCase();
      return !blob.includes("pilotstats") && !blob.includes("pilot stats");
    }),
  );

  function current(id: Route): "page" | undefined {
    if (route === id) {
      return "page";
    }
    if (id === "fleets" && route === "fleet") {
      return "page";
    }
    if (id === "uploads" && (route === "session" || route === "compare")) {
      return "page";
    }
    return undefined;
  }

  function itemClass(id: Route): string {
    return current(id) ? "nav-item current" : "nav-item";
  }

  $effect(() => {
    for (const alt of alts) {
      const id = alt.characterId;
      if (!id || portraits[alt.name]) {
        continue;
      }
      void api.intelPortrait(id).then((picture) => {
        if (picture) {
          portraits = { ...portraits, [alt.name]: picture };
        }
      }).catch(() => {});
    }
  });
</script>

<nav class="module-rail" aria-label="Sections">
  <header class="who">
    <p class="brand">
      <img class="mark" src="/logo.png" width="26" height="26" alt="" />
      <span>AA Desktop</span>
    </p>
    <p class="host">{server?.hostUnicode ?? "No server"}</p>
    {#if session?.signedIn}
      <p class="pilot">{session.mainCharacter ?? session.username}</p>
      <p class="badges">
        {#if session.stateName}<span class="badge">{session.stateName}</span>{/if}
        {#if session.isSuperuser}<span class="badge">Superuser</span>{/if}
        {#if session.isStaff}<span class="badge">Staff</span>{/if}
        {#each session.groups as name, index (eachKey(name, index))}
          <span class="badge">{name}</span>
        {/each}
        {#each session.smartGroups as group, index (eachKey(group.name, index))}
          <span class="badge">{group.name}</span>
        {/each}
      </p>
    {:else if restoring}
      <p class="role">Restoring session…</p>
    {:else}
      <p class="role">Not signed in</p>
    {/if}
  </header>

  <p class="section-label">Command</p>
  <button class={itemClass("dashboard")} aria-current={current("dashboard")} onclick={() => onnavigate("dashboard")}>
    Overview
  </button>
  <button type="button" class={itemClass("intel")} aria-current={current("intel")} onclick={() => onnavigate(followNav("intel"))}>
    Intel & Map
  </button>
  <button class={itemClass("local")} aria-current={current("local")} onclick={() => onnavigate("local")}>
    Local & D-Scan
  </button>
  <button class={itemClass("timers")} aria-current={current("timers")} onclick={() => onnavigate("timers")}>
    Timers
  </button>

  {#if hasPilot}
  <p class="section-label">Pilot Stats</p>
  <button class={itemClass("leaderboard")} aria-current={current("leaderboard")} onclick={() => onnavigate("leaderboard")}>
    {routeTitle("leaderboard")}
  </button>
  <button class={itemClass("my-stats")} aria-current={current("my-stats")} onclick={() => onnavigate("my-stats")}>
    {routeTitle("my-stats")}
  </button>
  <button class={itemClass("uploader")} aria-current={current("uploader")} onclick={() => onnavigate("uploader")}>
    {routeTitle("uploader")}
    {#if watching}
      <span class="badge">Watching</span>
    {/if}
  </button>
  <button class={itemClass("events")} aria-current={current("events")} onclick={() => onnavigate("events")}>
    {routeTitle("events")}
  </button>
  <button class={itemClass("fleets")} aria-current={current("fleets")} onclick={() => onnavigate("fleets")}>
    {routeTitle("fleets")}
  </button>
  <button class={itemClass("uploads")} aria-current={current("uploads")} onclick={() => onnavigate("uploads")}>
    {routeTitle("uploads")}
  </button>
  <button class={itemClass("privacy")} aria-current={current("privacy")} onclick={() => onnavigate("privacy")}>
    {routeTitle("privacy")}
  </button>
  {/if}

  <p class="section-label">App</p>
  <button class={itemClass("settings")} aria-current={current("settings")} onclick={() => onnavigate("settings")}>
    {routeTitle("settings")}
    {#if updateReady}
      <span class="badge">Update</span>
    {/if}
  </button>

  <p class="section-label">Auth Apps</p>
  {#if webOnly.length === 0}
    <p class="web-note">No other Alliance Auth apps are visible for this account.</p>
  {:else}
    {#each webOnly as link, index (eachKey(link.id, index))}
      <button class="nav-item" onclick={() => onopen(link.id)}>
        {link.label}
        {#if link.count !== null}
          <span class="badge">{link.count}</span>
        {/if}
      </button>
    {/each}
    <p class="web-note">These open in your browser. They are not embedded here.</p>
  {/if}

  <div class="online-alts">
    <p class="section-label">Online Alts</p>
    {#if alts.length === 0}
      <p class="web-note">No alts in local yet.</p>
    {:else}
      {#each alts as alt, index (eachKey(alt.name, index))}
        <div class="alt">
          {#if alt.characterId && portraits[alt.name]}
            <img class="portrait" src={portraits[alt.name]} alt="" width="28" height="28" />
          {:else}
            <span class="portrait empty"></span>
          {/if}
          <span>
            <span class="alt-name">{alt.name}</span>
            <span class="web-note">{alt.systemName || "unknown"}{alt.ship ? ` · ${alt.ship}` : ""}</span>
          </span>
          <span class="jump-badge" class:safe={alt.safe}>{alt.safe ? "Safe" : `${alt.jumps}j`}</span>
        </div>
      {/each}
    {/if}
  </div>

  <div class="rail-foot">
    {#if canAdmin}
      <button class="admin" onclick={onadmin} disabled={!server}>Admin (Web)</button>
    {/if}
    {#if hasPilot}
      <button class="admin" onclick={onstatus} disabled={!server}>Pilot Stats Status (Web)</button>
    {/if}
    <p class="web-note">Web buttons open this server in your browser. They are not embedded here.</p>
  </div>
</nav>
