<script lang="ts">
  import { languageLabel } from "../languages";
  import { app } from "../state.svelte";
  import Flag from "./Flag.svelte";

  let collapsed = $state(false);
  let extraDetail = $state<{
    path: string;
    key: string;
    value: string;
    language: string;
  } | null>(null);

  const problemFiles = $derived(
    app.linkedFiles.filter((file) => file.status !== "ok"),
  );
  const mismatchFiles = $derived(
    (app.state?.keyReport.files ?? []).filter(
      (file) => file.missing.length > 0 || file.extra.length > 0,
    ),
  );
  const issueCount = $derived(
    problemFiles.length +
      mismatchFiles.reduce(
        (total, file) => total + file.missing.length + file.extra.length,
        0,
      ),
  );

  function fileFor(path: string) {
    return app.linkedFiles.find((file) => file.path === path);
  }

  function showExtra(path: string, key: string) {
    const file = fileFor(path);
    const value =
      file?.entries.find((entry) => entry.key === key)?.value ?? "(empty)";
    if (extraDetail?.path === path && extraDetail.key === key) {
      extraDetail = null;
      return;
    }
    extraDetail = {
      path,
      key,
      value,
      language: file ? languageLabel(file.languageCode) : path,
    };
  }
</script>

{#if issueCount > 0 || app.state?.settingsWarning}
  <section class="warning-banner" aria-label="Translation warnings">
    <button
      class="warning-header"
      type="button"
      onclick={() => (collapsed = !collapsed)}
      aria-expanded={!collapsed}
    >
      <span class="warning-icon" aria-hidden="true">!</span>
      <span>
        {issueCount > 0
          ? `${issueCount} translation ${issueCount === 1 ? "issue" : "issues"}`
          : "Settings warning"}
      </span>
      <span class="warning-toggle">{collapsed ? "Show" : "Hide"}</span>
    </button>

    {#if !collapsed}
      <div class="warning-content">
        {#if app.state?.settingsWarning}
          <p class="warning-line">{app.state.settingsWarning}</p>
        {/if}

        {#each problemFiles as file (file.path)}
          <div class="warning-file">
            <div class="warning-file-title">
              <Flag code={file.flagCountryCode} title={languageLabel(file.languageCode)} />
              <strong>{languageLabel(file.languageCode)}</strong>
              <span class="path-text">{file.path}</span>
              {#if file.isSource}<span class="badge accent">source</span>{/if}
              <span class="badge danger">
                {file.status === "missing" ? "missing" : "invalid"}
              </span>
            </div>
            <p class="warning-line">
              {file.error ?? "This file cannot be read."}
              {#if file.errorLine != null || file.errorColumn != null}
                <span class="muted">
                  (line {file.errorLine ?? "?"}, column {file.errorColumn ?? "?"})
                </span>
              {/if}
            </p>
            {#if file.duplicateKeys.length > 0}
              <p class="warning-line">
                Duplicate keys:
                {#each file.duplicateKeys as key (key)}
                  <code class="inline-code">{key}</code>
                {/each}
              </p>
            {/if}
            <div class="warning-actions">
              {#if file.status === "invalid"}
                <button class="small-button" type="button" onclick={() => app.reload(file.path)}>
                  Reload
                </button>
              {/if}
              <button class="small-button" type="button" onclick={() => app.relink(file.path)}>
                Relink
              </button>
              <button class="small-button danger-text" type="button" onclick={() => app.remove(file.path)}>
                Remove
              </button>
            </div>
          </div>
        {/each}

        {#each mismatchFiles as file (file.path)}
          {@const linked = fileFor(file.path)}
          <div class="warning-file">
            <div class="warning-file-title">
              {#if linked}
                <Flag code={linked.flagCountryCode} title={languageLabel(linked.languageCode)} />
                <strong>{languageLabel(linked.languageCode)}</strong>
              {/if}
              <span class="path-text">{file.path}</span>
            </div>

            {#if file.missing.length > 0}
              <div class="key-chip-group">
                <span class="key-chip-label">Missing from this file</span>
                {#each file.missing as key (key)}
                  <button
                    class="key-chip missing-chip"
                    type="button"
                    onclick={() => app.revealKey(key)}
                    title="Show this key in the source list"
                  >
                    {key}
                  </button>
                {/each}
              </div>
            {/if}

            {#if file.extra.length > 0}
              <div class="key-chip-group">
                <span class="key-chip-label">Extra keys not in source</span>
                {#each file.extra as key (key)}
                  <button
                    class="key-chip extra-chip"
                    type="button"
                    onclick={() => showExtra(file.path, key)}
                    title="Show the value of this extra key"
                  >
                    {key}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        {/each}

        {#if extraDetail}
          <div class="extra-detail">
            <div>
              <strong>{extraDetail.key}</strong>
              <span class="muted"> in {extraDetail.language}</span>
            </div>
            <p class="pre-wrap">{extraDetail.value}</p>
            <button class="small-button" type="button" onclick={() => (extraDetail = null)}>
              Close
            </button>
          </div>
        {/if}
      </div>
    {/if}
  </section>
{/if}
