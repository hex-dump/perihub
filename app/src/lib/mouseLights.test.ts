import { expect, it } from "vitest";
import type { LedEffect, LedZone } from "./api";
import { G502_HERO, G502_HERO_WIRELESS } from "./keys";
import { brandLights, profileLights } from "./mouseLights";

const zone = (location: number, slot: number | null): LedZone => ({ index: slot ?? 9, location, effects: [], feature: 0x8070, slot });
const red: LedEffect = { mode: "fixed", color: "#ff0000" };
const blue: LedEffect = { mode: "breathing", color: "#0000ff", period_ms: 3000, brightness: 100 };

it("paints the logo and the other lights of a profile, each with its own zone", () => {
  const zones = [zone(1, 0), zone(2, 1)];
  expect(profileLights(G502_HERO, zones, [red, blue])).toEqual({ main: "#ff0000", logo: "#0000ff" });
  expect(profileLights(G502_HERO_WIRELESS, zones, [red, blue])).toEqual({ main: "#0000ff", logo: "#ff0000" });
  expect(profileLights(G502_HERO, zones, [{ mode: "off" }, { mode: "cycle", period_ms: 5000, brightness: 100 }]))
    .toEqual({ main: undefined, logo: "url(#mouse-cycle)" });
});

it("leaves a light dark when its colour is not known, and lights all of a mouse with one zone", () => {
  expect(profileLights(0xc0ff, [zone(1, null), zone(2, 5)], [red])).toEqual({ main: undefined, logo: undefined });
  expect(profileLights(0xc092, [zone(1, 0)], [red])).toEqual({ main: "#ff0000", logo: "#ff0000" });
  expect(profileLights(0xc098, [], [])).toEqual({ main: undefined, logo: undefined });
});

it("reads the lights of another brand by their names", () => {
  const limits = ["Logo", "Scroll wheel"].map((name) =>
    ({ name, modes: [[0, "Off"], [1, "Static"], [2, "Colour cycle"]] as [number, string][], brightness_step: 1, color: true }));
  const led = (mode: number, brightness = 100) => ({ mode, brightness, color: "#00ff00" });
  expect(brandLights(limits, [led(1), led(2)])).toEqual({ logo: "#00ff00", main: "url(#mouse-cycle)" });
  expect(brandLights(limits, [led(0), led(1, 0)])).toEqual({ logo: undefined, main: undefined });
});
