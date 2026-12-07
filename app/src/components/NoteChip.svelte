<script lang="ts">
  // A short line that says what is different about a setting (an icon and a few words), with the whole explanation
  // one click away: the same text a box used to show, kept in the page and revealed by the "Why?" button. Place it
  // in a row that wraps (a section's heading, a button bar): the explanation takes the row's full width below.
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import Status from "./Status.svelte";
  import type { StatusKind } from "../lib/status";

  interface Props {
    /** The short line. */
    note: string;
    kind?: StatusKind;
    /** The button's word next to the line. */
    label?: string;
    open?: boolean;
    /** The whole explanation. */
    children: Snippet;
  }

  let { note, kind = "experimental", label = t("shell.note.why"), open = $bindable(false), children }: Props = $props();
  const id = $props.id();
</script>

<div class="note">
  <button type="button" class="note-chip" aria-expanded={open} aria-controls="{id}-why" onclick={() => (open = !open)}>
    <Status {kind} label={note} />
    <span class="why">{label}</span>
  </button>
  <div id="{id}-why" class="note-body" hidden={!open}>{@render children()}</div>
</div>

<style>
  /* The chip and the explanation are items of the row that holds the component. */
  .note {
    display: contents;
  }

  .note-chip {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 2px 10px 2px 8px;
    border-radius: 14px;
    background: var(--panel-2);
    border-color: var(--line-strong);
    font-size: 12px;
    font-weight: 500;
    color: var(--muted);
    text-align: left;
    line-height: 1.35;
  }

  .note-chip :global(.status) {
    white-space: normal;
    color: var(--text);
  }

  .why {
    flex: none;
    color: var(--accent-2);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .note-body {
    flex: 1 0 100%;
    max-height: 45vh;
    overflow: auto;
    padding: 10px 14px;
    border: 1px solid var(--line);
    border-left: 3px solid var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--panel-2);
    color: var(--muted);
    font-size: 13px;
    line-height: 1.5;
  }

  .note-body[hidden] {
    display: none;
  }

  .note-body :global(b),
  .note-body :global(strong) {
    color: var(--text);
  }
</style>
