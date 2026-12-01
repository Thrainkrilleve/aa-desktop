<script lang="ts">
  import type { IntelAlt, LauncherLink, ModuleView, ServerView, SessionView, WatchView } from "../lib/api";
  import { api } from "../lib/api";
  import { altPill, splitAlts } from "../lib/alt-status";
  import { eachKey } from "../lib/each-key";
  import { followNav } from "../lib/navigate";
  import NavIcon from "./NavIcon.svelte";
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
    onfocusalt,
    servers = [],
    onselect,
    onadd,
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
    onfocusalt?: (alt: IntelAlt) => void;
    servers?: ServerView[];
    onselect?: (id: string) => void;
    onadd?: () => void;
  } = $props();

  const hasPilot = $derived(modules.some((module) => module.id === "pilotstats"));
  let portraits = $state<Record<string, string>>({});
  let portraitFailed = $state<Record<string, boolean>>({});
  const canAdmin = $derived(Boolean(session?.signedIn && (session.isStaff || session.isSuperuser)));
  const grouped = $derived(splitAlts(alts, Math.floor(Date.now() / 1000)));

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

  function go(id: Route) {
    onnavigate(id === "intel" ? followNav("intel") : id);
  }

  function portraitId(alt: IntelAlt): number | null {
    if (alt.characterId) {
      return alt.characterId;
    }
    const match = session?.characters.find(
      (character) => character.characterName.toLowerCase() === alt.name.toLowerCase(),
    );
    return match?.characterId ?? null;
  }

  function initials(name: string): string {
    return name
      .split(/\s+/)
      .slice(0, 2)
      .map((part) => part.slice(0, 1))
      .join("")
      .toUpperCase();
  }

  function age(at: number | null | undefined): string {
    if (!at) {
      return "no local update yet";
    }
    const seconds = Math.max(0, Math.floor(Date.now() / 1000) - at);
    if (seconds < 60) {
      return `log ${seconds}s ago`;
    }
    return `log ${Math.floor(seconds / 60)}m ago`;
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
    {#if servers.length > 0}
      <label class="sr">Server
        <select onchange={(event) => onselect?.(event.currentTarget.value)}>
          {#each servers as item, index (eachKey(item.id, index))}
            <option value={item.id} selected={item.active}>{item.displayName}</option>
          {/each}
        </select>
      </label>
      <button type="button" class="nav-item" onclick={() => onadd?.()}>Add server</button>
    {/if}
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
  <button type="button" class={itemClass("dashboard")} aria-current={current("dashboard")} onclick={() => go("dashboard")}>
    <NavIcon name="dashboard" /> Overview
  </button>
  <button type="button" class={itemClass("intel")} aria-current={current("intel")} onclick={() => go("intel")}>
    <NavIcon name="intel" /> Intel & Map
  </button>
  <button type="button" class={itemClass("local")} aria-current={current("local")} onclick={() => go("local")}>
    <NavIcon name="local" /> Local & D-Scan
  </button>
  <button type="button" class={itemClass("timers")} aria-current={current("timers")} onclick={() => go("timers")}>
    <NavIcon name="timers" /> Timers
  </button>

  {#if hasPilot}
  <p class="section-label">Pilot Stats</p>
  <button type="button" class={itemClass("leaderboard")} aria-current={current("leaderboard")} onclick={() => go("leaderboard")}>
    <NavIcon name="leaderboard" /> {routeTitle("leaderboard")}
  </button>
  <button type="button" class={itemClass("my-stats")} aria-current={current("my-stats")} onclick={() => go("my-stats")}>
    <NavIcon name="my-stats" /> {routeTitle("my-stats")}
  </button>
  <button type="button" class={itemClass("uploader")} aria-current={current("uploader")} onclick={() => go("uploader")}>
    <NavIcon name="uploader" /> {routeTitle("uploader")}
    {#if watching}<span class="live-dot" title="Watching logs"></span>{/if}
  </button>
  <button type="button" class={itemClass("events")} aria-current={current("events")} onclick={() => go("events")}>
    <NavIcon name="events" /> {routeTitle("events")}
  </button>
  <button type="button" class={itemClass("fleets")} aria-current={current("fleets")} onclick={() => go("fleets")}>
    <NavIcon name="fleets" /> {routeTitle("fleets")}
  </button>
  <button type="button" class={itemClass("uploads")} aria-current={current("uploads")} onclick={() => go("uploads")}>
    <NavIcon name="uploads" /> {routeTitle("uploads")}
  </button>
  <button type="button" class={itemClass("privacy")} aria-current={current("privacy")} onclick={() => go("privacy")}>
    <NavIcon name="privacy" /> {routeTitle("privacy")}
  </button>
  {/if}

  <p class="section-label">App</p>
  <button type="button" class={itemClass("settings")} aria-current={current("settings")} onclick={() => go("settings")}>
    <NavIcon name="settings" /> {routeTitle("settings")}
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
    {#if grouped.online.length === 0}
      <p class="web-note">No alts online in the last 20 minutes.</p>
    {:else}
      {#each grouped.online as alt, index (eachKey(alt.name, index))}
        {@const pill = altPill(alt)}
        <button type="button" class="alt" class:active-alt={alt.active} onclick={() => onfocusalt?.(alt)}>
          {#if portraitId(alt) && !portraitFailed[alt.name]}
            <img
              class="portrait"
              class:online={alt.online}
              src={portraits[alt.name] || `https://images.evetech.net/characters/${portraitId(alt)}/portrait?size=64`}
              alt=""
              width="28"
              height="28"
              onerror={() => (portraitFailed = { ...portraitFailed, [alt.name]: true })}
            />
          {:else}
            <span class="portrait initials" class:online={alt.online}>{initials(alt.name)}</span>
          {/if}
          <span class="alt-line">
            <span class="alt-name">{alt.name}</span>
            <span class="web-note">{alt.located === false ? "unknown" : alt.systemName || "unknown"} · {age(alt.updatedAt)}</span>
          </span>
          {#if pill}
            <span class="status" class:hostile={pill.startsWith("Hostile") || pill.endsWith("hostile")} class:you={pill === "Active" || pill === "Here"} class:unknown={pill === "Unknown"}>{pill}</span>
          {/if}
        </button>
      {/each}
    {/if}
    {#if grouped.offline.length > 0}
      <details class="offline-alts">
        <summary>Offline ({grouped.offline.length})</summary>
        {#each grouped.offline as alt, index (eachKey(alt.name, index))}
          <p class="alt offline">{alt.name}</p>
        {/each}
      </details>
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
