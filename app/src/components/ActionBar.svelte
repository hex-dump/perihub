<script lang="ts">
  // The bar at the bottom of a page that changes a device: the buttons that discard and save, as on the pages of
  // supported devices. It wraps, and what it holds can have a short line with an explanation behind it.
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();

  function reserveSpace(bar: HTMLElement) {
    const main = bar.closest("main");
    if (!main) return;
    const measure = () => main.style.setProperty("--action-space", (bar.offsetHeight + 12) + "px");
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(measure);
    observer?.observe(bar);
    measure();
    // A sticky footer can cover controls that the browser considers visible.
    function reveal(event: FocusEvent) {
      const field = event.target;
      if (!(field instanceof HTMLElement) || bar.contains(field)) return;
      const overlap = field.getBoundingClientRect().bottom + 8 - bar.getBoundingClientRect().top;
      if (overlap > 0) main?.scrollBy?.({ top: overlap, behavior: "instant" });
    }
    main.addEventListener("focusin", reveal);
    return { destroy() {
      observer?.disconnect();
      main.removeEventListener("focusin", reveal);
      main.style.removeProperty("--action-space");
    } };
  }
</script>

<footer use:reserveSpace class="row action-bar">{@render children()}</footer>

<style>
  .action-bar {
    position: sticky;
    bottom: 0;
    margin-top: auto;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: 10px;
    padding: 14px 0;
    background: var(--bg);
    border-top: 1px solid var(--line);
    box-shadow: 0 var(--pad-y) var(--bg);
  }
</style>
