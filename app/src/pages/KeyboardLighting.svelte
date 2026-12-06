<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { Tween } from "svelte/motion";
  import { api, debounce, errorText, type KeyboardLighting, type LightingPreset, type Rgb } from "../lib/api";
  import { ZONES } from "../lib/effects";
  import KeyAccessPermission from "../components/KeyAccessPermission.svelte";
  import { readOnly } from "../lib/readOnly.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";

  interface Props {
    connected: boolean;
    selectedZone?: number;
    pausePoll?: boolean;
    onpreview?: (lighting: KeyboardLighting, brightness: number) => void;
  }

  let { connected, selectedZone = $bindable(0), pausePoll = false, onpreview }: Props = $props();

  type Kind = KeyboardLighting["type"];
  const KINDS: { kind: Kind; label: MessageKey; hint: MessageKey }[] = [
    { kind: "static", label: "devices.lighting.static", hint: "devices.lighting.staticHint" },
    { kind: "gradient", label: "devices.lighting.gradient", hint: "devices.lighting.gradientHint" },
    { kind: "breathing", label: "devices.lighting.breathing", hint: "devices.lighting.breathingHint" },
    { kind: "color_cycle", label: "devices.lighting.colorCycle", hint: "devices.lighting.colorCycleHint" },
    { kind: "wave", label: "devices.lighting.wave", hint: "devices.lighting.waveHint" },
    { kind: "reactive", label: "devices.lighting.reactive", hint: "devices.lighting.reactiveHint" },
    { kind: "hardware_rainbow", label: "devices.lighting.hardwareRainbow", hint: "devices.lighting.hardwareRainbowHint" },
    { kind: "off", label: "devices.lighting.off", hint: "devices.lighting.offHint" },
  ];

  const PRESETS: Rgb[] = ["#ff5200", "#ff0000", "#ffdc00", "#00ff6a", "#00dcff", "#2f5bff", "#8000ff", "#ff00b4", "#ffffff"];

  let loaded = $state(false);
  let kind = $state<Kind>("static");
  let zones = $state<Rgb[]>(Array(ZONES).fill("#ff5200"));
  let from = $state<Rgb>("#ff0000");
  let to = $state<Rgb>("#2f5bff");
  let period = $state(3000);
  let reverse = $state(false);
  let base = $state<Rgb>("#100818");
  let flash = $state<Rgb>("#ff5200");
  let fade = $state(600);
  /** Error shown instead of the generic one while the permission is missing. */
  const NO_KEY_ACCESS = "key presses cannot be read";
  /** Keyboard brightness level, 0–16. */
  let brightness = $state(16);
  /** Slider position: follows `brightness` smoothly and moves freely while dragged. */
  const brightnessShown = new Tween(16, { duration: 200, easing: cubicOut });
  let error = $state<string | null>(null);
  /** When the slider was last moved, so polling does not fight with the user. */
  let brightnessTouched = 0;
  /** Saved lightings, for app profiles. */
  let saved = $state<LightingPreset[]>([]);
  let presetName = $state("");

  const lighting = $derived.by((): KeyboardLighting => {
    switch (kind) {
      case "static": return { type: "static", colors: [...zones] };
      case "gradient": return { type: "gradient", from, to };
      case "breathing": return { type: "breathing", colors: [...zones], period_ms: period };
      case "color_cycle": return { type: "color_cycle", period_ms: period };
      case "wave": return { type: "wave", period_ms: period, reverse };
      case "reactive": return { type: "reactive", base, flash, fade_ms: fade };
      case "hardware_rainbow": return { type: "hardware_rainbow" };
      case "off": return { type: "off" };
    }
  });

  const pushLighting = debounce((l: KeyboardLighting) => {
    api.setLighting(l).then(
      () => (error = null),
      (e) => (error = l.type === "reactive" && errorText(e).includes(NO_KEY_ACCESS) ? null : errorText(e)),
    );
  }, 60);

  const pushBrightness = debounce((level: number) => {
    api.setBrightness(level).then(() => (error = null), (e) => (error = errorText(e)));
  }, 60);

  /** Lighting the keyboard already shows: sending it again would restart the effect (a visible
   * glitch) and undo a lighting set by an app profile. */
  let applied = "";

  $effect(() => {
    const l = lighting;
    const json = JSON.stringify(l);
    if (loaded && json !== applied) {
      applied = json;
      pushLighting(l);
    }
  });

  $effect(() => {
    onpreview?.(lighting, brightness);
  });

  /** Shows a lighting in the editor (which then applies it). */
  function show(l: KeyboardLighting) {
    kind = l.type;
    if (l.type === "static" || l.type === "breathing") zones = [...l.colors];
    if (l.type === "gradient") {
      from = l.from;
      to = l.to;
    }
    if ("period_ms" in l) period = l.period_ms;
    if (l.type === "wave") reverse = l.reverse;
    if (l.type === "reactive") {
      base = l.base;
      flash = l.flash;
      fade = l.fade_ms;
    }
  }

  async function savePreset() {
    try {
      saved = await api.savePreset(presetName, lighting);
      presetName = "";
      error = null;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function deletePreset(name: string) {
    try {
      saved = await api.deletePreset(name);
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(async () => {
    const config = await api.keyboardConfig();
    show(config.lighting);
    applied = JSON.stringify(lighting);
    saved = await api.presets();
    brightness = config.brightness;
    // Brightness can also be changed from the keyboard (SteelSeries + F11/F12): read the actual value.
    if (connected) {
      try {
        brightness = await api.readBrightness();
      } catch {
        /* keep the saved value */
      }
    }
    brightnessShown.set(brightness, { duration: 0 });
    loaded = true;
  });

  // Brightness can change at any time from the keyboard: follow it while this page is in front
  // (it is read again as soon as the window gets the focus back).
  const brightnessPoll = setInterval(async () => {
    if (!connected || pausePoll || document.hidden || !document.hasFocus() || Date.now() - brightnessTouched < 1500) return;
    try {
      const level = await api.readBrightness();
      if (Date.now() - brightnessTouched >= 1500 && level !== brightness) {
        brightness = level;
        brightnessShown.target = level;
      }
    } catch {
      /* keyboard busy or unplugged: try again later */
    }
  }, 250);
  onDestroy(() => clearInterval(brightnessPoll));

  function setAll(color: Rgb) {
    zones = Array(ZONES).fill(color);
  }

  // The keyboard has 17 levels: the slider moves freely and a new level is sent when it is crossed.
  function onBrightness(event: Event) {
    brightnessTouched = Date.now();
    const position = Number((event.target as HTMLInputElement).value);
    brightnessShown.set(position, { duration: 0 });
    const level = Math.round(position);
    if (level !== brightness) {
      brightness = level;
      pushBrightness(level);
    }
  }

  /** On release, the slider settles on the level the keyboard actually uses. */
  function onBrightnessEnd() {
    brightnessShown.target = brightness;
  }

  const usesZones = $derived(kind === "static" || kind === "breathing");
  const usesPeriod = $derived(kind === "breathing" || kind === "color_cycle" || kind === "wave");
</script>

<div class="col gap">
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}

  <!-- Read-only mode: the lighting is shown, nothing can be changed. -->
  <fieldset class="guard" disabled={readOnly.on}>
  <div class="kinds">
    {#each KINDS as k (k.kind)}
      <button class="kind" class:active={kind === k.kind} onclick={() => (kind = k.kind)}>
        <strong>{t(k.label)}</strong>
        <span class="small muted">{t(k.hint)}</span>
      </button>
    {/each}
  </div>

  <section class="section">
    {#if usesZones}
      <div class="section-head">
        <h2>{t("devices.lighting.zoneColors")}</h2>
        <span class="muted small">{t("devices.lighting.zoneSelected", { zone: selectedZone + 1 })}</span>
      </div>
      <div class="zones">
        {#each zones as _, i (i)}
          <label class="zone" class:selected={selectedZone === i}>
            <input type="color" bind:value={zones[i]} onfocus={() => (selectedZone = i)} onclick={() => (selectedZone = i)} />
            <span class="small muted mono">Z{i + 1}</span>
          </label>
        {/each}
      </div>
      <div class="row wrap preset-row">
        <span class="small muted">{t("devices.lighting.allZones")}</span>
        {#each PRESETS as preset (preset)}
          <button class="swatch" style:background={preset} aria-label={t("devices.lighting.colorLabel", { color: preset })} onclick={() => setAll(preset)}></button>
        {/each}
        <input type="color" value={zones[0]} oninput={(e) => setAll((e.target as HTMLInputElement).value)} />
      </div>
    {/if}

    {#if kind === "gradient"}
      <div class="row">
        <label class="field">{t("devices.lighting.startColor")} <input type="color" bind:value={from} /></label>
        <span class="muted">→</span>
        <label class="field">{t("devices.lighting.endColor")} <input type="color" bind:value={to} /></label>
      </div>
    {/if}

    {#if usesPeriod}
      <label class="field">
        <span class="slider-label">{t("devices.lighting.cycleDuration")} <strong class="mono">{t("devices.lighting.seconds", { s: (period / 1000).toFixed(1) })}</strong></span>
        <input type="range" min="500" max="15000" step="100" bind:value={period} />
      </label>
    {/if}

    {#if kind === "reactive"}
      <div class="row">
        <label class="field">{t("devices.lighting.background")} <input type="color" bind:value={base} /></label>
        <label class="field">{t("devices.lighting.keyPress")} <input type="color" bind:value={flash} /></label>
      </div>
      <label class="field">
        <span class="slider-label">{t("devices.lighting.fade")} <strong class="mono">{t("devices.lighting.seconds", { s: (fade / 1000).toFixed(1) })}</strong></span>
        <input type="range" min="100" max="3000" step="50" bind:value={fade} />
      </label>
      <p class="muted small">
        {t("devices.lighting.reactiveNote")}
      </p>
      <!-- With the permission granted, the effect starts reading keys once it is applied again. -->
      <KeyAccessPermission
        title={t("devices.lighting.permission")}
        ongranted={() => api.setLighting(lighting).then(() => (error = null), (e) => (error = errorText(e)))}
      />
    {/if}

    {#if kind === "wave"}
      <label class="row small"><input type="checkbox" bind:checked={reverse} /> {t("devices.lighting.reverse")}</label>
    {/if}

    {#if kind === "hardware_rainbow"}
      <p class="muted small">{t("devices.lighting.hardwareNote")}</p>
    {:else if kind !== "off" && kind !== "static" && kind !== "gradient" && kind !== "reactive"}
      <p class="muted small">{t("devices.lighting.animatedNote")}</p>
    {/if}

    <label class="field brightness-field">
      <span class="slider-label">{t("devices.lighting.brightness")} <strong class="mono">{Math.round((brightness / 16) * 100)}%</strong></span>
      <input type="range" min="0" max="16" step="any" value={brightnessShown.current}
        oninput={onBrightness} onchange={onBrightnessEnd} />
    </label>
  </section>
  </fieldset>

  <section class="section">
    <div class="section-head">
      <h2>{t("devices.lighting.saved")}</h2>
      <span class="muted small">{t("devices.lighting.usedBy")}</span>
    </div>
    <p class="muted small">{t("devices.lighting.savedNote")}</p>
    {#if saved.length}
      <div class="row wrap">
        {#each saved as preset (preset.name)}
          <span class="chip">
            <button class="ghost tight" disabled={readOnly.on} onclick={() => show(preset.lighting)}>{preset.name}</button>
            <button class="ghost tight" aria-label={t("devices.lighting.deleteName", { name: preset.name })} title={t("devices.lighting.delete")} onclick={() => deletePreset(preset.name)}>×</button>
          </span>
        {/each}
      </div>
    {/if}
    <form class="row" onsubmit={(e) => { e.preventDefault(); savePreset(); }}>
      <input aria-label={t("devices.lighting.presetName")} placeholder={t("devices.lighting.presetPlaceholder")} maxlength="40" bind:value={presetName} />
      <button type="submit" disabled={!presetName.trim()}>{t("devices.lighting.saveCurrent")}</button>
    </form>
  </section>
</div>

<style>
  .gap {
    gap: 16px;
  }

  /* Only there to disable the controls: it adds no box of its own. */
  .guard {
    display: contents;
  }

  .section {
    padding: 18px 0;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .section-head {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .mono {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-variant-numeric: tabular-nums;
  }

  .slider-label {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    max-width: 420px;
    color: var(--muted);
  }

  .slider-label strong {
    color: var(--text);
  }

  .brightness-field {
    padding-top: 6px;
  }

  .preset-row {
    padding-top: 4px;
  }

  .kinds {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 8px;
  }

  .kind {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
    padding: 10px 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    text-align: left;
  }

  .kind.active,
  .kind.active:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--panel-2);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .zones {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(76px, 1fr));
    gap: 8px;
  }

  .zone {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 4px;
    border-radius: var(--radius-sm);
    border: 1px solid transparent;
    cursor: pointer;
  }

  .zone.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  input[type="color"] {
    width: 100%;
    min-width: 44px;
    height: 36px;
    padding: 2px;
    cursor: pointer;
  }

  .swatch {
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: 50%;
    border: 2px solid var(--line);
  }

  .row input[type="color"] {
    width: 44px;
  }

  .field input[type="range"] {
    max-width: 420px;
  }

  .tight {
    padding: 2px 4px;
  }
</style>
