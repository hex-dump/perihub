import { expect, it } from "vitest";
import { models } from "../../../site/catalog-index.json";
import { drawingOf, hasSide, nameOf, sideButtons } from "./MouseDrawing.svelte";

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
