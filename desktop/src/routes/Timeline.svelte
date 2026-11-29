<script lang="ts">
  let { timeline }: { timeline: unknown } = $props();

  const series = $derived.by(() => {
    if (!timeline || typeof timeline !== "object" || Array.isArray(timeline)) {
      return [] as number[];
    }
    const values = (timeline as { damage_out?: unknown }).damage_out;
    if (!Array.isArray(values)) {
      return [];
    }
    return values.filter((value): value is number => typeof value === "number" && value >= 0);
  });

  const bars = $derived.by(() => {
    const peak = Math.max(1, ...series);
    const step = Math.max(1, Math.ceil(series.length / 48));
    const picked: number[] = [];
    for (let index = 0; index < series.length; index += step) {
      const slice = series.slice(index, index + step);
      picked.push(Math.max(...slice) / peak);
    }
    return picked;
  });
</script>

{#if bars.length > 0}
  <svg class="timeline" viewBox="0 0 240 48" role="img" aria-label="Damage dealt over the session">
    {#each bars as height, index (index)}
      <rect
        x={index * (240 / bars.length)}
        y={48 - Math.max(1, height * 46)}
        width={Math.max(1, 240 / bars.length - 1)}
        height={Math.max(1, height * 46)}
        fill="#7eb6ff"
      />
    {/each}
  </svg>
{/if}
