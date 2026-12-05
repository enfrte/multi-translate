<script lang="ts">
  import { dialogs } from "../dialogs.svelte";
  import Modal from "./Modal.svelte";
</script>

{#if dialogs.alertState}
  {@const state = dialogs.alertState}
  <Modal title={state.title} onclose={() => dialogs.resolveAlert()}>
    <p class="dialog-message pre-wrap">{state.message}</p>
    {#snippet footer()}
      <button class="button" type="button" onclick={() => dialogs.resolveAlert()}>
        OK
      </button>
    {/snippet}
  </Modal>
{/if}
