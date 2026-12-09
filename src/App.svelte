<script lang="ts">
  import { listen } from "@tauri-apps/api/event";
  import { onMount } from "svelte";
  import AddKeyModal from "./lib/components/AddKeyModal.svelte";
  import AlertDialog from "./lib/components/AlertDialog.svelte";
  import ConfirmDialog from "./lib/components/ConfirmDialog.svelte";
  import LinkFileModal from "./lib/components/LinkFileModal.svelte";
  import LogPickerModal from "./lib/components/LogPickerModal.svelte";
  import SettingsModal from "./lib/components/SettingsModal.svelte";
  import SourcePickerModal from "./lib/components/SourcePickerModal.svelte";
  import Spinner from "./lib/components/Spinner.svelte";
  import Toast from "./lib/components/Toast.svelte";
  import TranslationRow from "./lib/components/TranslationRow.svelte";
  import WarningBanner from "./lib/components/WarningBanner.svelte";
  import { app } from "./lib/state.svelte";
  import type { LogEntry } from "./lib/types";

  let showLink = $state(false);
  let showSource = $state(false);
  let showSettings = $state(false);
  let showAdd = $state(false);
  let showLogs = $state(false);
  let logFiles = $state<LogEntry[]>([]);

  const source = $derived(app.sourceFile);
  const sourceBroken = $derived(
    app.linkedFiles.length > 0 && (!source || source.status !== "ok"),
  );
  const canAdd = $derived(
    app.linkedFiles.some((file) => file.status === "ok"),
  );
  const filtered = $derived(app.search.trim().length >= 2);
  const paginated = $derived(
    app.pageSize > 0 && app.rows.length > app.pageSize,
  );
  const pageStart = $derived(
    paginated ? (app.currentPage - 1) * app.pageSize + 1 : 0,
  );
  const pageEnd = $derived(
    paginated
      ? Math.min(app.currentPage * app.pageSize, app.rows.length)
      : app.rows.length,
  );

  let listArea = $state<HTMLElement | null>(null);

  async function showAbout() {
    const version = app.info?.version ? ` ${app.info.version}` : "";
    await app.alert(
      "About Multi Translate",
      `Multi Translate${version}\n\nEdit linked translation JSON files side by side and machine-translate text with MyMemory.\n\n${
        app.info?.logDir ? `Error logs: ${app.info.logDir}` : ""
      }`,
      [
        {
          label: "GitHub — enfrte/multi-translate",
          url: "https://github.com/enfrte/multi-translate",
        },
      ],
    );
  }

  async function openErrorLog() {
    const logs = await app.errorLogs();
    if (logs) {
      logFiles = logs.logs;
      showLogs = true;
    }
  }

  async function handleMenu(id: string) {
    switch (id) {
      case "link-file":
        showLink = true;
        break;
      case "change-source":
        if (app.linkedFiles.length === 0) {
          app.showToast("Link a translation file first", "info");
        } else {
          showSource = true;
        }
        break;
      case "settings":
        showSettings = true;
        break;
      case "error-log":
        await openErrorLog();
        break;
      case "open-log-folder":
        await app.openLogFolder();
        break;
      case "about":
        await showAbout();
        break;
    }
  }

  onMount(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void (async () => {
      const firstRun = await app.init();
      if (disposed) return;
      if (firstRun) showLink = true;

      unlisten = await listen<string>("menu-action", (event) => {
        void handleMenu(event.payload);
      });
    })();

    return () => {
      disposed = true;
      unlisten?.();
    };
  });

  function onSearch(event: Event) {
    app.setSearch((event.currentTarget as HTMLInputElement).value);
  }

  function changePage(page: number) {
    app.setPage(page);
    listArea?.scrollTo({ top: 0, behavior: "smooth" });
  }

  function openAdd() {
    if (!canAdd) {
      app.showToast("No editable translation files are linked", "error");
      return;
    }
    showAdd = true;
  }
</script>

