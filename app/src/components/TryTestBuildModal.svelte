<script lang="ts">
  // Modal to find, download (SHA-256 verified) and open active test builds without signing in to GitHub.
  import { onDestroy, onMount } from "svelte";
  import { api, errorText, type DeviceStatus, type ReportDevice } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import Status from "./Status.svelte";
  import {
    assetKindLabelKey,
    connectedUsbIds,
    filterBuilds,
    formatBuildDate,
    formatBytes,
    matchingUsbIds,
    recommendedAsset,
    visibleAssets,
    type DownloadedTestBuild,
    type TestBuildAsset,
    type TestBuildEntry,
    type TestBuildsList,
  } from "../lib/testBuilds";

  interface Props {
    status: DeviceStatus;
    unknown?: ReportDevice[];
    onclose: () => void;
  }

  let { status, unknown = [], onclose }: Props = $props();

  let dialog: HTMLDivElement | undefined = $state();
  let closeButton: HTMLButtonElement | undefined = $state();
  let alive = true;

  let loading = $state(true);
  let loadError = $state<string | null>(null);
  let list = $state<TestBuildsList | null>(null);
  let query = $state("");

  let downloading = $state<Record<string, boolean>>({});
  let downloaded = $state<Record<string, DownloadedTestBuild>>({});
  let downloadErrors = $state<Record<string, string>>({});
  let openError = $state<string | null>(null);

  const connected = $derived(connectedUsbIds(status, unknown));
  const filtered = $derived(list ? filterBuilds(list.builds, query, connected) : []);
  const matched = $derived(filtered.filter((build) => matchingUsbIds(build, connected).length > 0));
  const others = $derived(filtered.filter((build) => matchingUsbIds(build, connected).length === 0));

  const assetKey = (branch: string, asset: TestBuildAsset) => `${branch}::${asset.name}`;

  async function load() {
    loading = true;
    loadError = null;
    try {
      const result = await api.testBuildsList();
      if (!alive) return;
      list = result;
    } catch (e) {
      if (!alive) return;
      loadError = errorText(e);
    } finally {
      if (alive) loading = false;
    }
  }

  async function download(build: TestBuildEntry, asset: TestBuildAsset) {
    const key = assetKey(build.branch, asset);
    if (downloading[key]) return;
    downloading = { ...downloading, [key]: true };
    downloadErrors = { ...downloadErrors, [key]: "" };
    openError = null;
    try {
      const saved = await api.testBuildsDownload(build.branch, asset.name);
      if (!alive) return;
      downloaded = { ...downloaded, [key]: saved };
    } catch (e) {
      if (!alive) return;
      downloadErrors = { ...downloadErrors, [key]: errorText(e) };
    } finally {
      if (alive) downloading = { ...downloading, [key]: false };
    }
  }

  async function openDownloaded(saved: DownloadedTestBuild, runInstaller: boolean) {
    openError = null;
    try {
      await api.testBuildsOpen(saved.path, runInstaller);
    } catch (e) {
      if (!alive) return;
      openError = t("settings.testBuilds.openError", { error: errorText(e) });
    }
  }

  async function openReleasePage() {
    openError = null;
    try {
      await api.testBuildsOpenRelease();
    } catch (e) {
      if (!alive) return;
      openError = t("settings.testBuilds.openError", { error: errorText(e) });
    }
  }

  onMount(() => {
    const opener = document.activeElement;
    closeButton?.focus();
    void load();
    return () => {
      if (opener instanceof HTMLElement) opener.focus();
    };
  });

  onDestroy(() => {
    alive = false;
  });

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    } else if (e.key === "Tab" && dialog) {
      const items = [
        ...dialog.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled), a[href], [tabindex='0']"),
      ];
      const first = items[0];
      const last = items[items.length - 1];
      const active = document.activeElement;
      if (!items.length || !dialog.contains(active)) {
        e.preventDefault();
        first?.focus();
      } else if (e.shiftKey && active === first) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && active === last) {
        e.preventDefault();
        first?.focus();
      }
    }
  }
