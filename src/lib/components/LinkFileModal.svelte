<script lang="ts">
  import { countries } from "../countries";
  import { normalizeError } from "../api";
  import { app } from "../state.svelte";
  import type { Language } from "../languages";
  import Flag from "./Flag.svelte";
  import LanguagePicker from "./LanguagePicker.svelte";
  import Modal from "./Modal.svelte";
  import Spinner from "./Spinner.svelte";

  let {
    firstRun = false,
    onclose,
  }: {
    firstRun?: boolean;
    onclose: () => void;
  } = $props();

  let selected = $state<Language | null>(null);
  let flagCode = $state("");
  let error = $state<string | null>(null);
  let busy = $state(false);

  const linkedCodes = $derived(
    app.linkedFiles.map((file) => file.languageCode.toLowerCase()),
  );

  function choose(language: Language) {
    selected = language;
    flagCode = language.flag;
    error = null;
  }

  async function continueFlow() {
    if (!selected) {
      error = "Choose a language first.";
      return;
    }
    error = null;
    busy = true;
    try {
      const path = await app.pickJsonFile();
      if (!path) return;
      await app.linkFile(path, selected.code, flagCode || selected.flag);
      onclose();
    } catch (cause) {
      const normalized = normalizeError(cause);
      let message = normalized.message;
      if (normalized.line != null || normalized.column != null) {
        message += ` (line ${normalized.line ?? "?"}, column ${normalized.column ?? "?"})`;
      }
      if (normalized.path) {
        message = `${normalized.path}\n\n${message}`;
      }
      error = message;
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  title={firstRun ? "Link your first translation file" : "Link translation file"}
  onclose={onclose}
  wide
>
  <p class="modal-intro">
    {#if firstRun}
      Choose the language of the file you want to link, then pick the JSON file.
      The first linked file becomes the source file.
    {:else}
      Choose the language for the file you want to add, then pick the JSON file.
    {/if}
  </p>

  <LanguagePicker
    selected={selected?.code ?? ""}
    onselect={choose}
    excluded={linkedCodes}
  />

  {#if selected}
    <div class="selected-language">
      <div class="selected-language-title">
        <Flag code={flagCode || selected.flag} title={selected.name} />
        <strong>{selected.name}</strong>
        <span class="badge">{selected.code}</span>
      </div>
      <label class="field compact">
        <span>Flag / country override</span>
        <select bind:value={flagCode}>
          {#each countries as country (country.code)}
            <option value={country.code}>{country.name} ({country.code})</option>
          {/each}
        </select>
      </label>
      <p class="hint">
        Flags and languages do not map one to one. Pick the country flag that makes
        sense for this language.
      </p>
    </div>
  {/if}

  {#if error}
    <pre class="error-box">{error}</pre>
  {/if}

  {#snippet footer()}
    <button class="button secondary" type="button" onclick={onclose}>
      {firstRun ? "Skip for now" : "Cancel"}
    </button>
    <button
      class="button"
      type="button"
      disabled={busy || !selected}
      onclick={continueFlow}
    >
      {#if busy}<Spinner />{/if}
      Choose file…
    </button>
  {/snippet}
</Modal>
