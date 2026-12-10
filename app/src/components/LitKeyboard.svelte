<script lang="ts">
  // The Apex 3 TKL drawn with its eight lighting zones as they are set now (animated effects play here too, at
  // 30 frames a second, only while the window is seen and motion is not reduced), and its keys picked for remapping.
  import { onMount } from "svelte";
  import type { KeyboardLighting } from "../lib/api";
  import { previewFrame, ZONES } from "../lib/effects";
  import { APEX_3_TKL, keyboardLayout, keyboardSize, layoutName } from "../lib/keyboardLayout.svelte";
  import { capsBounds, keyboardCaps } from "../lib/keyboardGeometry";
  import { formFactorLabel, type DetectedSize } from "../lib/keyboardFormFactor";
  import type { KeyCap } from "../lib/keys";
  import KeyboardView from "./KeyboardView.svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    lighting: KeyboardLighting;
    brightness: number;
    /** The size detected for the keyboard; the user may have set another. */
    detected: DetectedSize;
    /** Selected RGB zone (0..7) when zone coloring is active. */
    selectedZone?: number | null;
    /** Selected key usage for key remapping. */
    selectedKey?: number | null;
    /** Per-key state class ("custom", "draft", "locked", ""). */
    keyClass?: (cap: KeyCap) => string;
    /** Per-key secondary binding label. */
    keySub?: (cap: KeyCap) => string;
    /** Whether a key can be clicked for remapping. */
    keyRemappable?: (cap: KeyCap) => boolean;
    disabled?: boolean;
    onselectkey?: (usage: number, zone: number) => void;
  }

  let {
    lighting,
    brightness,
    detected,
    selectedZone = null,
    selectedKey = null,
    keyClass = () => "",
    keySub = () => "",
    keyRemappable = () => true,
    disabled = false,
    onselectkey,
  }: Props = $props();

  const STEELSERIES_KEY = 0xf0;
  const layout = $derived(keyboardLayout(APEX_3_TKL, null));
  const size = $derived(keyboardSize(APEX_3_TKL, detected));
  const caps = $derived(keyboardCaps(size.size, layout.physical, "apex3tkl"));
  const width = $derived(capsBounds(caps).width);

  let zoneColors = $state<string[]>(Array(ZONES).fill("#ff5200"));

  const ANIMATED = ["breathing", "color_cycle", "reactive", "wave", "hardware_rainbow"];
  const FRAME_MS = 1000 / 30;
  const start = performance.now();
  let frame = 0;
  let last = -Infinity;
  const reducedMotion = () =>
    typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
  const animated = () => ANIMATED.includes(lighting.type) && !reducedMotion();
  const watched = () => !document.hidden && document.hasFocus();

  function draw(now: number) {
    if (now - last >= FRAME_MS || !animated()) {
      zoneColors = previewFrame(lighting, now - start);
      last = now;
    }
    frame = animated() && watched() ? requestAnimationFrame(draw) : 0;
  }

  function restart() {
    if (!frame) frame = requestAnimationFrame(draw);
  }

  $effect(() => {
    JSON.stringify(lighting);
    restart();
  });

  onMount(() => {
    document.addEventListener("visibilitychange", restart);
    window.addEventListener("focus", restart);
    return () => {
      cancelAnimationFrame(frame);
      document.removeEventListener("visibilitychange", restart);
      window.removeEventListener("focus", restart);
    };
  });

  /** The zone of a key: the board cut in eight from left to right. */
  function zoneOf(cap: KeyCap): number {
    const center = cap.x + cap.w / 2;
    return Math.max(0, Math.min(ZONES - 1, Math.floor((center / width) * ZONES)));
  }

  const intensity = $derived(lighting.type === "off" ? 0 : Math.max(0, Math.min(1, brightness / 16)));
  const off = $derived(lighting.type === "off");
</script>

<KeyboardView
  {caps}
  legends={layout.legends}
  physical={layout.physical}
  label={t("devices.kb.drawing", { name: "SteelSeries Apex 3 TKL", size: formFactorLabel(size.size), layout: layoutName(layout) })}
  led={(cap) => (off ? "#000000" : (zoneColors[zoneOf(cap)] ?? null))}
  {intensity}
  selected={selectedKey}
  capClass={(cap) => `${keyClass(cap)}${selectedZone === zoneOf(cap) ? " zone" : ""}`}
  sub={keySub}
  describe={(cap) => {
    const zone = zoneOf(cap) + 1;
    const state = keyClass(cap);
    const where = cap.usage === STEELSERIES_KEY
      ? t("devices.kb.steelSeriesKey", { zone })
      : t(cap.locked || !keyRemappable(cap) ? "devices.kb.zoneLocked" : "devices.kb.zone", { zone });
    return state === "custom" ? `${where}, ${t("devices.keys.customized")}` : state === "draft" ? `${where}, ${t("devices.keys.notSavedYet")}` : where;
  }}
  {disabled}
  onselect={(cap) => onselectkey?.(cap.usage, zoneOf(cap))}
/>
