<script lang="ts">
  import { onMount, untrack, type Snippet } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import {
    api, type ButtonAction, type KeyInfo, type MouseInfo, type MouseProfile, type ProfileSettings, type SoftMacrosInfo,
  } from "../lib/api";
  import { commandOf, CONSUMER_KEYS, keyLabel, MODIFIERS, MOUSE_CLICKS, mouseButtonName, SPECIAL_FUNCTIONS } from "../lib/keys";
  import { place, type Spot } from "../lib/mouseLabels";
  import MouseDrawing, { sideButtons } from "../components/MouseDrawing.svelte";
  import { profileLights } from "../lib/mouseLights";
  import { macroLibrary, macroSummary } from "../lib/macros";
  import { GLOSSARY } from "../lib/glossary";
  import ButtonActionEditor from "../components/ButtonActionEditor.svelte";
  import ButtonMenu from "../components/ButtonMenu.svelte";
  import SoftMacros from "../components/SoftMacros.svelte";

  interface Props {
    info: MouseInfo;
    settings: ProfileSettings;
    /** Saved profiles and the number of the one being edited, to copy macros from. */
    profiles: MouseProfile[];
    profileNumber: number;
    /** Whether the profile being edited is the one currently active on the mouse. */
    activeProfile?: boolean;
    /** Bytes free for new macros in the mouse. */
    macroSpace: number;
    /** The controls are disabled; the Normal / G-Shift switch still works, to look at the G-Shift layer. */
    readOnly?: boolean;
    /** What the mouse has saved for this profile. */
    saved?: ProfileSettings | null;
    /** The other profiles a button can be given to, with their settings. */
    others?: { number: number; name: string; settings: ProfileSettings }[];
    onshare?: (profiles: number[], layer: "buttons" | "gshift_buttons", button: number, action: ButtonAction) => void;
    /** The settings beside the drawing, in place of those of its buttons. */
    children?: Snippet;
  }

  let { info, settings = $bindable(), profiles, profileNumber, activeProfile = false, macroSpace, readOnly = false, saved = null, others = [], onshare, children }: Props = $props();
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

  const layerKey = $derived(layer === "normal" ? "buttons" as const : "gshift_buttons" as const);
  const list = $derived(settings[layerKey]);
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
      case "key": return commandOf(a.modifiers, a.key)?.label ?? [...MODIFIERS.filter((m) => a.modifiers & m.bit).map((m) => m.label), keyLabel(a.key)].join(" + ");
      case "consumer": return CONSUMER_KEYS.find((c) => c.usage === a.usage)?.label ?? t("mouse.action.media");
      case "special": return SPECIAL_FUNCTIONS.find((f) => f.value === a.function)?.label ?? a.function;
      case "macro": return macroSummary(a.content);
      case "disabled": return t("mouse.action.disabled");
      default: return t("mouse.action.custom");
    }
  }

  /** The number G HUB gives a button, short beside what it does: its place in the profile (seen on a G502 X). */
  const code = (button: number) => `G${button + 1}`;

  function pick(button: number) {
    picked = button;
    // In a narrow window the editor is under the drawing, maybe out of sight.
    side?.firstElementChild?.scrollIntoView?.({ block: "nearest" });
  }

  /** The function dragged from the list, to drop on a button of the drawing or on its name. */
  let dragged = $state<ButtonAction | null>(null);
  function over(e: DragEvent, button: number | null) {
    if (!dragged || readOnly) return;
    hovered = button;
    if (button !== null) e.preventDefault();
  }
  function drop(e: DragEvent, button: number | null) {
    if (!dragged || readOnly || button === null) return;
    e.preventDefault();
    update(button, $state.snapshot(dragged) as ButtonAction);
    dragged = hovered = null;
    pick(button);
  }

  function update(i: number, action: ButtonAction) {
    settings[layerKey][i] = action;
  }

  let menu = $state<{ x: number; y: number; button: number } | null>(null);
  let copied = $state.raw<ButtonAction | null>(null);
  /** The factory settings of the profile, read from the mouse the first time the menu opens. */
  let factory = $state.raw<{ number: number; settings: ProfileSettings } | null>(null);

  function openMenu(e: MouseEvent, button: number) {
    e.preventDefault();
    if (readOnly || !list[button]) return;
    pick(button);
    menu = { x: e.clientX, y: e.clientY, button };
    const number = profileNumber;
    if (factory?.number !== number)
      api.factorySettings(number).then((s) => { if (number === profileNumber) factory = { number, settings: s }; }, () => {});
  }

  /** For another button or profile: a macro PeriHub can read gets its own place in memory when it is saved. */
  function copyOf(action: ButtonAction): ButtonAction {
    const copy = $state.snapshot(action) as ButtonAction;
    return copy.type === "macro" && copy.content ? { ...copy, sector: 0, offset: 0 } : copy;
  }

  const isClick = (a: ButtonAction) => a.type === "mouse" && a.button === 1;
  const keepsClick = (s: ProfileSettings, button: number) =>
    layer === "gshift" || isClick(list[button]) || s.buttons.some((a, i) => i !== button && isClick(a));

  function swap(a: number, b: number) {
    const [first, second] = [$state.snapshot(list[a]), $state.snapshot(list[b])] as ButtonAction[];
    update(a, second);
    update(b, first);
  }
