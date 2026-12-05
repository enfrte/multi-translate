<script lang="ts">
  import { languageLabel } from "../languages";
  import { app } from "../state.svelte";
  import Flag from "./Flag.svelte";
  import Modal from "./Modal.svelte";

  let { onclose }: { onclose: () => void } = $props();
  let busyPath = $state<string | null>(null);

  async function choose(path: string) {
    busyPath = path;
    await app.setSource(path);
    busyPath = null;
    onclose();
  }
</script>

<Modal title="Change source file" onclose={onclose}>
  <p class="modal-intro">
    The source file supplies the key order and the keys that every other linked
    file is compared against.
  </p>

  <div class="file-choice-list">
    {#each app.linkedFiles as file (file.path)}
      <button
        class="file-choice"
        class:current={file.path === app.state?.sourcePath}
        class:unavailable={file.status !== "ok"}
        type="button"
        disabled={file.status !== "ok" || busyPath !== null}
        onclick={() => choose(file.path)}
      >
        <Flag code={file.flagCountryCode} title={languageLabel(file.languageCode)} />
        <span class="file-choice-main">
          <strong>{languageLabel(file.languageCode)}</strong>
          <span class="path-text">{file.path}</span>
        </span>
        {#if file.path === app.state?.sourcePath}
          <span class="badge accent">source</span>
        {:else if file.status === "missing"}
          <span class="badge danger">missing</span>
        {:else if file.status === "invalid"}
          <span class="badge danger">invalid</span>
        {/if}
      </button>
    {/each}
  </div>

  {#snippet footer()}
    <button class="button secondary" type="button" onclick={onclose}>Cancel</button>
  {/snippet}
</Modal>
