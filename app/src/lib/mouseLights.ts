// The colours of a mouse's lights on its drawing (components/MouseDrawing.svelte), as its settings have them.
import type { LedEffect, LedZone, PeripheralLed, PeripheralLimits } from "./api";
import { G502_HERO, G502_HERO_WIRELESS } from "./keys";

/** Animated RGB colour cycle for a zone on the wired G502 HERO drawing. */
export interface MouseCycle {
  /** Full cycle duration in milliseconds. */
  periodMs: number;
  /** Zone brightness as opacity in (0, 1]; firmware brightness 0 means full (1). */
  opacity: number;
}

/** A paint for the logo and one for the other lights; left out when they are off or their colour is not known. */
export interface MouseLights {
  logo?: string;
  main?: string;
  cycle?: {
    logo?: MouseCycle;
    main?: MouseCycle;
  };
}

/** The gradient of a light that goes through all the colours. */
const CYCLE = "url(#mouse-cycle)";

function lights(found: { logo: boolean; paint?: string; cycle?: MouseCycle }[]): MouseLights {
  // The only light of a mouse is behind all that shines on it.
  if (found.length === 1) {
    const [{ paint, cycle }] = found;
    return cycle ? { logo: paint, main: paint, cycle: { logo: cycle, main: cycle } } : { logo: paint, main: paint };
  }
  const logo = found.find((l) => l.logo && (l.paint || l.cycle));
  const main = found.find((l) => !l.logo && (l.paint || l.cycle));
  const result: MouseLights = { logo: logo?.paint, main: main?.paint };
  if (logo?.cycle || main?.cycle) {
    result.cycle = {};
    if (logo?.cycle) result.cycle.logo = logo.cycle;
    if (main?.cycle) result.cycle.main = main.cycle;
  }
  return result;
}

const lit = (color: string) => (color === "#000000" ? undefined : color);

/** Firmware brightness 0 means full brightness on Logitech 0x8070; 1..100 scales linearly. */
function cycleOpacity(brightness: number): number {
  if (!Number.isFinite(brightness) || brightness <= 0 || brightness >= 100) return 1;
  return brightness / 100;
}

function cycleEffect(effect?: LedEffect): MouseCycle | undefined {
  if (effect?.mode !== "cycle") return undefined;
  if (!Number.isFinite(effect.period_ms) || effect.period_ms <= 0) return undefined;
  return { periodMs: effect.period_ms, opacity: cycleOpacity(effect.brightness) };
}

function effectPaint(effect?: LedEffect): string | undefined {
  if (effect?.mode === "cycle") return CYCLE;
  return effect?.mode === "fixed" || effect?.mode === "breathing" ? lit(effect.color) : undefined;
}

/** The lights of an onboard Logitech profile. See ledZoneName for the locations. */
export function profileLights(productId: number, zones: LedZone[], leds: LedEffect[]): MouseLights {
  const logo = productId === G502_HERO_WIRELESS ? 1 : 2;
  const animatedCycle = productId === G502_HERO;
  return lights(zones.map((z) => {
    const effect = z.slot === null ? undefined : leds[z.slot];
    const cycle = animatedCycle ? cycleEffect(effect) : undefined;
    return { logo: z.location === logo, paint: cycle ? undefined : effectPaint(effect), cycle };
  }));
}

/** The lights of another brand, by the names its driver gives to them and to their modes. */
export function brandLights(limits: PeripheralLimits["leds"], leds: PeripheralLed[]): MouseLights {
  return lights(leds.map((led, i) => {
    const mode = limits[i]?.modes.find(([m]) => m === led.mode)?.[1] ?? "";
    const off = mode === "Off" || led.brightness === 0;
    const paint = /cycle|rainbow|wave/i.test(mode) ? CYCLE : limits[i]?.color ? lit(led.color) : undefined;
    return { logo: /logo/i.test(limits[i]?.name ?? ""), paint: off ? undefined : paint };
  }));
}
