<script lang="ts">
  import { normalizeError } from "../api";
  import { languageLabel } from "../languages";
  import { app } from "../state.svelte";
  import type { LinkedFileView } from "../types";
  import Flag from "./Flag.svelte";
  import Modal from "./Modal.svelte";
  import Spinner from "./Spinner.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const files: LinkedFileView[] = app.linkedFiles.slice();
  const editable = files.filter((file) => file.status === "ok");

  let keyDraft = $state("");
  let values = $state<Record<string, string>>(
    Object.fromEntries(files.map((file) => [file.path, ""])),
  );
  let busyTargets = $state<Record<string, boolean>>({});
  let targetErrors = $state<Record<string, string | null>>({});
  let targetWarnings = $state<Record<string, string | null>>({});
  let keyError = $state<string | null>(null);
  let saving = $state(false);

  const busy = $derived(Object.values(busyTargets).some(Boolean));

  function suggestKey() {
    keyDraft = keyDraft
      .trim()
      .replace(/[\s-]+/g, "_")
      .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
      .toUpperCase();
  }

  async function translateFrom(file: LinkedFileView) {
    const text = (values[file.path] ?? "").trim();
    if (!text) return;

    const targets = editable.filter((target) => target.path !== file.path);
    if (targets.length === 0) return;

    for (const target of targets) {
      busyTargets[target.path] = true;
      targetErrors[target.path] = null;
      targetWarnings[target.path] = null;
    }

    await Promise.all(
      targets.map(async (target) => {
        try {
          const result = await app.translate(
            text,
            file.languageCode,
            target.languageCode,
          );
          values[target.path] = result.text;
          targetWarnings[target.path] = result.placeholderWarning;
        } catch (cause) {
          targetErrors[target.path] = normalizeError(cause).message;
        } finally {
          busyTargets[target.path] = false;
        }
      }),
    );
  }

  async function save() {
    const key = keyDraft.trim();
    if (!key) {
      keyError = "Enter a key.";
      return;
    }
    const existing = files.find(
      (file) =>
        file.status === "ok" &&
        file.entries.some((entry) => entry.key === key),
    );
    if (existing) {
      keyError = `The key “${key}” already exists in ${languageLabel(existing.languageCode)}.`;
      return;
    }
    keyError = null;

    const blanks = editable.filter((file) => !(values[file.path] ?? "").trim());
    const skipped = files.filter((file) => file.status !== "ok");

    if (blanks.length > 0 || skipped.length > 0) {
      const parts: string[] = [];
      if (blanks.length > 0) {
        parts.push(
          `These languages will be saved with an empty value:\n${blanks
            .map((file) => `  • ${languageLabel(file.languageCode)}`)
            .join("\n")}`,
        );
      }
      if (skipped.length > 0) {
        parts.push(
          `These files are missing or invalid and will be skipped:\n${skipped
            .map((file) => `  • ${file.path}`)
            .join("\n")}`,
        );
      }
      const proceed = await app.confirm({
        title: "Save with empty values?",
        message: parts.join("\n\n"),
        confirmLabel: "Save anyway",
      });
      if (!proceed) return;
    }

    saving = true;
    try {
      const results = await app.addKey(
        key,
        files.map((file) => ({
          path: file.path,
          value: values[file.path] ?? "",
        })),
      );
      const failed = results.filter((result) => !result.ok);
      const succeeded = results.filter((result) => result.ok);
      onclose();
      if (failed.length > 0) {
        const sections: string[] = [];
        if (succeeded.length > 0) {
          sections.push(
            `Updated:\n${succeeded
              .map((result) => `  • ${result.path}`)
              .join("\n")}`,
          );
        }
        sections.push(
          `Not updated:\n${failed
            .map(
              (result) =>
                `  • ${result.path}\n    ${result.error ?? "Unknown error"}`,
            )
            .join("\n")}`,
        );
        await app.alert("Some files were not updated", sections.join("\n\n"));
      } else {
        app.showToast(`Added “${key}” to ${results.length} files`, "success");
        await app.revealKey(key);
      }
    } catch (cause) {
      keyError = normalizeError(cause).message;
    } finally {
      saving = false;
    }
  }
</script>

<Modal title="Add translation" onclose={onclose} wide>
  <div class="add-key-form">
    <label class="field">
      <span>Key</span>
      <input
        type="text"
        bind:value={keyDraft}
        placeholder="START_BUTTON"
        autocomplete="off"
        spellcheck="false"
        oninput={() => (keyError = null)}
      />
    </label>
    <div class="key-hint">
      <span>UPPER_SNAKE_CASE is suggested but not required.</span>
      <button class="link-button" type="button" onclick={suggestKey}>
        Convert to UPPER_SNAKE_CASE
      </button>
    </div>
    {#if keyError}
      <p class="error-text">{keyError}</p>
    {/if}

    <div class="add-language-list">
      {#each files as file (file.path)}
        {@const unavailable = file.status !== "ok"}
        <div class="add-language" class:unavailable>
          <div class="add-language-header">
            <Flag code={file.flagCountryCode} title={languageLabel(file.languageCode)} />
            <span class="language-code">{file.languageCode.toUpperCase()}</span>
            <span class="language-name">{languageLabel(file.languageCode)}</span>
            {#if file.isSource}
              <span class="badge accent">source</span>
            {/if}
            {#if file.status === "missing"}
              <span class="badge danger">missing</span>
            {:else if file.status === "invalid"}
              <span class="badge danger">invalid</span>
            {/if}
            {#if busyTargets[file.path]}
              <span class="target-spinner"><Spinner /></span>
            {/if}
          </div>

          <div class="add-language-body">
            <textarea
              bind:value={values[file.path]}
              rows="3"
              placeholder={unavailable
                ? "This file will be skipped."
                : "Translation for this language"}
              disabled={unavailable || saving}
              spellcheck="false"
              oninput={() => {
                targetErrors[file.path] = null;
                targetWarnings[file.path] = null;
              }}
            ></textarea>
            <button
              class="robot-button"
              type="button"
              disabled={unavailable ||
                saving ||
                busy ||
                editable.length < 2 ||
                !(values[file.path] ?? "").trim()}
              onclick={() => translateFrom(file)}
              title="Translate this text into the other linked languages"
              aria-label={`Translate from ${languageLabel(file.languageCode)}`}
            >
              <svg viewBox="0 0 24 24" aria-hidden="true">
                <rect x="4" y="8" width="16" height="11" rx="3" fill="none" stroke="currentColor" stroke-width="1.7" />
                <path d="M12 8V5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
                <circle cx="12" cy="4" r="1.4" fill="currentColor" />
                <circle cx="9" cy="13" r="1.4" fill="currentColor" />
                <circle cx="15" cy="13" r="1.4" fill="currentColor" />
                <path d="M9 16h6" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
                <path d="M2 12v3M22 12v3" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
              </svg>
            </button>
          </div>

          {#if targetErrors[file.path]}
            <p class="error-text small">{targetErrors[file.path]}</p>
          {:else if targetWarnings[file.path]}
            <p class="warning-text small">{targetWarnings[file.path]}</p>
          {/if}
        </div>
      {/each}
    </div>
  </div>

  {#snippet footer()}
    <button class="button secondary" type="button" onclick={onclose} disabled={saving}>
      Cancel
    </button>
    <button class="button" type="button" onclick={save} disabled={saving || busy}>
      {#if saving}<Spinner />{/if}
      Add key
    </button>
  {/snippet}
</Modal>
