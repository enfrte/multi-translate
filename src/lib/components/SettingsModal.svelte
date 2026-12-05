<script lang="ts">
  import { normalizeError } from "../api";
  import { app } from "../state.svelte";
  import Modal from "./Modal.svelte";
  import Spinner from "./Spinner.svelte";

  let { onclose }: { onclose: () => void } = $props();

  let email = $state(app.state?.contactEmail ?? "");
  let error = $state<string | null>(null);
  let saving = $state(false);

  async function save() {
    saving = true;
    error = null;
    try {
      await app.updateEmail(email.trim() ? email.trim() : null);
      onclose();
    } catch (cause) {
      error = normalizeError(cause).message;
    } finally {
      saving = false;
    }
  }
</script>

<Modal title="Settings" onclose={onclose}>
  <div class="settings-form">
    <label class="field">
      <span>MyMemory contact email (optional)</span>
      <input
        type="email"
        bind:value={email}
        placeholder="you@example.com"
        autocomplete="off"
        spellcheck="false"
        oninput={() => (error = null)}
      />
    </label>
    <p class="hint">
      MyMemory's anonymous daily quota is small. Adding a contact email sends it
      as the <code>de</code> parameter and raises the limit. The email is stored
      locally in <code>settings.json</code> and is masked in error logs.
    </p>
    {#if error}
      <p class="error-text">{error}</p>
    {/if}
  </div>

  {#snippet footer()}
    <button class="button secondary" type="button" onclick={onclose} disabled={saving}>
      Cancel
    </button>
    <button class="button" type="button" onclick={save} disabled={saving}>
      {#if saving}<Spinner />{/if}
      Save
    </button>
  {/snippet}
</Modal>
