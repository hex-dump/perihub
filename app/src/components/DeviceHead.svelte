<script lang="ts">
  // The top of a device's page, the same as on the pages of supported devices: the name (with the state as a chip),
  // a line under it, and on the right what the device reports now.
  import { t } from "../lib/i18n/index.svelte";
  import Status from "./Status.svelte";
  import type { StatusKind } from "../lib/status";

  interface Props {
    title: string;
    sub?: string;
    status?: { kind: StatusKind; label: string } | null;
    metrics?: { label: string; value: string; title?: string; tone?: "accent" | "warn" }[];
  }

  let { title, sub, status = null, metrics = [] }: Props = $props();
</script>

<header class="page-head device-head">
  <div class="col tight grow">
    <div class="row title">
      <h1>{title}</h1>
      {#if status}<Status kind={status.kind} label={status.label} chip />{/if}
    </div>
    {#if sub}<span class="muted small">{sub}</span>{/if}
  </div>
  {#if metrics.length > 0}
    <div class="telemetry" role="group" aria-label={t("shell.deviceHead.reports")}>
      {#each metrics as m, i (m.label)}
        {#if i > 0}<span class="metric-sep" aria-hidden="true"></span>{/if}
        <div class="metric" title={m.title}>
          <span class="metric-label">{m.label}</span>
          <strong class="metric-val" class:live={m.tone === "accent"} class:low={m.tone === "warn"}>{m.value}</strong>
        </div>
      {/each}
    </div>
  {/if}
</header>

<style>
  header {
    align-items: flex-start;
  }

  .device-head {
    padding-bottom: 16px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 18px;
    flex-wrap: wrap;
  }

  .tight {
    gap: 4px;
  }

  .title {
    gap: 12px;
    flex-wrap: wrap;
  }

  .telemetry {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 14px;
    border-radius: var(--radius-sm);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .metric {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .metric-label {
    font-size: 11px;
    color: var(--faint);
  }

  .metric-val {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-size: 15px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1.15;
    color: var(--text);
  }

  .metric-val.live {
    color: var(--accent);
  }

  .metric-val.low {
    color: var(--warn);
  }

  .metric-sep {
    width: 1px;
    height: 24px;
    background: var(--line);
  }
</style>
