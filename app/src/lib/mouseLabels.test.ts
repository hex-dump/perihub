import { expect, it } from "vitest";
import { place } from "./mouseLabels";

it("keeps only the buttons of the side view, all on its left", () => {
  const spots = place([{ x: 9, y: 9 }, { x: 200, y: 300 }, null, { x: 90, y: 100 }], [1, 3]);
  expect(spots.map((s) => [s.button, s.side])).toEqual([[3, "left"], [1, "left"]]);
});

it("keeps labels apart, on the side of their button, also for buttons that are not drawn", () => {
  const spots = place([{ x: 100, y: 50 }, { x: 200, y: 50 }, { x: 40, y: 200 }, { x: 42, y: 210 }, { x: 45, y: 415 }, null]);
  expect(spots.map((s) => s.button).sort()).toEqual([0, 1, 2, 3, 4, 5]);
  expect(spots.find((s) => s.button === 2)!.side).toBe("left");
  for (const side of ["left", "right"]) {
    const ys = spots.filter((s) => s.side === side).map((s) => s.y);
    ys.slice(1).forEach((y, i) => expect(y - ys[i]).toBeGreaterThanOrEqual(56));
    expect(Math.min(...ys)).toBeGreaterThanOrEqual(28);
  }
});
