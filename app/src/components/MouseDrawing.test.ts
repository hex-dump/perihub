import { cleanup, render, waitFor } from "@testing-library/svelte";
import { afterEach, expect, it, vi } from "vitest";
import { models } from "../../../site/catalog-index.json";
import type { LedZone } from "../lib/api";
import { reloadCycleCalibration, resetCycleCalibration, tapCycleRed } from "../lib/cycleCalibration.svelte";
import { G502_HERO, G502_HERO_WIRELESS } from "../lib/keys";
import { profileLights } from "../lib/mouseLights";
import MouseDrawing, { drawingOf, hasSide, nameOf, sideButtons } from "./MouseDrawing.svelte";
import mouseDrawingSource from "./MouseDrawing.svelte?raw";

afterEach(() => {
  cleanup();
  localStorage.clear();
  reloadCycleCalibration();
});

const g502Zones: LedZone[] = [
  { index: 0, location: 1, effects: [0, 1, 10, 3], feature: 0x8070, slot: 0 },
  { index: 1, location: 2, effects: [0, 1, 10, 3], feature: 0x8070, slot: 1 },
];

const files = import.meta.glob<string>("../assets/mice/*.svg", { query: "?raw", import: "default", eager: true });
const mice = models.filter((m) => m.kind === "mouse");
const drawing = (brand: string, name: string) => {
  const m = mice.find((x) => x.brand === brand && x.name === name)!;
  return nameOf(0, m.name);
};

it("gives each model the drawing of its own shell, and a plain mouse to the ones without one", () => {
  expect(drawing("Razer", "DeathAdder Essential")).toBe("deathadder");
  expect(drawing("Razer", "DeathAdder V3 Pro (Wireless)")).toBe("deathadder-v3");
  expect(drawing("Razer", "DeathAdder V2")).toBe("generic");
  expect(drawing("Razer", "Naga Left Handed Edition 2020")).toBe("naga-left");
  expect(drawing("SteelSeries", "Rival 3")).toBe("rival-3");
  expect(drawing("SteelSeries", "Rival 300S")).toBe("generic");
  expect(nameOf(0xc09a)).toBe("pro-2");
  expect(nameOf(0x4074)).toBe("g305");
});

it("has a file for every drawing it names", () => {
  for (const m of mice) {
    expect(files[drawingOf(0, false, m.name)], m.name).toBeTruthy();
    if (hasSide(0, m.name)) expect(files[drawingOf(0, true, m.name)], m.name).toBeTruthy();
  }
});

it("draws from the side every button that is picked there", () => {
  const withSide = [0xc098, 0xc08b, 0xc088, 0xc094, 0xc09a, 0xc09b, 0xc0a0, 0xc085, 0xc0a7, 0x40b1, 0xc08f, 0xc086, 0x4074, 0xc07e, 0x4085, 0x406c, 0xc08e, 0xc097];
  for (const id of withSide) {
    expect(sideButtons(id), id.toString(16)).toContain(3);
    for (const button of sideButtons(id)) expect(files[drawingOf(id, true)], id.toString(16)).toContain(`id="button${button}"`);
  }
});

