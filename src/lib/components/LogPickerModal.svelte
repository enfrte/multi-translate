<script lang="ts">
  import * as api from "../api";
  import { normalizeError } from "../api";
  import { app } from "../state.svelte";
  import type { LogEntry } from "../types";
  import Modal from "./Modal.svelte";

  let {
    logs,
    onclose,
  }: {
    logs: LogEntry[];
    onclose: () => void;
  } = $props();

  let opening = $state<string | null>(null);

  function formatSize(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }

  async function open(log: LogEntry) {
    opening = log.path;
    try {
      await api.openLog(log.path);
      onclose();
    } catch (cause) {
      app.showToast(normalizeError(cause).message, "error");
    } finally {
      opening = null;
    }
  }
</script>

<Modal title="Error logs" onclose={onclose}>
  {#if logs.length === 0}
    <p class="empty-note">No error logs yet.</p>
  {:else}
    <p class="modal-intro">Today has no log yet. Open a previous log:</p>
    <div class="log-list">
      {#each logs as log (log.path)}
        <button
          class="log-entry"
          type="button"
          disabled={opening !== null}
          onclick={() => open(log)}
        >
          <span class="log-date">{log.date}</span>
          <span class="path-text">{log.path}</span>
          <span class="muted">{formatSize(log.size)}</span>
        </button>
      {/each}
    </div>
  {/if}

  {#snippet footer()}
    <button class="button secondary" type="button" onclick={onclose}>Close</button>
  {/snippet}
</Modal>
