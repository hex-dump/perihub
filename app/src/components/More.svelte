<script lang="ts">
  // A long explanation that most people do not need, closed under one word.
  import type { Snippet } from "svelte";
  import { t } from "../lib/i18n/index.svelte";

  let { label, children }: { label?: string; children: Snippet } = $props();
</script>

<details class="small">
  <summary>{label ?? t("dialogs.notice.details")}</summary>
  <div class="body muted">{@render children()}</div>
</details>

<style>
  summary { width: fit-content; cursor: pointer; color: var(--muted); }
  summary:hover, details[open] > summary { color: var(--text); }
  .body { display: flex; flex-direction: column; align-items: flex-start; gap: var(--space-2); max-width: 78ch; padding-top: var(--space-2); }
</style>
