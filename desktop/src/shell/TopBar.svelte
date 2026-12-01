<script lang="ts">
  import { routeTitle, type Route } from "../lib/routes";

  let {
    route,
    quiet = false,
    muteText = "Mute",
    notes = 0,
    onmute,
    onjump,
  }: {
    route: Route;
    quiet?: boolean;
    muteText?: string;
    notes?: number;
    onmute?: () => void;
    onjump?: (query: string) => void;
  } = $props();

  let box: HTMLInputElement | null = $state(null);
  let query = $state("");

  const title = $derived(route === "dashboard" ? "Overview" : routeTitle(route));

  function focusSearch() {
    box?.focus();
    box?.select();
  }

  $effect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target;
      if (target instanceof HTMLElement && target.closest("input, textarea, select") && target !== box) {
        return;
      }
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "k") {
        event.preventDefault();
        focusSearch();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  function submit() {
    const text = query.trim();
    if (!text) {
      return;
    }
    onjump?.(text);
  }
</script>

<header class="topbar">
  <h1>{title}</h1>
  <label class="jump">
    <span class="sr">Search</span>
    <input bind:this={box} bind:value={query} placeholder="Ctrl+K" onkeydown={(event) => event.key === "Enter" && submit()} />
  </label>
  <button type="button" class="icon-btn" class:quiet aria-pressed={quiet} onclick={() => onmute?.()}>{muteText}</button>
  <button type="button" class="icon-btn bell" aria-label={notes ? `${notes} alerts` : "No alerts"}>
    <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9a6 6 0 1 1 12 0c0 5 2 6 2 6H4s2-1 2-6M10 19a2 2 0 0 0 4 0" /></svg>
    {#if notes > 0}<span class="count">{notes}</span>{/if}
  </button>
</header>

<style>
  .topbar {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    height: 48px;
    padding: 0 var(--space-4);
    border-bottom: 1px solid var(--hairline);
    background: var(--bg);
  }
  h1 {
    margin: 0;
    font-size: 14px;
    font-weight: 600;
  }
  .jump {
    flex: 1;
    max-width: 28rem;
  }
  input {
    width: 100%;
    border: 1px solid var(--hairline);
    background: var(--surface);
    color: var(--text);
    border-radius: var(--radius);
    padding: 6px 10px;
    font: inherit;
  }
  .icon-btn {
    border: 0;
    background: transparent;
    color: var(--muted);
    border-radius: var(--radius);
    padding: 6px 8px;
  }
  .icon-btn.quiet {
    color: var(--warn);
  }
  .bell {
    position: relative;
    width: 32px;
    height: 32px;
  }
  svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.7;
  }
  .count {
    position: absolute;
    top: 0;
    right: 0;
    min-width: 14px;
    font-size: 10px;
    font-variant-numeric: tabular-nums;
    background: var(--hostile);
    color: white;
    border-radius: 99px;
    padding: 0 3px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
  }
</style>
