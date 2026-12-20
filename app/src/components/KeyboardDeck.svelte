<script lang="ts">
  // A keyboard's drawing at the top of its page, with a line on what its colours show, room for an editor under
  // it, and its layout (shape, size, legends) with the choice to correct it.
  import type { Snippet } from "svelte";
  import type { DeviceLayout } from "../lib/api";
  import type { KeyCap } from "../lib/keys";
  import { keyboardCaps } from "../lib/keyboardGeometry";
  import { formFactorLabel, type DetectedSize } from "../lib/keyboardFormFactor";
  import { keyboardLayout, keyboardSize, layoutName } from "../lib/keyboardLayout.svelte";
  import KeyboardView from "./KeyboardView.svelte";
  import KeyboardLayout from "./KeyboardLayout.svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    /** Brand and model, for the drawing's name. */
    name: string;
    /** "vvvv:pppp": the layout chosen for the keyboard is kept under it. */
    deviceKey: string;
    device?: DeviceLayout | null;
    detected: DetectedSize;
    led?: (cap: KeyCap) => string | null;
    /** What the colours on the drawing show. */
    note?: string;
    selected?: number | null;
    selectable?: (cap: KeyCap) => boolean;
    describe?: (cap: KeyCap) => string;
    disabled?: boolean;
    onselect?: (cap: KeyCap) => void;
    /** The keyboard's Fn key takes the place of the right Win key on the drawing. */
    fnForWin?: boolean;
    /** The keys drawn, for the page. */
    caps?: KeyCap[];
    children?: Snippet;
  }

  let {
    name,
    deviceKey,
    device = null,
    detected,
    led,
    note,
    selected = null,
    selectable,
    describe,
    disabled = false,
    onselect,
    fnForWin = false,
    caps = $bindable([]),
    children,
  }: Props = $props();

  const layout = $derived(keyboardLayout(deviceKey, device));
  const size = $derived(keyboardSize(deviceKey, detected));
  const drawn = $derived(keyboardCaps(size.size, layout.physical, undefined, fnForWin));
  $effect.pre(() => {
    caps = drawn;
  });
  const label = $derived(t("devices.kb.drawing", { name, size: formFactorLabel(size.size), layout: layoutName(layout) }));
</script>

<section class="deck">
  <KeyboardView
    caps={drawn}
    legends={layout.legends}
    physical={layout.physical}
    label={note && !onselect ? `${label}. ${note}` : label}
    {led}
    {selected}
    {selectable}
    {describe}
    {disabled}
    {onselect}
  />
  {#if note}<p class="small muted">{note}</p>{/if}
  {@render children?.()}
  <KeyboardLayout {deviceKey} {device} size={detected} />
</section>

<style>
  .deck {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding-bottom: var(--space-4);
    margin-bottom: var(--space-5);
    border-bottom: 1px solid var(--line);
  }
</style>
