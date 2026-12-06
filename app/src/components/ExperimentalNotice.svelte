<script lang="ts">
  // The one notice at the top of the page of a device that is experimental or read-only: what that means in a
  // line, the way to send a test report, and the whole explanation behind "Details". The state itself is the
  // chip in the page's heading; this is not a warning box.
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    /** The state, in bold: "Experimental:", "Read-only:". */
    lead: string;
    /** The rest of the line. */
    summary: string;
    /** The test report buttons. */
    actions?: Snippet;
    open?: boolean;
    /** The whole explanation. */
    children: Snippet;
  }

  let { lead, summary, actions, open = $bindable(false), children }: Props = $props();
  const id = $props.id();
</script>

<div class="exp-notice">
  <div class="exp-row">
    <p class="exp-summary"><b>{lead}</b> {summary}</p>
    <div class="exp-actions">
      {@render actions?.()}
      <button type="button" class="ghost details" aria-expanded={open} aria-controls="{id}-details" onclick={() => (open = !open)}>
        {t("dialogs.notice.details")}
        <svg viewBox="0 0 16 16" width="12" height="12" fill="none" stroke="currentColor" stroke-width="1.8"
          stroke-linecap="round" stroke-linejoin="round" aria-hidden="true" class:flip={open}><path d="m3.5 6 4.5 4.5L12.5 6" /></svg>
      </button>
    </div>
  </div>
  <div id="{id}-details" class="exp-details" hidden={!open}>{@render children()}</div>
</div>

<style>
  .exp-notice {
    margin-bottom: var(--space-5);
    padding: 10px 14px;
    border: 1px solid var(--line);
    border-left: 3px solid var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--panel);
  }

  .exp-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 16px;
  }

  .exp-summary {
    flex: 1 1 280px;
    color: var(--text);
  }

  .exp-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .details {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 10px;
    font-size: 13px;
  }

  .details svg {
    transition: transform 0.12s;
  }

  .details svg.flip {
    transform: rotate(180deg);
  }

  @media (prefers-reduced-motion: reduce) {
    .details svg {
      transition: none;
    }
  }

  .exp-details {
    margin-top: 10px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: 14px;
    line-height: 1.5;
  }

  .exp-details[hidden] {
    display: none;
  }

  .exp-details :global(b),
  .exp-details :global(strong) {
    color: var(--text);
  }

  .exp-details :global(p) {
    margin-top: 8px;
  }
</style>
