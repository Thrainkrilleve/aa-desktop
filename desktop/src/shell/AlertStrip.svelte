<script lang="ts">
  import { alertSummary } from "../lib/overview";

  let {
    system,
    jumps,
    detail,
    at,
    onshow,
    ondismiss,
  }: {
    system: string;
    jumps: number;
    detail: string;
    at: number;
    onshow?: () => void;
    ondismiss?: () => void;
  } = $props();

  const age = $derived.by(() => {
    const seconds = Math.max(0, Math.floor(Date.now() / 1000) - at);
    if (seconds < 60) {
      return `${seconds}s`;
    }
    return `${Math.floor(seconds / 60)}m`;
  });
</script>

<div class="strip" role="status">
  <span class="badge">Hostile</span>
  <strong>{system}</strong>
  <span class="num">{jumps}j</span>
  <span class="detail">{alertSummary(detail)}</span>
  <span class="age">{age}</span>
  <button type="button" onclick={() => onshow?.()}>Show on map</button>
  <button type="button" onclick={() => ondismiss?.()}>Dismiss</button>
</div>

<style>
  .strip {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: var(--space-3) var(--space-4) 0;
    padding: var(--space-2) var(--space-3);
    background: var(--surface);
    border: 1px solid var(--hairline);
    border-left: 2px solid var(--hostile);
    border-radius: var(--radius);
    font-size: 13px;
  }
  .badge {
    font-size: 10px;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--hostile);
  }
  .detail {
    color: var(--muted);
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .num, .age {
    font-variant-numeric: tabular-nums;
  }
  button {
    border: 0;
    background: transparent;
    color: var(--accent);
    padding: 4px 6px;
  }
</style>
