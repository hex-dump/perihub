import { expect, it } from "vitest";
import { drawingOf, sideButtons } from "./MouseDrawing.svelte";

const files = import.meta.glob<string>("../assets/mice/*.svg", { query: "?raw", import: "default", eager: true });

it("draws from the side every button that is picked there", () => {
  const withSide = [0xc098, 0xc08b, 0xc088, 0xc094, 0xc09a, 0xc09b, 0xc0a0, 0xc085, 0xc0a7, 0x40b1, 0xc08f, 0xc086];
  for (const id of withSide) {
    expect(sideButtons(id), id.toString(16)).toContain(3);
    for (const button of sideButtons(id)) expect(files[drawingOf(id, true)], id.toString(16)).toContain(`id="button${button}"`);
  }
});

it("draws a plain mouse from above for a model without a drawing", () => {
  expect(files[drawingOf(0, false)]).toContain("<svg");
  expect(sideButtons(0)).toEqual([]);
});
