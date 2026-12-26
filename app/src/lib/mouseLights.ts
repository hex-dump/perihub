// The colours of a mouse's lights on its drawing (components/MouseDrawing.svelte), as its settings have them.
import type { LedEffect, LedZone, PeripheralLed, PeripheralLimits } from "./api";
import { G502_HERO_WIRELESS } from "./keys";

/** A paint for the logo and one for the other lights; left out when they are off or their colour is not known. */
export interface MouseLights { logo?: string; main?: string }

/** The gradient of a light that goes through all the colours. */
const CYCLE = "url(#mouse-cycle)";

function lights(found: { logo: boolean; paint?: string }[]): MouseLights {
  // The only light of a mouse is behind all that shines on it.
  if (found.length === 1) return { logo: found[0].paint, main: found[0].paint };
  return { logo: found.find((l) => l.logo && l.paint)?.paint, main: found.find((l) => !l.logo && l.paint)?.paint };
}

const lit = (color: string) => (color === "#000000" ? undefined : color);

function effectPaint(effect?: LedEffect): string | undefined {
  if (effect?.mode === "cycle") return CYCLE;
  return effect?.mode === "fixed" || effect?.mode === "breathing" ? lit(effect.color) : undefined;
}

/** The lights of an onboard Logitech profile. See ledZoneName for the locations. */
export function profileLights(productId: number, zones: LedZone[], leds: LedEffect[]): MouseLights {
  const logo = productId === G502_HERO_WIRELESS ? 1 : 2;
  return lights(zones.map((z) => ({ logo: z.location === logo, paint: z.slot === null ? undefined : effectPaint(leds[z.slot]) })));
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
