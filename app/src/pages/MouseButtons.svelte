<script lang="ts">
  import { onMount, untrack, type Snippet } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import {
    api, type ButtonAction, type KeyInfo, type MouseInfo, type MouseProfile, type ProfileSettings, type SoftMacrosInfo,
  } from "../lib/api";
  import { CONSUMER_KEYS, keyLabel, MODIFIERS, MOUSE_CLICKS, mouseButtonName, SPECIAL_FUNCTIONS } from "../lib/keys";
  import { place, type Spot } from "../lib/mouseLabels";
  import MouseDrawing, { sideButtons } from "../components/MouseDrawing.svelte";
  import { profileLights } from "../lib/mouseLights";
  import { macroLibrary, macroSummary } from "../lib/macros";
  import { GLOSSARY } from "../lib/glossary";
  import ButtonActionEditor from "../components/ButtonActionEditor.svelte";
  import SoftMacros from "../components/SoftMacros.svelte";

  interface Props {
    info: MouseInfo;
    settings: ProfileSettings;
    /** Saved profiles and the number of the one being edited, to copy macros from. */
    profiles: MouseProfile[];
    profileNumber: number;
    /** Bytes free for new macros in the mouse. */
    macroSpace: number;
    /** The controls are disabled; the Normal / G-Shift switch still works, to look at the G-Shift layer. */
    readOnly?: boolean;
    /** What goes under the button's editor, beside the drawing. */
    children?: Snippet;
  }

  let { info, settings = $bindable(), profiles, profileNumber, macroSpace, readOnly = false, children }: Props = $props();
  let layer = $state<"normal" | "gshift">("normal");
  let keys = $state<KeyInfo[]>([]);
  let soft = $state<SoftMacrosInfo | null>(null);

  const refreshSoft = () => api.softMacros()?.then((i) => (soft = i), () => {});

  onMount(() => {
    api.keyCatalog()?.then((c) => (keys = c.targets), () => {});
    refreshSoft();
    // Which macros are running, while the window is in front.
    const timer = setInterval(() => document.hasFocus() && refreshSoft(), 2000);
    return () => clearInterval(timer);
  });

  const list = $derived(layer === "normal" ? settings.buttons : settings.gshift_buttons);
  const library = $derived(
    macroLibrary(info.product_id, profiles, { number: profileNumber, enabled: true, settings }),
  );
  const hasGShiftButton = $derived(settings.buttons.some((b) => b.type === "special" && b.function === "g_shift"));
  /**
   * Some mice do not say they have G-Shift in their memory description but still keep a G-Shift layer
   * in the profile (a G502 X wired): show it when something is assigned there too.
   */
  const showLayers = $derived(
    info.onboard.has_gshift || hasGShiftButton || settings.gshift_buttons.some((b) => b.type !== "disabled"),
  );

  const beside = $derived(sideButtons(info.product_id));
  // A button from the top view first: the page opens on the whole mouse.
  let picked = $state(untrack(() => (sideButtons(info.product_id).includes(3) ? 0 : 3)));
  let side = $state<HTMLElement>();
  let hovered = $state<number | null>(null);
  // Without a position until the drawing is there.
  let spots = $state<Spot[]>(untrack(() => place(settings.buttons.map(() => null))));
  const shown = $derived(Math.min(picked, list.length - 1));
  /** The view follows the picked button, so the one being edited is always in sight. */
  const fromSide = $derived(beside.includes(shown));

  function describe(a: ButtonAction): string {
    switch (a.type) {
      case "mouse": return MOUSE_CLICKS.find((c) => c.button === a.button)?.label ?? String(a.button);
      case "key": return [...MODIFIERS.filter((m) => a.modifiers & m.bit).map((m) => m.label), keyLabel(a.key)].join(" + ");
      case "consumer": return CONSUMER_KEYS.find((c) => c.usage === a.usage)?.label ?? t("mouse.action.media");
      case "special": return SPECIAL_FUNCTIONS.find((f) => f.value === a.function)?.label ?? a.function;
      case "macro": return macroSummary(a.content);
      case "disabled": return t("mouse.action.disabled");
      default: return t("mouse.action.custom");
    }
  }

  function pick(button: number) {
    picked = button;
    // In a narrow window the editor is under the drawing, maybe out of sight.
    side?.firstElementChild?.scrollIntoView?.({ block: "nearest" });
  }

  function update(i: number, action: ButtonAction) {
    if (layer === "normal") settings.buttons[i] = action;
    else settings.gshift_buttons[i] = action;
  }
</script>

