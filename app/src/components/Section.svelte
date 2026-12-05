<script lang="ts">
  // A section of a device page, as on the pages of supported devices: a title with a line under it, and below it
  // what the section reads or changes. What is different about the section (a colour that cannot be read back,
  // a change that is not saved yet) is a short line next to the title, with the whole explanation behind "Why?".
  import type { Snippet } from "svelte";
  import type { StatusKind } from "../lib/status";
  import NoteChip from "./NoteChip.svelte";
  import Status from "./Status.svelte";

  interface Props {
    title: string;
    /** The short line next to the title. */
    note?: string;
    noteKind?: StatusKind;
    /** What sits at the end of the title's line: a range, a state. */
    meta?: string;
    /** The whole explanation of `note`. */
    why?: Snippet;
    children: Snippet;
  }

  let { title, note, noteKind = "experimental", meta, why, children }: Props = $props();
</script>

<section class="dsec">
  <div class="dsec-head">
    <h2>{title}</h2>
    {#if note && why}
      <NoteChip {note} kind={noteKind}>{@render why()}</NoteChip>
    {:else if note}
      <Status kind={noteKind} label={note} chip />
    {/if}
    {#if meta}<span class="muted small meta">{meta}</span>{/if}
  </div>
  {@render children()}
</section>

<style>
  .dsec {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .dsec-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line);
  }

  .meta {
    margin-left: auto;
  }
</style>
