<script lang="ts">
  import type { SoftwareButtonAction, ButtonRule, MouseControl } from "../lib/api";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";
  import { CONSUMER_KEYS, MOUSE_CLICKS, MODIFIERS, keyLabel } from "../lib/keys";
  import { THUMB_WHEEL, controlName } from "../lib/logitechFeatures";
  import { stepLabel } from "../lib/macros";

  let { eligible, controls, rules, taken, disabled, dpi, thumb, save }: {
    eligible: number[]; controls: MouseControl[]; rules: ButtonRule[]; taken: number[]; disabled: boolean; dpi: boolean;
    /** The thumb wheel can be taken: it is not diverted by another program, or PeriHub has it. */
    thumb: boolean;
    save: (rules: ButtonRule[]) => void;
  } = $props();

  /** The thumb wheel's rotation per step unless the user changes it (the core's default). */
  const DEFAULT_STEP = 5;

  const available = $derived([
    ...controls.filter(c => eligible.includes(c.cid) && c.reporting !== null &&
      (!(c.reporting & 0x15) || taken.includes(c.cid))).map(c => c.cid),
    ...(thumb && eligible.includes(THUMB_WHEEL) ? [THUMB_WHEEL] : []),
  ]);
  let picked = $state(0);
  const cid = $derived(available.includes(picked) ? picked : available[0]);
  const isThumb = $derived(cid === THUMB_WHEEL);
  const gestureButton = $derived(
    (cid === 0xc3 || cid === 0x01a0) && !!((controls.find(c => c.cid === cid)?.flags ?? 0) & 0x100),
  );
  let app = $state("");
  let gesture = $state<NonNullable<ButtonRule["gesture"]> | "press">("press");
  let type = $state<SoftwareButtonAction["type"]>("keys");
  let key = $state(0x06);
  let modifiers = $state<number[]>([]);
  let usage = $state(0xcd);
  let buttons = $state(4);
  let shift = $state(800);
  let cycle = $state("800, 1600");
  let step = $state(DEFAULT_STEP);

  const GESTURES: [NonNullable<ButtonRule["gesture"]> | "press", MessageKey][] = [
    ["press", "devices.mx.press"], ["tap", "devices.mx.gestureTap"], ["up", "devices.mx.gestureUp"],
    ["down", "devices.mx.gestureDown"], ["left", "devices.mx.gestureLeft"], ["right", "devices.mx.gestureRight"],
  ];
  const gestureLabel = (g: ButtonRule["gesture"]) => t(GESTURES.find(([v]) => v === (g ?? "press"))![1]);

  const BUTTON_TYPES: [SoftwareButtonAction["type"], MessageKey][] = [
    ["keys", "devices.mx.actionKeys"], ["media", "devices.mx.actionMedia"], ["mouse", "devices.mx.actionMouse"],
    ["nothing", "devices.mx.actionNothing"],
  ];
  const THUMB_TYPES: [SoftwareButtonAction["type"], MessageKey][] = [
    ["horizontal_scroll", "devices.mx.actionScroll"], ["zoom", "devices.mx.actionZoom"],
    ["volume", "devices.mx.actionVolume"], ["nothing", "devices.mx.actionNothing"],
  ];
  const types = $derived(isThumb ? THUMB_TYPES : [...BUTTON_TYPES, ...(dpi ? [
    ["dpi_shift", "devices.mx.actionDpiShift"], ["dpi_cycle", "devices.mx.actionDpiCycle"],
  ] as [SoftwareButtonAction["type"], MessageKey][] : [])]);
  const kind = $derived(types.some(([v]) => v === type) ? type : types[0][0]);

  function action(): SoftwareButtonAction {
    switch (kind) {
      case "keys": return { type: kind, modifiers: modifiers.reduce((m, bit) => m | bit, 0), key };
      case "media": return { type: kind, usage };
      case "mouse": return { type: kind, buttons };
      case "dpi_shift": return { type: kind, dpi: shift };
      case "dpi_cycle": return { type: kind, values: cycle.split(",").map(v => Number(v.trim())) };
      case "horizontal_scroll": case "zoom": case "volume": return { type: kind, step: Math.round(step) };
      case "nothing": return { type: kind };
    }
  }

  function describe(a: SoftwareButtonAction) {
    switch (a.type) {
      case "keys": return stepLabel({ ...a, type: "key_down" });
      case "media": return stepLabel({ ...a, type: "consumer_down" });
      case "mouse": return stepLabel({ ...a, type: "mouse_down" });
      case "dpi_shift": return t("devices.mx.describeDpi", { dpi: a.dpi });
      case "dpi_cycle": return t("devices.mx.describeCycle", { values: a.values.join(", ") });
      case "horizontal_scroll": return t("devices.mx.describeScroll", { step: a.step });
      case "zoom": return t("devices.mx.describeZoom", { step: a.step });
      case "volume": return t("devices.mx.describeVolume", { step: a.step });
      case "nothing": return t("devices.mx.actionNothing");
    }
  }

  function assign() {
    if (cid === undefined) return;
    const rule: ButtonRule = { control: cid, app: app.trim().toLowerCase() || null,
      gesture: gestureButton && gesture !== "press" ? gesture : null, action: action() };
    save([...rules.filter(r => !(r.control === rule.control && r.gesture === rule.gesture && r.app === rule.app)), rule]);
  }