it("syncs logo and DPI indicator cycle animation on wired G502 HERO with a single masked fill and honours individual brightness", async () => {
  const lights = profileLights(G502_HERO, g502Zones, [
    { mode: "cycle", period_ms: 5000, brightness: 0 },
    { mode: "cycle", period_ms: 5000, brightness: 50 },
  ]);
  const { container } = render(MouseDrawing, { props: { productId: G502_HERO, lights } });

  await waitFor(() => {
    expect(container.querySelector("mask.cycle-sync-mask .m-logo")).toBeTruthy();
    expect(container.querySelector("mask.cycle-sync-mask .m-light")).toBeTruthy();
    expect(container.querySelector("g.glow rect.cycle-sync-fill")).toBeTruthy();
  });

  const svg = container.querySelector("svg")!;
  const glow = container.querySelector<SVGGElement>("g.glow")!;
  const mask = svg.querySelector<SVGMaskElement>("defs mask.cycle-sync-mask")!;
  const fills = glow.querySelectorAll<SVGRectElement>("rect.cycle-sync-fill");

  expect(svg.style.getPropertyValue("--logo")).toBe("");
  expect(svg.style.getPropertyValue("--light")).toBe("");
  expect(glow.classList.contains("cycle-sync")).toBe(true);
  expect(glow.classList.contains("cycle-logo")).toBe(false);
  expect(glow.classList.contains("cycle-main")).toBe(false);
  expect(glow.querySelector(".m-logo")).toBeNull();
  expect(glow.querySelector(".m-light")).toBeNull();
  expect(svg.querySelector("stop.cycle-sync-stop")).toBeNull();

  expect(fills).toHaveLength(1);
  const fill = fills[0];
  expect(mask.id).toBeTruthy();
  expect(mask.getAttribute("maskUnits")).toBe("userSpaceOnUse");
  expect(mask.getAttribute("maskContentUnits")).toBe("userSpaceOnUse");
  expect(mask.getAttribute("x")).toBe("0");
  expect(mask.getAttribute("y")).toBe("0");
  expect(mask.getAttribute("width")).toBe(svg.getAttribute("width"));
  expect(mask.getAttribute("height")).toBe(svg.getAttribute("height"));
  expect(mask.style.getPropertyValue("--main-cycle-opacity")).toBe("1");
  expect(mask.style.getPropertyValue("--logo-cycle-opacity")).toBe("0.5");

  expect(fill.getAttribute("x")).toBe("0");
  expect(fill.getAttribute("y")).toBe("0");
  expect(fill.getAttribute("width")).toBe(svg.getAttribute("width"));
  expect(fill.getAttribute("height")).toBe(svg.getAttribute("height"));
  expect(fill.getAttribute("pointer-events")).toBe("none");
  expect(fill.getAttribute("mask")).toBe(`url(#${mask.id})`);
  expect(fill.style.getPropertyValue("--cycle-period")).toBe("5000ms");
});

it("runs independent periods and toggles cleanly between independent and synced cycle modes", async () => {
  const independent = profileLights(G502_HERO, g502Zones, [
    { mode: "cycle", period_ms: 3000, brightness: 25 },
    { mode: "cycle", period_ms: 8000, brightness: 80 },
  ]);
  const { container, rerender } = render(MouseDrawing, { props: { productId: G502_HERO, lights: independent } });

  await waitFor(() => expect(container.querySelector(".glow .m-logo")).toBeTruthy());

  let glow = container.querySelector<SVGGElement>("g.glow")!;
  expect(glow.classList.contains("cycle-sync")).toBe(false);
  expect(glow.classList.contains("cycle-logo")).toBe(true);
  expect(glow.classList.contains("cycle-main")).toBe(true);
  expect(container.querySelector("mask.cycle-sync-mask")).toBeNull();
  expect(container.querySelector("rect.cycle-sync-fill")).toBeNull();
  expect(glow.querySelector(".m-logo")).toBeTruthy();
  expect(glow.querySelector(".m-light")).toBeTruthy();
  expect(glow.style.getPropertyValue("--main-cycle-period")).toBe("3000ms");
  expect(glow.style.getPropertyValue("--logo-cycle-period")).toBe("8000ms");
  expect(glow.style.getPropertyValue("--main-cycle-opacity")).toBe("0.25");
  expect(glow.style.getPropertyValue("--logo-cycle-opacity")).toBe("0.8");

  const synced = profileLights(G502_HERO, g502Zones, [
    { mode: "cycle", period_ms: 4500, brightness: 40 },
    { mode: "cycle", period_ms: 4500, brightness: 90 },
  ]);
  await rerender({ productId: G502_HERO, lights: synced });

  glow = container.querySelector<SVGGElement>("g.glow")!;
  const mask = container.querySelector<SVGMaskElement>("mask.cycle-sync-mask")!;
  const fill = glow.querySelector<SVGRectElement>("rect.cycle-sync-fill")!;
  expect(glow.classList.contains("cycle-sync")).toBe(true);
  expect(glow.classList.contains("cycle-logo")).toBe(false);
  expect(glow.classList.contains("cycle-main")).toBe(false);
  expect(glow.querySelector(".m-logo")).toBeNull();
  expect(glow.querySelector(".m-light")).toBeNull();
  expect(mask.querySelector(".m-logo")).toBeTruthy();
  expect(mask.querySelector(".m-light")).toBeTruthy();
  expect(mask.style.getPropertyValue("--main-cycle-opacity")).toBe("0.4");
  expect(mask.style.getPropertyValue("--logo-cycle-opacity")).toBe("0.9");
  expect(fill.getAttribute("mask")).toBe(`url(#${mask.id})`);
  expect(fill.style.getPropertyValue("--cycle-period")).toBe("4500ms");

  await rerender({ productId: G502_HERO, lights: independent });

  glow = container.querySelector<SVGGElement>("g.glow")!;
  expect(glow.classList.contains("cycle-sync")).toBe(false);
  expect(glow.classList.contains("cycle-logo")).toBe(true);
  expect(glow.classList.contains("cycle-main")).toBe(true);
  expect(container.querySelector("mask.cycle-sync-mask")).toBeNull();
  expect(container.querySelector("rect.cycle-sync-fill")).toBeNull();
  expect(glow.querySelector(".m-logo")).toBeTruthy();
  expect(glow.querySelector(".m-light")).toBeTruthy();
  expect(glow.style.getPropertyValue("--main-cycle-period")).toBe("3000ms");
  expect(glow.style.getPropertyValue("--logo-cycle-period")).toBe("8000ms");
});

