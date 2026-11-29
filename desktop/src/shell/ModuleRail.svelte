<script lang="ts">
  import type { LauncherLink, ServerView, SessionView, WatchView } from "../lib/api";
  import { routeTitle, type Route } from "../lib/routes";

  let {
    server,
    session,
    route,
    links,
    watching,
    onnavigate,
    onadmin,
  }: {
    server: ServerView | null;
    session: SessionView | null;
    route: Route;
    links: LauncherLink[];
    watching: boolean;
    onnavigate: (route: Route) => void;
    onadmin: () => void;
  } = $props();

  const webOnly = $derived(
    links.filter((link) => {
      const blob = `${link.label} ${link.path}`.toLowerCase();
      return !blob.includes("pilotstats") && !blob.includes("pilot stats");
    }),
  );

  function current(id: Route): "page" | undefined {
    return route === id ? "page" : undefined;
  }

  function itemClass(id: Route): string {
    return route === id ? "nav-item current" : "nav-item";
  }
</script>

<nav class="module-rail" aria-label="Sections">
  <header class="who">
    <p class="host">{server?.hostUnicode ?? "No server"}</p>
    {#if session?.signedIn}
      <p class="pilot">{session.mainCharacter ?? session.username}</p>
      {#if session.stateName}
        <p class="role">{session.stateName}</p>
      {/if}
    {:else}
      <p class="role">Not signed in</p>
    {/if}
  </header>

  <p class="section-label">Home</p>
  <button class={itemClass("dashboard")} aria-current={current("dashboard")} onclick={() => onnavigate("dashboard")}>
    {routeTitle("dashboard")}
  </button>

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

  <p class="section-label">App</p>
  <button class={itemClass("settings")} aria-current={current("settings")} onclick={() => onnavigate("settings")}>
    {routeTitle("settings")}
  </button>

  <p class="section-label">Not native yet</p>
  {#if webOnly.length === 0}
    <p class="web-note">No other Alliance Auth apps are visible for this account.</p>
  {:else}
    <ul class="web-list">
      {#each webOnly as link (link.id)}
        <li>{link.label}</li>
      {/each}
    </ul>
    <p class="web-note">These apps have no desktop API. They are listed here and are not opened in the browser.</p>
  {/if}

  <div class="rail-foot">
    <button class="admin" onclick={onadmin} disabled={!server}>Admin (Web)</button>
    <p class="web-note">Opens this server's admin site in your browser.</p>
  </div>
</nav>
