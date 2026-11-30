<script lang="ts">
  let { name }: { name: string } = $props();
</script>

<svg class="nav-icon" viewBox="0 0 24 24" aria-hidden="true">
  {#if name === "dashboard"}
    <rect x="3" y="3" width="7" height="7" rx="1" /><rect x="14" y="3" width="7" height="7" rx="1" /><rect x="3" y="14" width="7" height="7" rx="1" /><rect x="14" y="14" width="7" height="7" rx="1" />
  {:else if name === "intel"}
    <circle cx="12" cy="12" r="9" /><path d="M12 7v5l3 2" />
  {:else if name === "local"}
    <path d="M4 7h16M4 12h16M4 17h10" />
  {:else if name === "timers"}
    <circle cx="12" cy="13" r="8" /><path d="M12 9v4l2 2M9 3h6" />
  {:else if name === "leaderboard"}
    <path d="M6 20V10M12 20V4M18 20v-7" />
  {:else if name === "my-stats"}
    <circle cx="12" cy="8" r="3" /><path d="M5 20c1.5-3 3.5-4.5 7-4.5S17.5 17 19 20" />
  {:else if name === "uploader"}
    <path d="M12 16V5M8 8l4-4 4 4M5 20h14" />
  {:else if name === "events"}
    <rect x="4" y="5" width="16" height="15" rx="2" /><path d="M8 3v4M16 3v4M4 10h16" />
  {:else if name === "fleets"}
    <path d="M4 18l4-8 4 4 4-6 4 10" />
  {:else if name === "uploads"}
    <path d="M4 6h16v12H4zM8 10h8M8 14h5" />
  {:else if name === "privacy"}
    <path d="M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6z" />
  {:else if name === "settings"}
    <circle cx="12" cy="12" r="3" /><path d="M12 3v2M12 19v2M3 12h2M19 12h2M5.6 5.6l1.4 1.4M17 17l1.4 1.4M18.4 5.6 17 7M7 17l-1.4 1.4" />
  {:else}
    <path d="M7 17l5-10 5 10" />
  {/if}
</svg>

<style>
  .nav-icon {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.7;
    stroke-linecap: round;
    stroke-linejoin: round;
    flex: none;
  }
</style>
