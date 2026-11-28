<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api, type ModuleView, type RecentResult, type WatchView } from "./lib/api";

  let { module }: { module: ModuleView } = $props();

  let view = $state<WatchView | null>(null);
  let autostart = $state(false);
  let error = $state("");
  let busy = $state("");
  let timer: ReturnType<typeof setInterval> | undefined;

  const RESULT_TEXT: Record<string, string> = {
    created: "New session",
    updated: "Session updated",
    no_new_lines: "No new combat",
    duplicate: "Already uploaded",
    no_combat: "No combat yet",
    not_owned: "Not your character on this server",
    other_account: "Another account uploaded this session",
    not_gamelog: "Not a Gamelog",
    too_large: "Too large to send",
    invalid: "Rejected by the server",
  };

  const STATE_TEXT: Record<string, string> = {
    off: "Off",
    paused: "Paused",
    watching: "Watching for new combat logs",
    throttled: "Waiting: the server asked to slow down",
    needs_consent: "Needs your approval again",
    forbidden: "Your account can't upload to Pilot Stats here",
    signed_out: "Sign in to upload",
    module_off: "Pilot Stats is turned off",
    folder_missing: "Gamelogs folder not found",
    error: "Last scan failed",
  };

  function fail(caught: unknown) {
    error = caught instanceof Error ? caught.message : "something went wrong";
  }

  async function refresh() {
    try {
      view = await api.pilotstatsView();
    } catch (caught) {
      fail(caught);
    }
  }

  onMount(async () => {
    await refresh();
    try {
      autostart = await api.autostartEnabled();
    } catch {
      autostart = false;
    }
    // The watcher runs in the core; this only re-reads its status.
    timer = setInterval(refresh, 10_000);
  });

  onDestroy(() => {
    if (timer) {
      clearInterval(timer);
    }
  });

  async function run(label: string, action: () => Promise<WatchView>, input?: HTMLInputElement) {
    error = "";
    busy = label;
    try {
      view = await action();
    } catch (caught) {
      fail(caught);
      await refresh();
    } finally {
      busy = "";
      // A checkbox the user clicked keeps its own state if the change failed
      // and the value did not change; put it back to what the core says.
      if (input && view) {
        input.checked = label === "older" ? view.includeOlder : view.enabled;
      }
      // The watcher scans right after a change; show its new status.
      setTimeout(refresh, 1500);
    }
  }

  async function toggleAutostart(enabled: boolean) {
    error = "";
    try {
      autostart = await api.setAutostart(enabled);
    } catch (caught) {
      fail(caught);
      autostart = await api.autostartEnabled();
    }
  }

  async function openSession(result: RecentResult) {
    if (!result.sessionPath) {
      return;
    }
    error = "";
    try {
      await api.pilotstatsOpenSession(result.sessionPath);
    } catch (caught) {
      fail(caught);
    }
  }

  function when(value: string | null): string {
    return value ? new Date(value).toLocaleTimeString() : "";
  }

  const approved = $derived(module.enabled && module.scopes.every((scope) => scope.granted));
</script>

<section class="card">
  <h2>{module.name}</h2>
  {#if error}
    <div class="banner error">{error}</div>
  {/if}

  <label class="check">
    <input
      type="checkbox"
      checked={view?.enabled ?? false}
      disabled={busy !== ""}
      onchange={(event) => {
        const input = event.currentTarget;
        run("auto", () => api.pilotstatsSetAuto(input.checked), input);
      }}
    />
    <span>Upload my combat logs automatically</span>
  </label>
  {#if busy === "auto" && !approved}
    <p class="muted">Approve "{module.scopes[0]?.description}" in your browser, then come back here.</p>
  {:else if !view?.enabled}
    <p class="muted">
      Only your own characters' Gamelogs are sent, from the last 7 days unless you include older ones.
      The first time, your browser asks you to approve uploads for this app.
    </p>
  {/if}

  {#if view}
    <p>
      Folder: {view.folder ?? "not found"}
      {#if view.folderIsDefault}<span class="muted">(default)</span>{/if}
    </p>
    <div class="row">
      <button disabled={busy !== ""} onclick={() => run("folder", api.pilotstatsChooseFolder)}>Change…</button>
      {#if !view.folderIsDefault}
        <button disabled={busy !== ""} onclick={() => run("folder", api.pilotstatsDefaultFolder)}>Use default</button>
      {/if}
    </div>
    <label class="check">
      <input
        type="checkbox"
        checked={view.includeOlder}
        onchange={(event) => {
          const input = event.currentTarget;
          run("older", () => api.pilotstatsSetIncludeOlder(input.checked), input);
        }}
      />
      <span>Include logs older than 7 days</span>
    </label>

    {#if view.enabled}
      <p>
        {STATE_TEXT[view.status.state] ?? view.status.state}
        {#if view.status.lastScan}
          <span class="muted">· last scan {when(view.status.lastScan)}</span>
        {/if}
        {#if view.status.retryAt}
          <span class="muted">· retrying after {when(view.status.retryAt)}</span>
        {/if}
      </p>
      {#if view.status.state === "needs_consent"}
        <div class="row">
          <button class="primary" disabled={busy !== ""} onclick={() => run("auto", () => api.pilotstatsSetAuto(true))}>
            Approve again
          </button>
        </div>
      {:else if view.status.message && view.status.state !== "watching"}
        <p class="muted">{view.status.message}</p>
      {/if}
      <div class="row">
        <button disabled={busy !== ""} onclick={() => run("pause", () => api.pilotstatsSetPaused(!view?.paused))}>
          {view.paused ? "Resume uploads" : "Pause uploads"}
        </button>
      </div>
    {/if}

    {#if view.recent.length > 0}
      <h3>Recent uploads</h3>
      <ul class="results">
        {#each view.recent as result (result.file + result.at)}
          <li>
            <span>{result.character ?? result.file}</span>
            <span class="muted">{RESULT_TEXT[result.result] ?? result.result}{result.newLines ? ` · ${result.newLines} lines` : ""} · {when(result.at)}</span>
            {#if result.sessionPath}
              <button onclick={() => openSession(result)}>Open</button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  {/if}

  <label class="check">
    <input type="checkbox" checked={autostart} onchange={(event) => toggleAutostart(event.currentTarget.checked)} />
    <span>Start AA Desktop when I sign in to my computer (opens in the tray)</span>
  </label>
  <p class="muted">Closing the window keeps AA Desktop running in the tray, so uploads continue. Use Quit in the tray menu to stop it.</p>
</section>