</script>

<svelte:window onkeydown={keydown} />

{#snippet buildCard(build: TestBuildEntry, isMatched: boolean)}
  {@const env = list!}
  {@const assets = visibleAssets(build, env)}
  {@const best = recommendedAsset(build, env)}
  {@const matchedIds = matchingUsbIds(build, connected)}
  <article class="build-card" class:matched={isMatched}>
    <div class="row wrap build-head">
      <code class="branch">{build.branch}</code>
      {#if isMatched}
        <Status kind="ok" label={t("settings.testBuilds.matchedBadge")} chip />
      {/if}
      <span class="muted small">{t("settings.testBuilds.meta", { commit: build.commit.slice(0, 7), date: formatBuildDate(build.built_at) })}</span>
    </div>

    {#if build.issues.length > 0 || build.usb_ids.length > 0}
      <div class="row wrap tags">
        {#each build.issues as issue (issue)}
          <span class="tag">#{issue}</span>
        {/each}
        {#each build.usb_ids as usbId (usbId)}
          <code class="tag" class:tag-match={matchedIds.includes(usbId)}>{usbId}</code>
        {/each}
      </div>
    {/if}

    {#if assets.length === 0}
      <p class="muted small">{t("settings.testBuilds.noAssets")}</p>
    {:else}
      <div class="assets col">
        {#each assets as asset (asset.name)}
          {@const key = assetKey(build.branch, asset)}
          {@const isDownloading = Boolean(downloading[key])}
          {@const saved = downloaded[key]}
          {@const err = downloadErrors[key]}
          {@const isBest = best?.name === asset.name}
          <div class="asset-row">
            <div class="col tight grow">
              <div class="row wrap asset-title">
                <strong>{t(assetKindLabelKey(asset.kind))}</strong>
                {#if isBest && assets.length > 1}
                  <span class="chip small-chip">{t("settings.testBuilds.recommended")}</span>
                {/if}
                <span class="muted small">{formatBytes(asset.size)}</span>
              </div>
              <code class="small muted filename">{asset.name}</code>
              {#if saved}
                <div class="verified small">
                  <Status kind="ok" label={t("settings.testBuilds.verified")} chip />
                  <span>{t("settings.testBuilds.savedFile", { filename: saved.filename, hash: saved.sha256.slice(0, 12) })}</span>
                </div>
              {/if}
              {#if err}
                <span class="small error-text" role="alert">{t("settings.testBuilds.downloadError", { error: err })}</span>
              {/if}
            </div>
            <div class="row wrap asset-actions">
              {#if saved}
                <button type="button" class="tiny" onclick={() => openDownloaded(saved, false)}>
                  {t("settings.testBuilds.openFolder")}
                </button>
                {#if env.os === "windows" && asset.kind === "windows-nsis"}
                  <button type="button" class="tiny primary" onclick={() => openDownloaded(saved, true)}>
                    {t("settings.testBuilds.runInstaller")}
                  </button>
                {/if}
              {:else}
                <button
                  type="button"
                  class="tiny"
                  class:primary={isBest}
                  disabled={isDownloading}
                  onclick={() => download(build, asset)}
                >
                  {isDownloading ? t("settings.testBuilds.downloading") : t("settings.testBuilds.download")}
                </button>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </article>
{/snippet}

<!-- The backdrop closes it with a click; the keyboard has Esc and the Close button. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="try-test-build-title" bind:this={dialog}>
    <div class="row head">
      <h2 id="try-test-build-title" class="grow">{t("settings.testBuilds.title")}</h2>
      <button type="button" bind:this={closeButton} onclick={onclose}>{t("dialogs.close")}</button>
    </div>

    <div class="notice warn" role="note">{t("settings.testBuilds.warning")}</div>

    {#if list?.store_packaged}
      <div class="notice info">{t("settings.testBuilds.storeNote")}</div>
    {:else if list?.flatpak}
      <div class="notice info">{t("settings.testBuilds.flatpakNote")}</div>
    {/if}

    {#if openError}
      <div class="notice error" role="alert">{openError}</div>
    {/if}

    <label class="col tight">
      <span class="small muted">{t("settings.testBuilds.searchLabel")}</span>
      <input
        type="search"
        bind:value={query}
        placeholder={t("settings.testBuilds.searchPlaceholder")}
        autocomplete="off"
        spellcheck="false"
      />
    </label>

    <!-- Focusable so the keyboard can scroll it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="body col" role="region" aria-label={t("settings.testBuilds.title")} tabindex="0">
      {#if loading}
        <p class="muted small">{t("settings.testBuilds.loading")}</p>
      {:else if loadError}
        <div class="notice error col" role="alert">
          <span>{t("settings.testBuilds.loadError", { error: loadError })}</span>
          <div class="row wrap">
            <button type="button" class="tiny" onclick={load}>{t("settings.testBuilds.retry")}</button>
          </div>
        </div>
      {:else if !list || list.builds.length === 0}
        <p class="muted small">{t("settings.testBuilds.empty")}</p>
      {:else if filtered.length === 0}
        <p class="muted small">{t("settings.testBuilds.noMatch")}</p>
      {:else}
        {#if matched.length > 0}
          <section class="col group">
            <h3>{t("settings.testBuilds.matchedSection")}</h3>
            {#each matched as build (build.branch)}
              {@render buildCard(build, true)}
            {/each}
          </section>
        {/if}
        {#if others.length > 0}
          <section class="col group">
            {#if matched.length > 0}
              <h3>{t("settings.testBuilds.otherSection")}</h3>
            {/if}
            {#each others as build (build.branch)}
              {@render buildCard(build, false)}
            {/each}
          </section>
        {/if}
      {/if}
    </div>

    <div class="row wrap foot">
      <button type="button" class="tiny" disabled={loading} onclick={load}>{t("settings.testBuilds.refresh")}</button>
      <button type="button" class="tiny" onclick={openReleasePage}>{t("settings.testBuilds.openReleasePage")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--scrim);
    backdrop-filter: blur(4px);
  }

  .dialog {
    display: flex;
    flex-direction: column;
    gap: 12px;
    width: min(740px, 100%);
    max-height: min(86vh, 100%);
    min-height: 0;
    padding: 22px;
    border-radius: var(--radius);
    background: var(--panel);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-modal);
  }

  .head {
    flex: none;
    align-items: center;
    padding-bottom: 10px;
    border-bottom: 1px solid var(--line);
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    gap: 14px;
    padding-right: 4px;
    border-radius: var(--radius-sm);
  }

  .body:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .foot {
    flex: none;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }

  .group {
    gap: 10px;
  }

  .group h3 {
    font-size: 13px;
    color: var(--muted);
  }

  .build-card {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 14px;
    border-radius: var(--radius-sm);
    background: var(--panel-2);
    border: 1px solid var(--line);
  }

  .build-card.matched {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px rgb(var(--accent-rgb) / 0.25);
  }

  .build-head {
    gap: 8px;
    align-items: center;
  }

  .branch {
    font-weight: 600;
    color: var(--text);
  }

  .tags {
    gap: 6px;
  }

  .tag {
    font-size: 12px;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--panel-3);
    border: 1px solid var(--line);
    color: var(--muted);
  }

  .tag-match {
    border-color: var(--ok);
    color: var(--ok);
  }

  .assets {
    gap: 8px;
  }

  .asset-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 10px 14px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .asset-title {
    gap: 8px;
    align-items: center;
  }

  .filename {
    overflow-wrap: anywhere;
  }

  .asset-actions {
    gap: 6px;
  }

  .verified {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin-top: 2px;
  }

  .small-chip {
    font-size: 11px;
  }

  .tight {
    gap: 3px;
  }

  .error-text {
    color: var(--bad);
  }
</style>
