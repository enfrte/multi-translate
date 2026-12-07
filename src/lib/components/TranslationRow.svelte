<script lang="ts">
  import { languageLabel } from "../languages";
  import { app } from "../state.svelte";
  import type { Entry, LinkedFileView } from "../types";
  import Flag from "./Flag.svelte";
  import ValueEditor from "./ValueEditor.svelte";

  let {
    entry,
    files,
    expanded,
    ontoggle,
  }: {
    entry: Entry;
    files: LinkedFileView[];
    expanded: boolean;
    ontoggle: () => void;
  } = $props();

  let editingPath = $state<string | null>(null);

  const sourceFile = $derived(files.find((file) => file.isSource) ?? null);
  const sourceValue = $derived(
    sourceFile?.entries.find((candidate) => candidate.key === entry.key)?.value ??
      "",
  );

  function valueFor(file: LinkedFileView): string | null {
    const match = file.entries.find((candidate) => candidate.key === entry.key);
    return match ? match.value : null;
  }

  function startEditing(file: LinkedFileView) {
    if (file.status !== "ok") return;
    editingPath = file.path;
  }

  async function save(file: LinkedFileView, text: string) {
    await app.saveValue(file.path, entry.key, text);
  }
</script>

<div class="translation-row" class:expanded data-key={entry.key}>
  <button
    class="row-header"
    type="button"
    onclick={ontoggle}
    aria-expanded={expanded}
    aria-controls={`row-body-${entry.key}`}
  >
    <span class="chevron" class:open={expanded} aria-hidden="true">›</span>
    <span class="row-key-block">
      {#if entry.group.length > 0}
        <span class="row-group" title={entry.group.join(" › ")}>
          {entry.group.join(" › ")}
        </span>
      {/if}
      <code class="row-key">{entry.key}</code>
    </span>
    <span class="row-source" title={sourceValue}>{sourceValue || "—"}</span>
  </button>

  {#if expanded}
    <div class="row-body" id={`row-body-${entry.key}`}>
      {#each files as file (file.path)}
        {@const value = valueFor(file)}
        {@const missing = value === null}
        <div
          class="language-line"
          class:missing
          class:source={file.isSource}
          class:unavailable={file.status !== "ok"}
        >
          <div class="language-meta">
            <Flag code={file.flagCountryCode} title={languageLabel(file.languageCode)} />
            <span class="language-code">{file.languageCode.toUpperCase()}</span>
            <span class="language-name">{languageLabel(file.languageCode)}</span>
            {#if file.isSource}
              <span class="badge accent">source</span>
            {/if}
            {#if file.status === "missing"}
              <span class="badge danger">missing file</span>
            {:else if file.status === "invalid"}
              <span class="badge danger">invalid</span>
            {/if}
          </div>

          {#if file.status !== "ok"}
            <p class="line-note">
              {file.status === "missing"
                ? "The file no longer exists. Relink or remove it above."
                : file.error ?? "This file cannot be read."}
            </p>
          {:else if editingPath === file.path}
            <ValueEditor
              value={value ?? ""}
              onsave={(text) => save(file, text)}
              oncancel={() => (editingPath = null)}
            />
          {:else}
            <button
              class="value-display"
              class:empty={missing}
              type="button"
              onclick={() => startEditing(file)}
              title={missing ? "Click to add this key" : "Click to edit"}
            >
              {#if missing}
                <span class="missing-label">Missing — click to add</span>
              {:else if value}
                <span class="value-text">{value}</span>
              {:else}
                <span class="empty-label">Empty — click to edit</span>
              {/if}
            </button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
</div>
