<script lang="ts">
  // A notice in one short line. The why and the how open with a click.
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let { title, hint, bad = true, children }: { title: string; hint?: string; bad?: boolean; children: Snippet } = $props();
</script>

<details class:bad>
  <summary><i></i><b>{title}</b>{#if hint}<span>{hint}</span>{/if}<Icon name="down" size={14} /></summary>
  <p>{@render children()}</p>
</details>

<style>
  details { width: fit-content; max-width: 100%; box-sizing: border-box; margin-bottom: 14px; font-size: 13px; color: var(--muted); background: var(--panel); border: 1px solid var(--line); border-radius: 10px; }
  summary { display: flex; align-items: center; gap: 8px; padding: 7px 12px; cursor: pointer; list-style: none; }
  summary::-webkit-details-marker { display: none; }
  b { font-weight: 600; color: var(--text); }
  i { flex: none; width: 7px; height: 7px; border-radius: 50%; background: var(--muted); }
  .bad i { background: var(--bad); }
  summary :global(svg) { flex: none; }
  details[open] summary :global(svg) { rotate: 180deg; }
  p { max-width: 64ch; margin: 0; padding: 0 12px 10px 27px; line-height: 1.5; }
</style>
