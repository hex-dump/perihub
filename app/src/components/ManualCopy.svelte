<script lang="ts">
  import { onMount } from "svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    /** What could not be copied. */
    text: string;
  }

  let { text }: Props = $props();
  let box = $state<HTMLTextAreaElement | undefined>();

  // Selected from the start: Ctrl+C is all that is left to do.
  onMount(() => box?.select());
</script>

<div class="col manual">
  <span class="small">{t("settings.testReport.manual")}</span>
  <textarea bind:this={box} readonly rows="8" value={text} onfocus={(e) => e.currentTarget.select()} aria-label={t("settings.testReport.manualLabel")}></textarea>
</div>

<style>
  .manual {
    flex: 1 0 100%;
    gap: 6px;
  }

  textarea {
    width: 100%;
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: 12px;
    resize: vertical;
  }
</style>
