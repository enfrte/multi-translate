<script lang="ts">
  import * as api from "../api";
  import { normalizeError } from "../api";
  import { dialogs } from "../dialogs.svelte";
  import { app } from "../state.svelte";
  import Modal from "./Modal.svelte";

  async function openLink(url: string) {
    try {
      await api.openUrl(url);
    } catch (cause) {
      app.showToast(normalizeError(cause).message, "error");
    }
  }
</script>

{#if dialogs.alertState}
  {@const state = dialogs.alertState}
  <Modal title={state.title} onclose={() => dialogs.resolveAlert()}>
    <p class="dialog-message pre-wrap">{state.message}</p>
    {#if state.links?.length}
      <ul class="dialog-links">
        {#each state.links as link (link.url)}
          <li>
            <button
              class="link-button"
              type="button"
              onclick={() => openLink(link.url)}
            >
              {link.label}
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    {#snippet footer()}
      <button class="button" type="button" onclick={() => dialogs.resolveAlert()}>
        OK
      </button>
    {/snippet}
  </Modal>
{/if}
