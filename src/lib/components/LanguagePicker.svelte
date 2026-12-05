<script lang="ts">
  import { languages, type Language } from "../languages";
  import Flag from "./Flag.svelte";

  let {
    selected = "",
    onselect,
    excluded = [],
  }: {
    selected?: string;
    onselect: (language: Language) => void;
    excluded?: string[];
  } = $props();

  let query = $state("");

  const filtered = $derived.by(() => {
    const search = query.trim().toLocaleLowerCase();
    if (!search) return languages;
    return languages.filter(
      (language) =>
        language.code.includes(search) ||
        language.name.toLocaleLowerCase().includes(search),
    );
  });
</script>

<div class="language-picker">
  <label class="field">
    <span>Search languages</span>
    <input
      type="search"
      placeholder="Language name or ISO 639-1 code"
      bind:value={query}
      autocomplete="off"
    />
  </label>

  <div class="language-list" role="listbox" aria-label="Languages">
    {#each filtered as language (language.code)}
      {@const isLinked = excluded.includes(language.code)}
      <button
        type="button"
        class="language-option"
        class:selected={selected === language.code}
        class:disabled={isLinked}
        disabled={isLinked}
        onclick={() => onselect(language)}
        role="option"
        aria-selected={selected === language.code}
      >
        <Flag code={language.flag} title={language.name} />
        <span class="language-code">{language.code}</span>
        <span class="language-name">{language.name}</span>
        {#if isLinked}
          <span class="badge muted">linked</span>
        {/if}
      </button>
    {:else}
      <p class="empty-note">No languages match “{query}”.</p>
    {/each}
  </div>
</div>
