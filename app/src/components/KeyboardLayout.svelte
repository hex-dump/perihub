<script lang="ts">
  // A keyboard's layout as PeriHub draws and names its keys, where it was detected, and the user's own
  // choice when detection is wrong (kept for this keyboard): shape, legends and size.
  import { onMount } from "svelte";
  import { keyboardCaps, type Variant } from "../lib/keyboardGeometry";
  import { FORM_FACTORS, formFactorLabel, type DetectedSize } from "../lib/keyboardFormFactor";
  import { t } from "../lib/i18n/index.svelte";
  import {
    LEGEND_SETS, PHYSICALS, keyboardLayout, keyboardSize, layoutName, layoutSources, layoutStatus, layouts, legendsName,
    loadSystemLayout, physicalName, setLayoutChoice, sizeSource, type DeviceLayout, type LayoutChoice,
  } from "../lib/keyboardLayout.svelte";

  interface Props {
    /** "vvvv:pppp": the choice is kept under it. */
    deviceKey: string;
    /** What the keyboard said about its layout, if its protocol has a read for it. */
    device?: DeviceLayout | null;
    /** The size detected for the keyboard. */
    size: DetectedSize;
    /** The keyboard has a drawing of its own. */
    variant?: Variant;
  }

  let { deviceKey, device = null, size: detectedSize, variant }: Props = $props();

  // The user may have switched layouts since the last keyboard page.
  onMount(() => void loadSystemLayout(true));

  const layout = $derived(keyboardLayout(deviceKey, device));
  const detected = $derived(keyboardLayout(null, device));
  const size = $derived(keyboardSize(deviceKey, detectedSize));
  const guess = $derived(size.from === "guess");
  // Open until the size is chosen, when the keyboard does not say it.
  let toggled = $state<boolean | null>(null);
  const editing = $derived(toggled ?? guess);
  const choice = $derived<LayoutChoice>(layouts.choices[deviceKey] ?? {});
  const count = $derived(keyboardCaps(size.size, layout.physical, variant).length);

  function pick(part: keyof LayoutChoice, value: string) {
    setLayoutChoice(deviceKey, { ...choice, [part]: value || undefined });
  }
</script>

<div class="col layout">
  <div class="row small muted">
    <span class="grow">
      {t("devices.layoutBar.layout")} <b class="name">{layoutName(layout)}</b>{#if !guess}, <b class="name">{formFactorLabel(size.size)}</b>{t("devices.layoutBar.keys", { count })}{/if}, {layoutStatus(layout)}
    </span>
    <button type="button" class="ghost tiny" aria-expanded={editing} onclick={() => (toggled = !editing)}>{editing ? t("devices.layoutBar.done") : t("devices.layoutBar.change")}</button>
  </div>
  {#if editing}
    <div class="row small wrap">
      <span class="row" role="group" aria-label={t("devices.layoutBar.size")}>
        {t("devices.layoutBar.size")}
        <span class="segmented">
          {#each FORM_FACTORS as f (f)}
            {@const on = !guess && size.size === f}
            <button type="button" class:active={on} aria-pressed={on} title={t("devices.layoutBar.keys", { count: keyboardCaps(f, layout.physical, variant).length }).replace(/^\P{N}+/u, "")}
              onclick={() => { toggled = true; pick("size", detectedSize.from !== "guess" && f === detectedSize.size ? "" : f); }}>{formFactorLabel(f)}</button>
          {/each}
        </span>
      </span>
      <label class="row">
        {t("devices.layoutBar.shape")}
        <select value={choice.physical ?? ""} onchange={(e) => pick("physical", (e.target as HTMLSelectElement).value)}>
          <option value="">{t("devices.layoutBar.detected", { name: physicalName(detected.physical) })}</option>
          {#each PHYSICALS as p (p.id)}<option value={p.id}>{p.label}</option>{/each}
        </select>
      </label>
      <label class="row">
        {t("devices.layoutBar.legends")}
        <select value={choice.legends ?? ""} onchange={(e) => pick("legends", (e.target as HTMLSelectElement).value)}>
          <option value="">{t("devices.layoutBar.detected", { name: legendsName(detected.legends) })}</option>
          {#each LEGEND_SETS as l (l.id)}<option value={l.id}>{l.label}</option>{/each}
        </select>
      </label>
    </div>
    <p class="muted small">{layoutSources(layout, device)} {guess ? sizeSource(size) : t("devices.layoutBar.sizeFrom", { size: formFactorLabel(size.size), source: sizeSource(size) })}</p>
  {/if}
</div>

<style>
  .layout {
    gap: var(--space-1);
  }

  .name {
    color: var(--text);
    font-weight: 600;
  }

  .wrap {
    flex-wrap: wrap;
    gap: var(--space-2) var(--space-4);
  }
</style>
