<script lang="ts">
  import { onMount } from "svelte";
  import { api, type KeyboardInfo, type KeyboardLighting as LightingState } from "../lib/api";
  import type { KeyCap } from "../lib/keys";
  import KeyboardLighting from "./KeyboardLighting.svelte";
  import KeyboardKeys from "./KeyboardKeys.svelte";
  import KeyboardLayout from "../components/KeyboardLayout.svelte";
  import LitKeyboard from "../components/LitKeyboard.svelte";
  import Status from "../components/Status.svelte";
  import { APEX_3_TKL, keyboardSize } from "../lib/keyboardLayout.svelte";
  import { detectSize, formFactorLabel } from "../lib/keyboardFormFactor";
  import { ZONES } from "../lib/effects";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    info: KeyboardInfo | null;
    error: string | null;
    /** A keyboard PeriHub recognizes but does not support yet, such as the Apex 3. */
    unsupported: string | null;
    initialTab?: string;
  }

  let { info, error, unsupported, initialTab: _initialTab }: Props = $props();

  /** The Apex 3 TKL reports no key list: its size comes from its name, unless the user set another. */
  const detectedSize = $derived(detectSize(info?.name ?? "SteelSeries Apex 3 TKL"));
  const size = $derived(keyboardSize(APEX_3_TKL, detectedSize).size);

  /** Live lighting state reflected on the unified keyboard deck. */
  let liveLighting = $state<LightingState>({ type: "static", colors: Array(ZONES).fill("#ff5200") });
  let liveBrightness = $state(16);
  let selectedZone = $state<number>(0);
  let selectedKey = $state<number | null>(null);

  /** Key state callbacks populated by KeyboardKeys when the keyboard is connected. */
  let keyHelpers = $state<{
    keyClass: (cap: KeyCap) => string;
    keySub: (cap: KeyCap) => string;
    keyRemappable: (cap: KeyCap) => boolean;
    busy: boolean;
  }>({
    keyClass: () => "",
    keySub: () => "",
    keyRemappable: () => true,
    busy: false,
  });

  onMount(async () => {
    try {
      const cfg = await api.keyboardConfig();
      liveLighting = cfg.lighting;
      liveBrightness = cfg.brightness;
    } catch {
      /* keep default preview */
    }
  });
</script>

<header class="page-head device-head">
  <div class="col tight grow">
    <h1>SteelSeries Apex 3 TKL</h1>
    <span class="muted small">
      {#if info}{t("devices.keyboard.connectedSub", { zones: ZONES })}{:else}{t("devices.keyboard.offlineSub")}{/if}
    </span>
    <KeyboardLayout deviceKey={APEX_3_TKL} size={detectedSize} variant="apex3tkl" />
  </div>
  <div class="telemetry" aria-label={t("devices.keyboard.state")}>
    <div class="metric">
      <span class="metric-label">{t("devices.keyboard.status")}</span>
      {#if info}
        <Status kind="ok" label={t("devices.keyboard.connected")} />
      {:else}
        <strong class="metric-val muted">{t("devices.keyboard.offline")}</strong>
      {/if}
    </div>
    <span class="metric-sep" aria-hidden="true"></span>
    <div class="metric">
      <span class="metric-label">{t("devices.keyboard.size")}</span>
      <strong class="metric-val">{formFactorLabel(size)} · {ZONES} RGB</strong>
    </div>
    {#if info}
      <span class="metric-sep" aria-hidden="true"></span>
      <div class="metric">
        <span class="metric-label">{t("devices.common.firmware")}</span>
        <strong class="metric-val">{info.firmware}</strong>
      </div>
    {/if}
  </div>
</header>

{#if error && !info}
  <div class="notice error" role="alert">{error}</div>
{/if}
{#if unsupported && !info}
  <div class="notice info">
    <b>{t("devices.keyboard.unsupportedLead", { name: unsupported })}</b> {t("devices.keyboard.unsupportedBody")}
  </div>
{/if}

<div class="deck-section">
  <LitKeyboard
    detected={detectedSize}
    lighting={liveLighting}
    brightness={liveBrightness}
    selectedZone={liveLighting.type === "static" || liveLighting.type === "breathing" ? selectedZone : null}
    selectedKey={selectedKey}
    keyClass={keyHelpers.keyClass}
    keySub={keyHelpers.keySub}
    keyRemappable={keyHelpers.keyRemappable}
    disabled={keyHelpers.busy}
    onselectkey={(usage, zone) => {
      selectedZone = zone;
      if (info && keyHelpers.keyRemappable({ usage, x: 0, y: 0, w: 1, h: 1 })) {
        selectedKey = usage;
      }
    }}
  />
  <p class="small muted deck-hint">
    {t("devices.keyboard.hint", { zone: selectedZone + 1 })}
  </p>
</div>

<div class="workspace">
  <div class="pane">
    <h2 class="pane-title">{t("devices.keyboard.lighting")}</h2>
    <KeyboardLighting
      connected={!!info}
      bind:selectedZone
      pausePoll={keyHelpers.busy}
      onpreview={(l, b) => {
        liveLighting = l;
        liveBrightness = b;
      }}
    />
  </div>

  <div class="pane">
    <h2 class="pane-title">{t("devices.keyboard.keysAndMacros")}</h2>
    {#if info}
      <KeyboardKeys
        bind:selected={selectedKey}
        onhelpers={(h) => (keyHelpers = h)}
      />
    {:else}
      <div class="notice info">{t("devices.keyboard.connectToEdit")}</div>
    {/if}
  </div>
</div>

<style>
  .device-head {
    padding-bottom: 16px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 18px;
    align-items: flex-end;
    flex-wrap: wrap;
  }

  .tight {
    gap: 4px;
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
    font-size: 14px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1.15;
    color: var(--text);
  }

  .metric-sep {
    width: 1px;
    height: 24px;
    background: var(--line);
  }

  .deck-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 20px;
  }

  .deck-hint {
    text-align: center;
  }

  .workspace {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(380px, 100%), 1fr));
    gap: 24px 32px;
    align-items: start;
  }

  .pane {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pane-title {
    padding-bottom: 10px;
    border-bottom: 1px solid var(--line);
  }

  .notice {
    margin-bottom: 14px;
  }
</style>
