<script lang="ts" module>
  import type { IconName } from "./Icon.svelte";
  export interface RailItem {
    id: string;
    label: string;
    icon: IconName;
    /** Something new waits in this section: a dot, and what it is for screen readers. */
    news?: string;
  }
</script>

<script lang="ts">
  // The sections of a page, beside what the chosen one shows. In a narrow window they go above it.
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  interface Props {
    label: string;
    items: RailItem[];
    /** The id of the section on screen. */
    at: string;
    onpick: (id: string) => void;
    children: Snippet;
  }

  let { label, items, at, onpick, children }: Props = $props();
</script>

<div class="sections">
  <nav class="rail" aria-label={label}>
    {#each items as s (s.id)}
      <button class:active={at === s.id} aria-current={at === s.id ? "true" : undefined} onclick={() => onpick(s.id)}>
        <Icon name={s.icon} size={22} />{s.label}{#if s.news}<span class="news" title={s.news}><span class="sr-only">{s.news}</span></span>{/if}
      </button>
    {/each}
  </nav>
  <div class="grow">{@render children()}</div>
</div>

<style>
  .sections { display: flex; gap: 28px; padding: 8px 0 16px; flex: 1 0 auto; }
  .sections > .grow { min-width: 0; }

  .rail { display: flex; flex-direction: column; gap: 6px; flex: none; width: 96px; }
  .news { width: 8px; height: 8px; border-radius: 50%; background: var(--accent); }

  .rail button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 11px 4px;
    font-size: 12px;
    line-height: 1.25;
    text-align: center;
    color: var(--muted);
    background: transparent;
    border-color: transparent;
    border-radius: 10px;
    overflow-wrap: anywhere;
  }
  .rail button:hover:not(:disabled) { color: var(--text); background: var(--panel-2); }
  .rail button.active { color: var(--accent-2); background: var(--selection); }

  @media (max-width: 1300px) { .sections { gap: 18px; } .rail { width: 88px; } }
  /* In a narrow window the sections go above, and the content keeps the width. */
  @media (max-width: 1100px) {
    .sections { flex-direction: column; padding-top: 0; }
    .rail { flex-flow: row wrap; width: auto; }
    .rail button { flex-direction: row; gap: 8px; padding: 7px 14px; overflow-wrap: normal; }
  }
</style>