<main class="app-shell">
  <header class="app-header">
    <div class="brand">
      <div class="brand-mark" aria-hidden="true">A<span>文</span></div>
      <div class="brand-text">
        <h1>Multi Translate</h1>
        {#if source}
          <span class="brand-sub" title={source.path}>
            Source: {source.languageCode.toUpperCase()} · {source.path.split(/[\\/]/).pop()}
          </span>
        {:else}
          <span class="brand-sub">Side-by-side translation editing</span>
        {/if}
      </div>
    </div>

    <div class="header-actions">
      <button class="button secondary small" type="button" onclick={() => (showLink = true)}>
        <span aria-hidden="true">＋</span> Link file
      </button>
      <button
        class="button secondary small"
        type="button"
        disabled={app.linkedFiles.length === 0}
        onclick={() => (showSource = true)}
      >
        Change source
      </button>
      <button
        class="button secondary small"
        type="button"
        disabled={app.linkedFiles.length === 0 || app.refreshing}
        onclick={() => app.refresh()}
        title="Refresh if source file directly edited"
      >
        <span aria-hidden="true">↻</span> Refresh
      </button>
      <button class="button secondary small" type="button" onclick={() => (showSettings = true)}>
        Settings
      </button>
    </div>
  </header>

  {#if app.loading}
    <div class="full-center">
      <Spinner />
      <p class="muted">Loading linked translation files…</p>
    </div>
  {:else if app.fatalError}
    <div class="full-center">
      <h2>Could not start</h2>
      <pre class="error-box">{app.fatalError}</pre>
      <button class="button" type="button" onclick={() => app.init()}>Try again</button>
    </div>
  {:else if app.linkedFiles.length === 0}
    <div class="empty-state">
      <div class="empty-illustration" aria-hidden="true">
        <span class="flag fi fi-gb"></span>
        <span class="arrow">⇄</span>
        <span class="flag fi fi-fi"></span>
      </div>
      <h2>No translation files linked yet</h2>
      <p>
        Choose the language of your first JSON file, then pick the file. It becomes
        the source file, and every other linked file is compared against its keys.
      </p>
      <button class="button" type="button" onclick={() => (showLink = true)}>
        Link your first translation file
      </button>
    </div>
  {:else}
    <WarningBanner />

    <section class="list-toolbar">
      <div class="toolbar-row">
        <label class="search-field">
          <span class="search-icon" aria-hidden="true">⌕</span>
          <input
            type="search"
            placeholder="Search by key or value (min 2 characters)"
            value={app.search}
            oninput={onSearch}
            autocomplete="off"
          />
        </label>
        <span class="row-count">
          {#if paginated}
            {pageStart}–{pageEnd} of {app.rows.length}
            {app.rows.length === 1 ? "key" : "keys"}{#if filtered} matched{/if}
          {:else}
            {app.rows.length}
            {app.rows.length === 1 ? "key" : "keys"}{#if filtered} matched{/if}
          {/if}
        </span>
      </div>
      <button
        class="add-row-button"
        type="button"
        disabled={!canAdd}
        onclick={openAdd}
        title={canAdd ? "Add a key to every linked file" : "Link an editable file first"}
      >
        <span class="plus" aria-hidden="true">＋</span>
        Add translation
      </button>
    </section>

    <section class="list-area" aria-label="Translation keys" bind:this={listArea}>
      {#if sourceBroken}
        <div class="empty-state compact">
          <h2>The source file cannot be read</h2>
          <p>
            {source?.error ??
              "No source file is selected. Use “Change source” to choose a readable linked file."}
            {#if source?.errorLine != null || source?.errorColumn != null}
              <span class="muted">
                (line {source?.errorLine ?? "?"}, column {source?.errorColumn ?? "?"})
              </span>
            {/if}
          </p>
          <div class="inline-actions">
            {#if source?.status === "invalid"}
              <button class="button secondary small" type="button" onclick={() => source && app.reload(source.path)}>
                Reload
              </button>
            {/if}
            <button class="button secondary small" type="button" onclick={() => (showSource = true)}>
              Change source
            </button>
            <button class="button secondary small" type="button" onclick={() => (showLink = true)}>
              Link file
            </button>
          </div>
        </div>
      {:else if app.sourceEntries.length === 0}
        <div class="empty-state compact">
          <h2>The source file has no keys</h2>
          <p>Add the first key, or link another file and make it the source.</p>
        </div>
      {:else if app.rows.length === 0}
        <div class="empty-state compact">
          <h2>No keys match “{app.search}”</h2>
          <p>Search matches keys and values in every readable linked file.</p>
          <button class="button secondary small" type="button" onclick={() => app.setSearch("")}>
            Clear search
          </button>
        </div>
      {:else}
        {#each app.pageRows as entry (entry.key)}
          <TranslationRow
            {entry}
            files={app.linkedFiles}
            expanded={app.isExpanded(entry.key)}
            ontoggle={() => app.toggleExpanded(entry.key)}
          />
        {/each}
      {/if}

      <div class="list-footer">
        {#if app.totalPages > 1}
          <nav class="pagination" aria-label="Pagination">
            <button
              class="button secondary small"
              type="button"
              disabled={app.currentPage <= 1}
              onclick={() => changePage(1)}
              aria-label="First page"
            >
              « First
            </button>
            <button
              class="button secondary small"
              type="button"
              disabled={app.currentPage <= 1}
              onclick={() => changePage(app.currentPage - 1)}
              aria-label="Previous page"
            >
              ‹ Prev
            </button>
            <span class="pagination-info" aria-live="polite">
              Page {app.currentPage} of {app.totalPages}
            </span>
            <button
              class="button secondary small"
              type="button"
              disabled={app.currentPage >= app.totalPages}
              onclick={() => changePage(app.currentPage + 1)}
              aria-label="Next page"
            >
              Next ›
            </button>
            <button
              class="button secondary small"
              type="button"
              disabled={app.currentPage >= app.totalPages}
              onclick={() => changePage(app.totalPages)}
              aria-label="Last page"
            >
              Last »
            </button>
          </nav>
        {/if}
      </div>
    </section>
  {/if}
</main>

{#if showLink}
  <LinkFileModal firstRun={app.linkedFiles.length === 0} onclose={() => (showLink = false)} />
{/if}

{#if showSource}
  <SourcePickerModal onclose={() => (showSource = false)} />
{/if}

{#if showSettings}
  <SettingsModal onclose={() => (showSettings = false)} />
{/if}

{#if showAdd}
  <AddKeyModal onclose={() => (showAdd = false)} />
{/if}

{#if showLogs}
  <LogPickerModal logs={logFiles} onclose={() => (showLogs = false)} />
{/if}

<ConfirmDialog />
<AlertDialog />
<Toast />
