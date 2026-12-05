<script lang="ts">
  import { app } from "../state.svelte";
</script>

{#if app.toast}
  <div class="toast toast-{app.toast.kind}" role="status">
    {app.toast.message}
  </div>
{/if}