</script>

{#snippet labels(side: "left" | "right")}
  <div class="labels {side}">
    {#each spots.filter((s) => s.side === side && list[s.button]) as spot (spot.button)}
      {@const name = mouseButtonName(info.product_id, spot.button)}
      {@const action = describe(list[spot.button])}
      <button style="top: {spot.y}px" class="label" class:on={spot.button === shown} class:off={list[spot.button].type === "disabled"}
        class:over={dragged && spot.button === hovered} ondragover={(e) => over(e, spot.button)} ondrop={(e) => drop(e, spot.button)}
        aria-pressed={spot.button === shown} onclick={() => pick(spot.button)} oncontextmenu={(e) => openMenu(e, spot.button)}
        onpointerenter={() => (hovered = spot.button)} onpointerleave={() => (hovered = null)}>
        <strong title={name === action ? action : `${name}: ${action}`}>{action}</strong>
        <!-- The line to the drawing says which button it is: its name is for screen readers. -->
        <span aria-hidden="true">{code(spot.button)}</span>
        {#if name !== action}<span class="heard">{name}</span>{/if}
      </button>
    {/each}
  </div>
{/snippet}

<div class="workbench">
  <div class="side" bind:this={side}>
    {#if children}
      <fieldset disabled={readOnly}>{@render children()}</fieldset>
    {:else}
      <fieldset disabled={readOnly}>
        <section>
          <div class="head">
            <h2 class="grow">{t("mouse.assign.title")}</h2>
            <span class="target" title={mouseButtonName(info.product_id, shown)}>{code(shown)}<span class="heard">{mouseButtonName(info.product_id, shown)}</span></span>
          </div>
          {#if list[shown]}{#key shown + layer}
            <ButtonActionEditor action={list[shown]} {keys} {library} {macroSpace} softMacros={soft?.macros ?? []} onsoftsaved={refreshSoft}
              name={mouseButtonName(info.product_id, shown)} allowDisabledHint={layer === "gshift"} ondrag={(a) => (dragged = a)}
              assigned={list.map((a, i) => ({ name: code(i), action: a }))} onchange={(a) => update(shown, a)} />
          {/key}{/if}
        </section>
      </fieldset>
    {/if}
  </div>
  <div class="stage">
    <div class="view">
      {#if children}
        <span></span>
        <MouseDrawing productId={info.product_id} side={fromSide} lights={profileLights(info.product_id, info.led_zones, settings.leds)} activeProfile={activeProfile && !info.receiver && info.bluetooth === null} />
      {:else}
        {@render labels("left")}
        <MouseDrawing productId={info.product_id} count={list.length} side={fromSide} lights={profileLights(info.product_id, info.led_zones, settings.leds)} activeProfile={activeProfile && !info.receiver && info.bluetooth === null} bind:spots selected={shown} {hovered} onpick={pick} onmenu={openMenu} onhover={(n) => (hovered = n)} ondragto={over} ondropon={drop} />
        {@render labels("right")}
      {/if}
    </div>
    <div class="switches">
      {#if showLayers && !children}
        <div class="segmented">
          <button class:active={layer === "normal"} aria-pressed={layer === "normal"} onclick={() => (layer = "normal")}>{t("mouse.buttons.normal")}</button>
          <button class:active={layer === "gshift"} aria-pressed={layer === "gshift"} onclick={() => (layer = "gshift")} title={GLOSSARY.gshift}>G-Shift</button>
        </div>
      {/if}
      {#if beside.length > 0}
        <div class="segmented">
          <button class:active={!fromSide} aria-pressed={!fromSide} onclick={() => fromSide && (picked = 0)}>{t("mouse.buttons.fromTop")}</button>
          <button class:active={fromSide} aria-pressed={fromSide} onclick={() => fromSide || (picked = beside[0])}>{t("mouse.buttons.fromSide")}</button>
        </div>
      {/if}
      {#if layer === "gshift" && !children}
        <p class="muted small">{t("mouse.buttons.gshiftHint")}
          {#if !hasGShiftButton}<b class="warn">{t("mouse.buttons.noGshift")}</b>{/if}</p>
      {/if}
    </div>
  </div>
</div>
{#if menu}
  {@const { x, y, button } = menu}
  {#key menu}
    <ButtonMenu {x} {y} {button} {list} {copied} {code} {describe} saved={saved?.[layerKey][button]} needsClick={layer === "normal"}
      original={factory?.number === profileNumber ? factory.settings[layerKey][button] ?? null : null}
      targets={others.map((p) => ({ number: p.number, name: p.name, allowed: keepsClick(p.settings, button) }))}
      onchange={(a) => update(button, copyOf(a))} oncopy={(a) => (copied = copyOf(a))} onswap={(other) => swap(button, other)}
      onshare={(numbers) => onshare?.(numbers, layerKey, button, copyOf(list[button]))} onpoint={(b) => (hovered = b)} onclose={() => (menu = null)} />
  {/key}
{/if}
{#if !children && soft && soft.macros.length > 0}<fieldset disabled={readOnly}><SoftMacros info={soft} onchange={refreshSoft} /></fieldset>{/if}

<style>
  fieldset { border: none; margin: 0; min-width: 0; padding: 0; }

  .head { display: flex; align-items: center; }
  .target { padding: 3px 10px; font-size: 14px; font-weight: 700; color: var(--accent-2); background: var(--selection); border-radius: var(--radius-sm); }

  .view { display: grid; grid-template-columns: minmax(0, 200px) auto minmax(0, 200px); justify-content: center; }
  .switches p { flex-basis: 100%; text-align: center; }

  /* Over the straight end of each line, inside the drawing's own margin. */
  .labels { position: relative; z-index: 1; }
  .labels.left { margin-right: -18px; }
  .labels.right { margin-left: -18px; }

  /* The text stands on the line that goes to its button. */
  .label {
    position: absolute;
    width: 100%;
    transform: translateY(-100%);
    margin-top: 1px;
    max-height: 52px;
    padding: 2px 2px 5px;
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 10px;
    background: transparent;
    border: 0 solid var(--line-strong);
    border-bottom-width: 1px;
    border-radius: 0;
    line-height: 1.2;
    text-align: left;
  }

  .right .label { flex-direction: row-reverse; text-align: right; }
  .label:hover:not(:disabled) { background: transparent; border-color: var(--muted); }
  .label strong { font-size: 14px; font-weight: 600; }
  .label span { flex: none; font-size: 13px; font-weight: 600; color: var(--faint); }
  .label.on span { color: var(--accent-2); }
  .label strong {
    overflow: hidden;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
  .heard { position: absolute; width: 1px; height: 1px; clip-path: inset(50%); }
  .label.off strong { color: var(--faint); font-weight: 500; }
  .label.on, .label.over, .label.on:hover:not(:disabled) { border-color: var(--accent); }
  .label.on strong { color: var(--accent-2); }

  .warn { color: var(--warn); }

  /* The room of a bigger window goes to the mouse. */
  @media (min-width: 1500px) and (min-height: 940px) { .view { zoom: 1.2; } }
  @media (max-width: 1100px) { .view { zoom: 0.85; } }
</style>
