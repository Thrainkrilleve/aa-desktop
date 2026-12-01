<script lang="ts">
  import { onMount } from "svelte";
  import { api, type DebugLine, type DebugSettings, type SelfTest } from "../lib/api";
  import { setClientDebug } from "../lib/client-log";
  import { eachKey } from "../lib/each-key";
  import { setPerfOverlay } from "../lib/perf";
  import { rendererReport } from "../lib/renderer";
  import { playClip } from "../lib/sound-prefs";

  let { focusId = null }: { focusId?: number | null } = $props();

  let settings = $state<DebugSettings | null>(null);
  let lines = $state<DebugLine[]>([]);
  let levelFilter = $state("all");
  let moduleFilter = $state("");
  let note = $state("");
  let copied = $state("");
  let tests = $state<Record<string, SelfTest & { running?: boolean }>>({});

  const levels = ["error", "warn", "info", "debug", "trace"];
  const checks = [
    { id: "clipboard", label: "Clipboard read" },
    { id: "analyze", label: "Analyze command" },
    { id: "notifications", label: "Notifications" },
    { id: "sound", label: "Sound playback" },
    { id: "esi", label: "ESI reachability" },
    { id: "auth", label: "Auth server reachability" },
    { id: "keyring", label: "Keyring access" },
    { id: "watcher", label: "Log watcher" },
    { id: "renderer", label: "Map renderer" },
  ];

  let appliedFocus = $state(-1);

  $effect(() => {
    const id = focusId;
    const ready = lines.length;
    if (id == null) {
      return;
    }
    if (appliedFocus !== id) {
      appliedFocus = id;
      levelFilter = "all";
      moduleFilter = "";
    }
    if (ready === 0) {
      return;
    }
    document.querySelector(`[data-log-id="${id}"]`)?.scrollIntoView({ block: "nearest" });
  });

  const shown = $derived(
    lines.filter((line) => {
      if (levelFilter !== "all" && line.level !== levelFilter) {
        return false;
      }
      const module = moduleFilter.trim().toLowerCase();
      return !module || line.module.toLowerCase().includes(module);
    }),
  );

  function rank(level: string): number {
    return levels.indexOf(level);
  }

  onMount(() => {
    let alive = true;
    void api.debugSettings().then((value) => {
      if (!alive) {
        return;
      }
      settings = value;
      setClientDebug(value.debugMode);
      setPerfOverlay(value.overlay);
    }).catch((error: unknown) => {
      note = error instanceof Error ? error.message : "Debug settings could not be read.";
    });
    const tick = async () => {
      while (alive) {
        try {
          lines = await api.debugTail();
        } catch (error) {
          note = error instanceof Error ? error.message : "The log could not be read.";
        }
        await new Promise((resolve) => setTimeout(resolve, 1000));
      }
    };
    void tick();
    return () => {
      alive = false;
    };
  });

  async function save(next: Partial<DebugSettings>) {
    const current = settings;
    if (!current) {
      return;
    }
    const debugMode = next.debugMode ?? current.debugMode;
    const level = next.level ?? current.level;
    const overlay = next.overlay ?? current.overlay;
    try {
      settings = await api.debugSet(debugMode, level, overlay);
      setClientDebug(settings.debugMode);
      setPerfOverlay(settings.overlay);
      note = "";
    } catch (error) {
      note = error instanceof Error ? error.message : "Debug settings could not be saved.";
    }
  }

  async function copyBundle() {
    const picture = rendererReport();
    try {
      const result = await api.debugCopy(picture.renderer, picture.gpu);
      copied = result.text;
      note = result.error ?? "Diagnostics copied. Secrets are redacted.";
    } catch (error) {
      note = error instanceof Error ? error.message : "Diagnostics could not be copied.";
    }
  }

  async function exportBundle() {
    const picture = rendererReport();
    try {
      const result = await api.debugExport(picture.renderer, picture.gpu);
      note = result.error ?? `Wrote ${result.path}`;
    } catch (error) {
      note = error instanceof Error ? error.message : "The debug bundle could not be written.";
    }
  }

  async function openLogs() {
    try {
      await api.debugOpenLogs();
      note = "";
    } catch (error) {
      note = error instanceof Error ? error.message : "The log folder could not be opened.";
    }
  }

  async function runTest(id: string) {
    tests = { ...tests, [id]: { ok: false, detail: "running", running: true } };
    if (id === "renderer") {
      const picture = rendererReport();
      tests = { ...tests, [id]: { ok: picture.ok, detail: picture.detail } };
      return;
    }
    if (id === "sound") {
      try {
        const clip = await api.intelSoundClip("ping");
        await playClip(clip, 0.2);
        tests = { ...tests, [id]: { ok: true, detail: "played the ping tone" } };
      } catch (error) {
        tests = {
          ...tests,
          [id]: { ok: false, detail: error instanceof Error ? error.message : String(error) },
        };
      }
      return;
    }
    try {
      const result = await api.debugTest(id);
      tests = { ...tests, [id]: result };
    } catch (error) {
      tests = {
        ...tests,
        [id]: { ok: false, detail: error instanceof Error ? error.message : String(error) },
      };
    }
  }
