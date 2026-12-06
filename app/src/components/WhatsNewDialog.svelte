<script lang="ts">
  // The release notes of one version: its summary and the title of each entry, with a link to the full
  // notes. Esc or Close closes it and focus goes back to what opened it.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import type { MessageKey } from "../lib/i18n/index.svelte";
  import { api, errorText } from "../lib/api";
  import type { ReleaseNotes } from "../lib/changelog";

  interface Props {
    notes: ReleaseNotes;
    onclose: () => void;
  }

  let { notes, onclose }: Props = $props();

  /** The headings of the release notes on GitHub (tools/release.py). */
  const HEADINGS: Record<string, { label: MessageKey | null; tone: string }> = {
    "New devices": { label: "dialogs.whatsNew.heading.newDevices", tone: "accent" },
    Added: { label: "dialogs.whatsNew.heading.added", tone: "ok" },
    Performance: { label: "dialogs.whatsNew.heading.performance", tone: "ok" },
    Changed: { label: "dialogs.whatsNew.heading.changed", tone: "neutral" },
    Fixed: { label: "dialogs.whatsNew.heading.fixed", tone: "warn" },
    Security: { label: "dialogs.whatsNew.heading.security", tone: "bad" },
    Removed: { label: "dialogs.whatsNew.heading.removed", tone: "neutral" },
    "Known limitations": { label: "dialogs.whatsNew.heading.limitations", tone: "warn" },
  };

  const url = $derived(`https://github.com/hex-dump/perihub/releases/tag/v${notes.version}`);
  let dialog: HTMLDivElement | undefined = $state();
  let closeButton: HTMLButtonElement | undefined = $state();
  let error = $state<string | null>(null);

  onMount(() => {
    const opener = document.activeElement;
    closeButton?.focus();
    return () => {
      if (opener instanceof HTMLElement) opener.focus();
    };
  });

  function openNotes(e: Event) {
    e.preventDefault();
    error = null;
    api.openReleaseNotes(notes.version).catch((err) => (error = errorText(err)));
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape") {
      e.preventDefault();
      onclose();
    } else if (e.key === "Tab" && dialog) {
      // Keep Tab inside the dialog while it is open.
      const items = [...dialog.querySelectorAll<HTMLElement>("button, a[href], [tabindex='0']")];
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

<!-- The backdrop closes it with a click; the keyboard has Esc and the Close button. -->
<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="whats-new-title" bind:this={dialog}>
    <div class="row head">
      <div class="col head-title grow">
        <div class="row title-row">
          <h2 id="whats-new-title">{t("dialogs.whatsNew.title", { version: notes.version })}</h2>
          <span class="ver-badge">v{notes.version}</span>
        </div>
        <span class="muted small">{t("dialogs.whatsNew.released", { date: notes.date })}</span>
      </div>
      <button bind:this={closeButton} onclick={onclose}>{t("dialogs.close")}</button>
    </div>

    <!-- Focusable so the keyboard can scroll it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="body col" role="region" aria-label={t("dialogs.whatsNew.region")} tabindex="0">
      {#if notes.summary}
        <p class="summary">{notes.summary}</p>
      {/if}
      <div class="sections">
        {#each notes.sections as section (section.name)}
          {#if section.titles.length}
            {@const meta = HEADINGS[section.name] ?? { label: null, tone: "neutral" }}
            <section class="section-card" data-tone={meta.tone}>
              <div class="section-head">
                <h3>{meta.label ? t(meta.label) : section.name}</h3>
                <span class="count">{section.titles.length}</span>
              </div>
              <ul>
                {#each section.titles as title, i (i)}<li>{title}</li>{/each}
              </ul>
            </section>
          {/if}
        {/each}
      </div>
    </div>

    <div class="row foot">
      <a href={url} onclick={openNotes}>{t("dialogs.whatsNew.full")}</a>
      {#if error}<span class="small" role="alert">{error}</span>{/if}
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
    gap: 14px;
    width: min(700px, 100%);
    max-height: min(84vh, 100%);
    min-height: 0;
    padding: 24px;
    border-radius: var(--radius);
    background: var(--panel);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-modal);
  }

  .head {
    flex: none;
    align-items: flex-start;
    padding-bottom: 14px;
    border-bottom: 1px solid var(--line);
  }

  .head-title {
    gap: 3px;
  }

  .title-row {
    gap: 10px;
    flex-wrap: wrap;
  }

  .ver-badge {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-size: 12px;
    font-weight: 600;
    padding: 2px 8px;
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    color: var(--accent);
    border: 1px solid rgb(var(--accent-rgb) / 0.35);
  }

  .foot {
    flex: none;
    gap: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }

  .body {
    flex: 1 1 auto;
    min-height: 0;
    overflow-y: auto;
    gap: 14px;
    padding-right: 6px;
    border-radius: var(--radius-sm);
  }

  .body:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .summary {
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--panel-2);
    border: 1px solid var(--line);
    border-left: 3px solid var(--accent);
    color: var(--text);
    line-height: 1.5;
  }

  .sections {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .section-card {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--panel-2);
    border: 1px solid var(--line);
    border-left: 3px solid var(--line-strong);
  }

  .section-card[data-tone="accent"] { border-left-color: var(--accent); }
  .section-card[data-tone="ok"] { border-left-color: var(--ok); }
  .section-card[data-tone="warn"] { border-left-color: var(--warn); }
  .section-card[data-tone="bad"] { border-left-color: var(--bad); }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }

  .section-head h3 {
    font-size: 13px;
    color: var(--text);
  }

  .count {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-size: 11px;
    font-weight: 600;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--panel-3);
    color: var(--muted);
  }

  ul {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text);
  }

  li {
    line-height: 1.45;
  }
</style>
