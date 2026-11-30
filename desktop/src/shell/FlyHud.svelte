<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api } from "../lib/api";
  import { bandClass } from "../lib/map-view";
  import { dangerClass, hudText, type HudView } from "../lib/hud";

  let view = $state<HudView>({
    alt: "",
    system: "",
    security: 0,
    region: "",
    hostileJumps: null,
    hostileText: "",
    nextHop: "",
  });

  const line = $derived(hudText(view));

  onMount(() => {
    document.documentElement.classList.add("fly-body");
    document.body.classList.add("fly-body");
    let stop = () => {};
    void listen<HudView>("hud-state", (event) => {
      view = event.payload;
    }).then((unlisten) => {
      stop = unlisten;
    }).catch(() => {});
    return () => stop();
  });
</script>

<div class="fly" data-tauri-drag-region>
  <span class="sec-dot {view.region ? bandClass(view.region, view.security) : "band-unknown"}"></span>
  <span class="fly-main" data-tauri-drag-region>
    {line}{#if view.hostileText}<span class="fly-snip"> · {view.hostileText}</span>{/if}
  </span>
  <span class="fly-danger {dangerClass(view.hostileJumps)}" data-tauri-drag-region>
    {view.hostileJumps === null ? "clr" : `${view.hostileJumps}j`}
  </span>
  <button type="button" onclick={() => api.hudFocusMain()}>Deck</button>
  <button type="button" onclick={() => api.hudDismiss()} aria-label="Close fly HUD">×</button>
</div>

<style>
  .fly {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    height: 56px;
    padding: 0 0.55rem;
    background: rgba(9, 12, 18, 0.82);
    color: #e7edf5;
    border: 1px solid #1b2432;
    border-radius: 10px;
    font: 13px "Segoe UI", sans-serif;
    user-select: none;
  }
  .fly-main {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .fly-snip { color: #9aabbe; }
  .band-unknown { background: #6b7c90; }
  .fly-danger {
    font-variant-numeric: tabular-nums;
    min-width: 2rem;
    text-align: center;
  }
  .danger-hot {
    color: #ef4444;
    animation: pulse 1s ease-in-out infinite;
  }
  .danger-near { color: #f59e0b; }
  .danger-clear { color: #22c55e; }
  @keyframes pulse {
    50% { opacity: 0.45; }
  }
  button {
    border: 1px solid #3d4c63;
    background: #1c2633;
    color: inherit;
    border-radius: 6px;
    padding: 0.15rem 0.4rem;
  }
</style>
