<script lang="ts">
  let { title, detail }: { title: string; detail: string } = $props();
</script>

<section class="card">
  <h2>{title}</h2>
  <p>{detail}</p>
  <p class="muted">
    Nothing is requested from the server for this view yet, and no sample rows are shown.
  </p>
</section>
