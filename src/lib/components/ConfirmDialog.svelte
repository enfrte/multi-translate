<script lang="ts">
  import { dialogs } from "../dialogs.svelte";
  import Modal from "./Modal.svelte";
</script>

{#if dialogs.confirmState}
  {@const state = dialogs.confirmState}
  <Modal title={state.title} onclose={() => dialogs.resolveConfirm(false)}>
    <p class="dialog-message pre-wrap">{state.message}</p>
    {#snippet footer()}
      <button
        class="button secondary"
        type="button"
        onclick={() => dialogs.resolveConfirm(false)}
      >
        {state.cancelLabel}
      </button>
      <button
        class="button"
        class:danger={state.danger}
        type="button"
        onclick={() => dialogs.resolveConfirm(true)}
      >
        {state.confirmLabel}
      </button>
    {/snippet}
  </Modal>
{/if}