</script>

<section class="card debug-page">
  <h2>Debug</h2>
  <p class="muted">Logs stay on this computer. Nothing here is uploaded.</p>
  {#if settings}
    <label class="check">
      <input
        type="checkbox"
        checked={settings.debugMode}
        onchange={(event) => {
          const box = event.currentTarget as HTMLInputElement;
          const level = box.checked && rank(settings?.level ?? "info") < rank("debug") ? "debug" : settings?.level ?? "info";
          void save({ debugMode: box.checked, level });
        }}
      />
      <span>Debug mode</span>
    </label>
    <label>
      Log level
      <select
        value={settings.level}
        onchange={(event) => {
          const box = event.currentTarget as HTMLSelectElement;
          void save({ level: box.value });
        }}
      >
        {#each levels as level, index (eachKey(level, index))}
          <option value={level}>{level}</option>
        {/each}
      </select>
    </label>
    <label class="check">
      <input
        type="checkbox"
        checked={settings.overlay}
        onchange={(event) => {
          const box = event.currentTarget as HTMLInputElement;
          void save({ overlay: box.checked });
        }}
      />
      <span>Map performance overlay</span>
    </label>
    <p class="muted">{settings.logDir}</p>
  {/if}
  <div class="row">
    <button type="button" onclick={openLogs}>Open log folder</button>
    <button type="button" onclick={copyBundle}>Copy diagnostics</button>
    <button type="button" onclick={exportBundle}>Export debug bundle</button>
  </div>
  {#if note}<p class="muted">{note}</p>{/if}
  {#if copied}
    <pre class="log-view">{copied}</pre>
  {/if}

  <h3>Log</h3>
  <div class="row">
    <label>
      Level
      <select bind:value={levelFilter}>
        <option value="all">all</option>
        {#each levels as level, index (eachKey(level, index))}
          <option value={level}>{level}</option>
        {/each}
      </select>
    </label>
    <label>
      Module
      <input bind:value={moduleFilter} placeholder="scan" />
    </label>
  </div>
  <div class="log-view">
    {#each shown as line, index (eachKey(line.id, index))}
      <p class:focus-line={focusId === line.id} data-log-id={line.id}>
        <span class="muted">{line.at}</span>
        <span class="lvl-{line.level}">{line.level}</span>
        <span>{line.module}</span>
        {line.message}
      </p>
    {:else}
      <p class="muted">No lines for that filter yet.</p>
    {/each}
  </div>

  <h3>Self-test</h3>
  <ul class="hud-list">
    {#each checks as check, index (eachKey(check.id, index))}
      <li>
        <button type="button" onclick={() => runTest(check.id)}>{check.label}</button>
        {#if tests[check.id]}
          <span class={tests[check.id].ok ? "pass" : "fail"}>
            {tests[check.id].running ? "running" : tests[check.id].ok ? "pass" : "fail"}
          </span>
          <span class="muted">{tests[check.id].detail}</span>
        {/if}
      </li>
    {/each}
  </ul>
</section>