</script>

<h3>{t("devices.mx.actionsTitle")}</h3>
<p class="small muted">{t("devices.mx.actionsHint")}</p>
{#each rules as r, i}
  <p>{controlName(r.control)} · {gestureLabel(r.gesture)} · {r.app ?? t("devices.mx.allApps")} · {describe(r.action)}
    <button {disabled} onclick={() => save(rules.filter((_, n) => n !== i))}>{t("devices.mx.removeRule")}</button>
  </p>
{/each}
{#if cid !== undefined}
  <fieldset {disabled}>
    <label>{t("devices.mx.button")} <select value={cid} onchange={e => {picked = Number(e.currentTarget.value); gesture = "press";}}>
      {#each available as c}<option value={c}>{controlName(c)}</option>{/each}
    </select></label>
    {#if gestureButton}
      <label>{t("devices.mx.gesture")} <select bind:value={gesture}>
        {#each GESTURES as [g, label]}<option value={g}>{t(label)}</option>{/each}
      </select></label>
    {/if}
    <label>{t("devices.mx.app")} <input bind:value={app} placeholder={t("devices.mx.allApps")} /></label>
    <label>{t("devices.mx.action")} <select value={kind} onchange={e => (type = e.currentTarget.value as SoftwareButtonAction["type"])}>
      {#each types as [v, label]}<option value={v}>{t(label)}</option>{/each}
    </select></label>
    {#if kind === "keys"}
      {#each MODIFIERS as m}<label><input type="checkbox" value={m.bit} bind:group={modifiers} /> {m.label}</label>{/each}
      <label>{t("devices.mx.key")} <select bind:value={key}>{#each Array.from({length: 98}, (_, n) => n + 4) as k}
        <option value={k}>{keyLabel(k)}</option>{/each}</select></label>
    {:else if kind === "media"}
      <label>{t("devices.mx.actionMedia")} <select bind:value={usage}>{#each CONSUMER_KEYS as k}<option value={k.usage}>{k.label}</option>{/each}</select></label>
    {:else if kind === "mouse"}
      <label>{t("devices.mx.actionMouse")} <select bind:value={buttons}>{#each MOUSE_CLICKS as c}<option value={1 << (c.button - 1)}>{c.label}</option>{/each}</select></label>
    {:else if kind === "dpi_shift"}
      <label>{t("devices.mx.dpi")} <input type="number" min="1" max="65535" bind:value={shift} /></label>
    {:else if kind === "dpi_cycle"}
      <label>{t("devices.mx.dpiValues")} <input bind:value={cycle} /></label>
    {:else if kind !== "nothing"}
      <label>{t("devices.mx.step")} <input type="number" min="1" max="1000" bind:value={step} /></label>
    {/if}
    <button onclick={assign}>{t("devices.mx.assign")}</button>
  </fieldset>
  {#if isThumb}<p class="small muted">{t("devices.mx.stepHint", { step: DEFAULT_STEP })}</p>{/if}
{/if}

<style>
  fieldset { display: flex; flex-wrap: wrap; gap: 0.75rem; align-items: center; padding: 0; border: 0; }
  h3 { font-size: 0.9rem; }
</style>