{#snippet labels(side: "left" | "right")}
  <div class="labels {side}">
    {#each spots.filter((s) => s.side === side) as spot (spot.button)}
      {@const name = mouseButtonName(info.product_id, spot.button)}
      {@const action = describe(list[spot.button])}
      <button style="top: {spot.y}px" class="label" class:on={spot.button === shown} class:off={list[spot.button].type === "disabled"}
        aria-pressed={spot.button === shown} onclick={() => pick(spot.button)}
        onpointerenter={() => (hovered = spot.button)} onpointerleave={() => (hovered = null)}>
        <strong title={name === action ? action : `${name}: ${action}`}>{action}</strong>
        <!-- The line to the drawing says which button it is: the name is for the picked one, and for screen readers. -->
        {#if name !== action}<span class:heard={spot.at && !fromSide && spot.button !== shown} title={name}>{name}</span>{/if}
      </button>
    {/each}
  </div>
{/snippet}

<div class="bench">
  {#if showLayers}
    <div class="layers">
      <div class="segmented">
        <button class:active={layer === "normal"} onclick={() => (layer = "normal")}>{t("mouse.buttons.normal")}</button>
        <button class:active={layer === "gshift"} onclick={() => (layer = "gshift")} title={GLOSSARY.gshift}>G-Shift</button>
      </div>
      {#if layer === "gshift"}
        <span class="muted small">{t("mouse.buttons.gshiftHint")}
          {#if !hasGShiftButton}<b class="warn">{t("mouse.buttons.noGshift")}</b>{/if}</span>
      {/if}
    </div>
  {/if}
  <div class="view">
    {@render labels("left")}
    <MouseDrawing productId={info.product_id} count={list.length} side={fromSide} lights={profileLights(info.product_id, info.led_zones, settings.leds)} bind:spots selected={shown} {hovered} onpick={pick} onhover={(n) => (hovered = n)} />
    {@render labels("right")}
    {#if beside.length > 0}
      <div class="segmented angle">
        <button class:active={!fromSide} aria-pressed={!fromSide} onclick={() => fromSide && (picked = 0)}>{t("mouse.buttons.fromTop")}</button>
        <button class:active={fromSide} aria-pressed={fromSide} onclick={() => fromSide || (picked = beside[0])}>{t("mouse.buttons.fromSide")}</button>
      </div>
    {/if}
  </div>
  <fieldset class="side" disabled={readOnly} bind:this={side}>
    <section>
      <h2>{mouseButtonName(info.product_id, shown)}</h2>
      {#key shown + layer}
        <ButtonActionEditor action={list[shown]} {keys} {library} {macroSpace} softMacros={soft?.macros ?? []} onsoftsaved={refreshSoft}
          name={mouseButtonName(info.product_id, shown)} allowDisabledHint={layer === "gshift"} onchange={(a) => update(shown, a)} />
      {/key}
    </section>
    {@render children?.()}
  </fieldset>
</div>
{#if soft && soft.macros.length > 0}<fieldset disabled={readOnly}><SoftMacros info={soft} onchange={refreshSoft} /></fieldset>{/if}

<style>
  fieldset { border: none; margin: 0; min-width: 0; padding: 0; }

  .bench {
    display: grid;
    grid-template: "view layers" auto "view side" 1fr / minmax(0, 1fr) 296px;
    gap: 14px 28px;
    align-items: start;
  }

  .layers { grid-area: layers; display: flex; flex-direction: column; gap: 8px; }
  .layers .segmented button { flex: 1; }

  .angle { position: absolute; right: 0; bottom: 0; }

  .view {
    position: relative;
    grid-area: view;
    min-width: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto minmax(0, 1fr);
  }

  .labels {
    position: relative;
  }

  .label {
    position: absolute;
    width: 100%;
    transform: translateY(-50%);
    height: 52px;
    padding: 1px 10px;
    display: flex;
    flex-direction: column;
    justify-content: center;
    background: transparent;
    border-color: transparent;
    line-height: 1.15;
    text-align: right;
  }

  .right .label { text-align: left; }
  .label strong { font-size: 14px; font-weight: 600; }
  .label span { font-size: 12px; font-weight: 400; line-height: 1.3; color: var(--faint); }
  /* Two lines for what the button does and one for its name fill the height: none is cut in half. */
  .label strong, .label span {
    flex: none;
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .label strong + span { -webkit-line-clamp: 1; line-clamp: 1; }
  .label .heard { position: absolute; width: 1px; height: 1px; clip-path: inset(50%); }
  .label.off strong { color: var(--faint); font-weight: 500; }
  .label.on { background: var(--selection); border-color: var(--accent); }

  .side { grid-area: side; display: flex; flex-direction: column; }
  .side :global(section) { padding: 14px 0; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 12px; }
  .side > :global(section:first-child) { border-top: none; padding-top: 0; min-height: 112px; }
  .side :global(h2) { font-size: 15px; }
  .warn { color: var(--warn); }

  @media (max-width: 1150px) {
    .bench { grid-template: "layers" "view" "side" / minmax(0, 1fr); }
    .layers { align-items: center; }
    .side { display: grid; grid-template-columns: 1fr 1fr; column-gap: 28px; }
    .side > :global(section:first-child) { grid-row: 1 / 9; }
    .side > :global(section:nth-child(2)) { border-top: none; padding-top: 0; }
  }
</style>