it("leaves fixed and off zones unchanged when mixed with a cycling zone on wired G502 HERO", async () => {
  const mixed = profileLights(G502_HERO, g502Zones, [
    { mode: "fixed", color: "#00ff00" },
    { mode: "cycle", period_ms: 4000, brightness: 60 },
  ]);
  const { container, rerender } = render(MouseDrawing, { props: { productId: G502_HERO, lights: mixed } });

  await waitFor(() => expect(container.querySelector(".glow .m-logo")).toBeTruthy());

  const svg = container.querySelector("svg")!;
  let glow = container.querySelector<SVGGElement>("g.glow")!;
  expect(svg.style.getPropertyValue("--light")).toBe("#00ff00");
  expect(svg.style.getPropertyValue("--logo")).toBe("");
  expect(glow.classList.contains("cycle-sync")).toBe(false);
  expect(glow.classList.contains("cycle-logo")).toBe(true);
  expect(glow.classList.contains("cycle-main")).toBe(false);
  expect(container.querySelector("mask.cycle-sync-mask")).toBeNull();
  expect(container.querySelector("rect.cycle-sync-fill")).toBeNull();
  expect(glow.style.getPropertyValue("--logo-cycle-period")).toBe("4000ms");
  expect(glow.style.getPropertyValue("--logo-cycle-opacity")).toBe("0.6");
  expect(glow.style.getPropertyValue("--main-cycle-period")).toBe("");

  const withOff = profileLights(G502_HERO, g502Zones, [
    { mode: "cycle", period_ms: 6000, brightness: 70 },
    { mode: "off" },
  ]);
  await rerender({ productId: G502_HERO, lights: withOff });
  glow = container.querySelector<SVGGElement>("g.glow")!;
  expect(svg.style.getPropertyValue("--light")).toBe("");
  expect(svg.style.getPropertyValue("--logo")).toBe("");
  expect(glow.classList.contains("cycle-sync")).toBe(false);
  expect(glow.classList.contains("cycle-logo")).toBe(false);
  expect(glow.classList.contains("cycle-main")).toBe(true);
  expect(container.querySelector("mask.cycle-sync-mask")).toBeNull();
  expect(container.querySelector("rect.cycle-sync-fill")).toBeNull();
  expect(glow.style.getPropertyValue("--main-cycle-period")).toBe("6000ms");
  expect(glow.style.getPropertyValue("--main-cycle-opacity")).toBe("0.7");
  expect(glow.style.getPropertyValue("--logo-cycle-period")).toBe("");
});

