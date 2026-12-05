<script lang="ts">
  // The bar at the bottom of a page that changes a device: the buttons that discard and save, as on the pages of
  // supported devices. It wraps, and what it holds can have a short line with an explanation behind it.
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<footer class="action-bar">{@render children()}</footer>

<style>
  .action-bar {
    position: sticky;
    bottom: 0;
    margin-top: auto;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    padding: 12px 16px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow-bar);
  }
</style>
