<script lang="ts">
  import { onMount } from "svelte";
  import { frameTimeMs, framesPerSecond, ipcPerSecond } from "../lib/perf";

  let fps = $state(0);
  let frame = $state(0);
  let ipc = $state(0);

  onMount(() => {
    let alive = true;
    const tick = () => {
      if (!alive) {
        return;
      }
      fps = framesPerSecond();
      frame = frameTimeMs();
      ipc = ipcPerSecond();
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    return () => {
      alive = false;
    };
  });
</script>

<aside class="perf-overlay" aria-label="Performance">
  <p>{fps.toFixed(0)} fps</p>
  <p>{frame.toFixed(1)} ms</p>
  <p>{ipc.toFixed(1)} ipc/s</p>
</aside>