it("does not bleed cycle animation to other mice or other SVG instances", async () => {
  const wiredCycle = profileLights(G502_HERO, g502Zones, [
    { mode: "cycle", period_ms: 5000, brightness: 100 },
    { mode: "cycle", period_ms: 5000, brightness: 100 },
  ]);
  const wirelessCycle = profileLights(G502_HERO_WIRELESS, g502Zones, [
    { mode: "cycle", period_ms: 5000, brightness: 100 },
    { mode: "fixed", color: "#0000ff" },
  ]);
  const wiredFixed = profileLights(G502_HERO, g502Zones, [
    { mode: "fixed", color: "#ff0000" },
    { mode: "off" },
  ]);

  const hero = render(MouseDrawing, { props: { productId: G502_HERO, lights: wiredCycle } });
  const wireless = render(MouseDrawing, { props: { productId: G502_HERO_WIRELESS, lights: wirelessCycle } });
  const otherInstance = render(MouseDrawing, { props: { productId: G502_HERO, lights: wiredFixed } });
  // Even if cycle metadata is manually passed to another productId, it must not animate.
  const guarded = render(MouseDrawing, { props: { productId: G502_HERO_WIRELESS, lights: wiredCycle } });

  await waitFor(() => {
    expect(hero.container.querySelector("mask.cycle-sync-mask .m-logo")).toBeTruthy();
    expect(hero.container.querySelector("g.glow rect.cycle-sync-fill")).toBeTruthy();
    expect(wireless.container.querySelector(".glow .m-logo")).toBeTruthy();
    expect(otherInstance.container.querySelector(".glow .m-light")).toBeTruthy();
  });

  expect(hero.container.querySelector("g.glow")!.classList.contains("cycle-sync")).toBe(true);

  const wirelessSvg = wireless.container.querySelector("svg")!;
  const wirelessGlow = wireless.container.querySelector<SVGGElement>("g.glow")!;
  expect(wirelessSvg.style.getPropertyValue("--logo")).toBe("url(#mouse-cycle)");
  expect(wirelessSvg.style.getPropertyValue("--light")).toBe("#0000ff");
  expect(wirelessGlow.classList.contains("cycle-sync")).toBe(false);
  expect(wirelessGlow.classList.contains("cycle-logo")).toBe(false);
  expect(wirelessGlow.classList.contains("cycle-main")).toBe(false);
  expect(wireless.container.querySelector("mask.cycle-sync-mask")).toBeNull();
  expect(wireless.container.querySelector("rect.cycle-sync-fill")).toBeNull();

  const otherGlow = otherInstance.container.querySelector<SVGGElement>("g.glow")!;
  expect(otherGlow.classList.contains("cycle-sync")).toBe(false);
  expect(otherGlow.classList.contains("cycle-logo")).toBe(false);
  expect(otherGlow.classList.contains("cycle-main")).toBe(false);
  expect(otherInstance.container.querySelector("mask.cycle-sync-mask")).toBeNull();
  expect(otherInstance.container.querySelector("rect.cycle-sync-fill")).toBeNull();

  expect(guarded.container.querySelector("g.glow")).toBeNull();
  expect(guarded.container.querySelector("mask.cycle-sync-mask")).toBeNull();
});

