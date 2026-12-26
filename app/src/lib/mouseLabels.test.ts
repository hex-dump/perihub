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

it("leaves the buttons of the other view out before sharing the labels between the two sides", () => {
  const spots = place([{ x: 90, y: 50 }, { x: 200, y: 50 }, { x: 150, y: 80 }, { x: 40, y: 200 }, { x: 40, y: 260 }, { x: 160, y: 90 }], undefined, [3, 4]);
  expect(spots.filter((s) => s.side === "left").map((s) => s.button)).toEqual([0, 2]);
  expect(spots.filter((s) => s.side === "right").map((s) => s.button)).toEqual([1, 5]);
});

it("orders the labels so that their lines do not cross", () => {
  // The wheel and its tilt to the right, as on a G502: by height alone the two lines cross.
  const spots = place([{ x: 60, y: 60 }, { x: 80, y: 90 }, { x: 205, y: 100 }, { x: 170, y: 104 }]);
  const [first, second] = spots.filter((s) => s.side === "right");
  const slope = (s: typeof first) => (s.y - s.at!.y) / (298 - s.at!.x);
  expect(first.y).toBeLessThan(second.y);
  // At the x of the nearer button, its own line starts on the same side of the other one as its label is.
  const [near, far] = first.at!.x > second.at!.x ? [first, second] : [second, first];
  const farY = far.at!.y + slope(far) * (near.at!.x - far.at!.x);
  expect(Math.sign(near.at!.y - farY)).toBe(Math.sign(near.y - far.y));
});
