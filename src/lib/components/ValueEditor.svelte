<script lang="ts">
  import { onMount } from "svelte";
  import { normalizeError } from "../api";

  let {
    value,
    onsave,
    oncancel,
    onsaved,
  }: {
    value: string;
    onsave: (text: string) => Promise<void>;
    oncancel: () => void;
    onsaved?: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let text = $state(value);
  let saving = $state(false);
  let saved = $state(false);
  let error = $state<string | null>(null);
  let cancelled = $state(false);
  let textarea: HTMLTextAreaElement | undefined = $state();

  const rows = $derived(
    Math.min(
      12,
      Math.max(2, (text.match(/\n/g)?.length ?? 0) + Math.ceil(text.length / 60)),
    ),
  );

  onMount(() => {
    textarea?.focus();
    textarea?.setSelectionRange(text.length, text.length);
  });

  function keydown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      cancelled = true;
      text = value;
      oncancel();
      return;
    }
    if ((event.ctrlKey || event.metaKey) && event.key === "Enter") {
      event.preventDefault();
      void save(true);
    }
  }

  function blur() {
    if (cancelled) return;
    void save(false);
  }

  async function save(stayEditing: boolean) {
    if (saving || cancelled) return;
    if (text === value) {
      oncancel();
      return;
    }
    saving = true;
    saved = false;
    error = null;
    try {
      await onsave(text);
      saved = true;
      onsaved?.();
      setTimeout(() => {
        saved = false;
      }, 1600);
      if (!stayEditing) oncancel();
    } catch (cause) {
      error = normalizeError(cause).message;
      textarea?.focus();
    } finally {
      saving = false;
    }
  }
</script>

<div class="value-editor">
  <textarea
    bind:this={textarea}
    bind:value={text}
    {rows}
    onkeydown={keydown}
    onblur={blur}
    oninput={() => {
      saved = false;
      error = null;
    }}
    spellcheck="false"
    autocomplete="off"
  ></textarea>
  <div class="value-editor-status">
    {#if saving}
      <span class="muted">Saving…</span>
    {:else if saved}
      <span class="saved-indicator">Saved</span>
    {:else if error}
      <span class="error-text">{error}</span>
    {:else}
      <span class="muted">Ctrl/Cmd+Enter saves · Esc cancels</span>
    {/if}
  </div>
</div>
