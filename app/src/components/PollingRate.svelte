<script lang="ts">
  import { t } from "../lib/i18n/index.svelte";
  import type { MouseInfo, ProfileSettings } from "../lib/api";
  import { isFormat10 } from "../lib/dpi";
  import { reportRateLabel } from "../lib/keys";
  import Term from "./Term.svelte";

  interface Props {
    info: MouseInfo;
    settings: ProfileSettings;
    /** Polling interval already saved in this profile, kept selectable even if 0x8060 omits it (issue #363). */
    savedRateMs?: number | null;
  }
  let { info, settings = $bindable(), savedRateMs = null }: Props = $props();

  const rateOptions = $derived.by(() => {
    if (!info.report_rates_ms.length) return [];
    const rates = new Set(info.report_rates_ms);
    if (info.receiver && info.product_id === 0x4074 && rates.size === 1 && rates.has(8) && savedRateMs === 1) rates.add(1);
    return [...rates].sort((a, b) => a - b);
  });
</script>

<h2><Term term="polling">{t("mouse.perf.pollingRate")}</Term></h2>
{#if typeof info.bluetooth === "number"}
  <div class="notice info" data-testid="polling-bluetooth">{t("mouse.perf.pollingBluetooth")}</div>
{/if}
{#if isFormat10(info)}
  <p class="muted small" data-testid="polling-both">{t("mouse.perf.pollingBoth")}</p>
{/if}
{#if rateOptions.length > 0}
  <div class="segmented">
    {#each rateOptions as ms (ms)}
      <button class:active={settings.report_rate_ms === ms} onclick={() => (settings.report_rate_ms = ms)}>{reportRateLabel(ms)}</button>
    {/each}
  </div>
{:else}
  <div class="notice info">
    {t("mouse.perf.pollingFixed")}
    {#if settings.report_rate_hz}{t("mouse.perf.pollingUses", { hz: settings.report_rate_hz })}{/if}
  </div>
{/if}

<style>
  .segmented { align-self: stretch; font-variant-numeric: tabular-nums; }
  .segmented button { flex: 1; padding-inline: 4px; }
</style>
