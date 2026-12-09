<script lang="ts">
  import { normalizeError } from "../api";
  import { app } from "../state.svelte";
  import Modal from "./Modal.svelte";
  import Spinner from "./Spinner.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const initialPageSize = app.state?.pageSize ?? 100;
  let email = $state(app.state?.contactEmail ?? "");
  let pageSize = $state<number | undefined>(
    initialPageSize > 0 ? initialPageSize : 100,
  );
  let showAll = $state(initialPageSize === 0);
  let error = $state<string | null>(null);
  let saving = $state(false);

  async function save() {
    const trimmedEmail = email.trim();
    let size = 0;
    if (!showAll) {
      const parsed = Math.floor(Number(pageSize));
      if (!Number.isFinite(parsed) || parsed < 1) {
        error = "Enter a results-per-page value of at least 1, or show all results.";
        return;
      }
      if (parsed > 100000) {
        error = "Results per page must be 100000 or fewer, or show all results.";
        return;
      }
      size = parsed;
    }

    saving = true;
    error = null;
    try {
      await app.updateSettings(trimmedEmail ? trimmedEmail : null, size);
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

    <div class="settings-divider"></div>

    <label class="field">
      <span>Results per page</span>
      <input
        type="number"
        bind:value={pageSize}
        min="1"
        max="100000"
        step="1"
        disabled={showAll}
        oninput={() => (error = null)}
      />
    </label>
    <label class="checkbox-field">
      <input
        type="checkbox"
        bind:checked={showAll}
        onchange={() => (error = null)}
      />
      <span>Show all results (disable pagination)</span>
    </label>
    <p class="hint">
      The translation list shows 100 keys per page by default. Set a different
      page size, or show all results to remove pagination completely.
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
