<script lang="ts">
  import { onMount, untrack, type Snippet } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import {
    api, type ButtonAction, type KeyInfo, type MouseInfo, type MouseProfile, type ProfileSettings, type SoftMacrosInfo,
  } from "../lib/api";
  import { CONSUMER_KEYS, keyLabel, MODIFIERS, MOUSE_CLICKS, mouseButtonName, SPECIAL_FUNCTIONS } from "../lib/keys";
  import { place, type Spot } from "../lib/mouseLabels";
  import MouseDrawing from "../components/MouseDrawing.svelte";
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

  let picked = $state(3);
  let hovered = $state<number | null>(null);
  // Without a position until the drawing is there.
  let spots = $state<Spot[]>(untrack(() => place(settings.buttons.map(() => null))));
  const shown = $derived(Math.min(picked, list.length - 1));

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
        aria-pressed={spot.button === shown} onclick={() => (picked = spot.button)}
        onpointerenter={() => (hovered = spot.button)} onpointerleave={() => (hovered = null)}>
        <strong title={action}>{action}</strong>
        {#if name !== action}<span>{name}</span>{/if}
      </button>
    {/each}
  </div>
{/snippet}

<div class="bench">
  <div class="stage">
    {#if showLayers}
      <div class="segmented">
        <button class:active={layer === "normal"} onclick={() => (layer = "normal")}>{t("mouse.buttons.normal")}</button>
        <button class:active={layer === "gshift"} onclick={() => (layer = "gshift")} title={GLOSSARY.gshift}>G-Shift</button>
      </div>
    {/if}
    {#if layer === "gshift"}
      <span class="muted small">{t("mouse.buttons.gshiftHint")}
        {#if !hasGShiftButton}<b class="warn">{t("mouse.buttons.noGshift")}</b>{/if}</span>
    {/if}
    <div class="view">
      {@render labels("left")}
      <MouseDrawing productId={info.product_id} count={list.length} bind:spots selected={shown} {hovered} onpick={(n) => (picked = n)} onhover={(n) => (hovered = n)} />
      {@render labels("right")}
    </div>
  </div>
  <fieldset class="side" disabled={readOnly}>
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
    grid-template-columns: minmax(0, 1fr) 296px;
    gap: 28px;
    align-items: start;
  }

  .stage {
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 14px;
  }

  .view {
    width: 100%;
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
    gap: 1px;
    background: transparent;
    border-color: transparent;
    line-height: 1.15;
    text-align: right;
  }

  .right .label { text-align: left; }
  .label strong { font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .label span {
    font-size: 12px;
    font-weight: 400;
    color: var(--faint);
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .label.off strong { color: var(--faint); font-weight: 500; }
  .label.on { background: var(--selection); border-color: var(--accent); }

  .side { display: flex; flex-direction: column; }
  .side :global(section) { padding: 18px 0; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 12px; }
  .side > :global(section:first-child) { border-top: none; padding-top: 0; min-height: 118px; }
  .side :global(h2) { font-size: 15px; }
  .warn { color: var(--warn); }

  @media (max-width: 1150px) {
    .bench { grid-template-columns: minmax(0, 1fr); }
  }
</style>