it("defines a pure linear CSS RGB hue cycle with prefers-reduced-motion fallback and no timers", () => {
  expect(mouseDrawingSource).toContain("@keyframes mouse-rgb-cycle");
  expect(mouseDrawingSource).not.toContain("@keyframes mouse-rgb-cycle-stop");
  expect(mouseDrawingSource).toMatch(/\.cycle-sync-fill\s*\{[^}]*fill:\s*currentColor;/);
  expect(mouseDrawingSource).toMatch(/0%\s*\{\s*color:\s*#ff0000;\s*\}/);
  expect(mouseDrawingSource).toMatch(/16\.6667%\s*\{\s*color:\s*#ffff00;\s*\}/);
  expect(mouseDrawingSource).toMatch(/33\.3333%\s*\{\s*color:\s*#00ff00;\s*\}/);
  expect(mouseDrawingSource).toMatch(/50%\s*\{\s*color:\s*#00ffff;\s*\}/);
  expect(mouseDrawingSource).toMatch(/66\.6667%\s*\{\s*color:\s*#0000ff;\s*\}/);
  expect(mouseDrawingSource).toMatch(/83\.3333%\s*\{\s*color:\s*#ff00ff;\s*\}/);
  expect(mouseDrawingSource).toMatch(/100%\s*\{\s*color:\s*#ff0000;\s*\}/);
  expect(mouseDrawingSource).toContain("linear infinite");
  expect(mouseDrawingSource).toContain("@media (prefers-reduced-motion: reduce)");
  expect(mouseDrawingSource).toContain("animation: none");
  expect(mouseDrawingSource).not.toContain(".cycle-sync-fill { fill: url(#mouse-cycle); }");
  expect(mouseDrawingSource).toContain("url(#mouse-cycle)");
  expect(mouseDrawingSource).not.toMatch(/setInterval|setTimeout|requestAnimationFrame/);
});

it("applies calibrated duration and red phase alignment on syncedCycle rect only", async () => {
  const synced = profileLights(G502_HERO, g502Zones, [
    { mode: "cycle", period_ms: 4000, brightness: 100 },
    { mode: "cycle", period_ms: 4000, brightness: 100 },
  ]);
  const { container, rerender } = render(MouseDrawing, { props: { productId: G502_HERO, lights: synced } });

  await waitFor(() => expect(container.querySelector("g.glow rect.cycle-sync-fill")).toBeTruthy());
  const fill = container.querySelector<SVGRectElement>("g.glow rect.cycle-sync-fill")!;
  expect(fill.style.getPropertyValue("--cycle-period")).toBe("4000ms");

  const animation = { currentTime: 1234 };
  fill.getAnimations = vi.fn(() => [animation as unknown as Animation]);

  // First tap aligns phase to red (currentTime = 0) while keeping nominal period.
  tapCycleRed(4000, 1000);
  await waitFor(() => expect(animation.currentTime).toBe(0));
  expect(fill.style.getPropertyValue("--cycle-period")).toBe("4000ms");

  // Second tap updates synced rect period to calibrated duration and re-aligns to red.
  animation.currentTime = 987;
  tapCycleRed(4000, 6400);
  await waitFor(() => {
    expect(fill.style.getPropertyValue("--cycle-period")).toBe("5400ms");
    expect(animation.currentTime).toBe(0);
  });

  // Independent cycle zones are not affected by synced calibration.
  const independent = profileLights(G502_HERO, g502Zones, [
    { mode: "cycle", period_ms: 4000, brightness: 100 },
    { mode: "cycle", period_ms: 6000, brightness: 100 },
  ]);
  await rerender({ productId: G502_HERO, lights: independent });
  const glow = container.querySelector<SVGGElement>("g.glow")!;
  expect(glow.style.getPropertyValue("--main-cycle-period")).toBe("4000ms");
  expect(glow.style.getPropertyValue("--logo-cycle-period")).toBe("6000ms");

  // Reset restores nominal period on synced rect.
  await rerender({ productId: G502_HERO, lights: synced });
  resetCycleCalibration(4000);
  await waitFor(() => {
    const nextFill = container.querySelector<SVGRectElement>("g.glow rect.cycle-sync-fill")!;
    expect(nextFill.style.getPropertyValue("--cycle-period")).toBe("4000ms");
  });
});
