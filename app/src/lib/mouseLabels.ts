// Where the label of each button goes beside the drawing of a mouse (components/MouseDrawing.svelte).
export const WIDTH = 316;
export const HEIGHT = 420;
const GAP = 56;

export interface Point { x: number; y: number }
export interface Spot { button: number; side: "left" | "right"; y: number; at: Point | null }

/** How far a line runs straight from its label before it turns to the button. */
export const STUB = 18;

const turn = (a: Point, b: Point, c: Point) => Math.sign((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x));
const cross = (a: Point, b: Point, c: Point, d: Point) => turn(a, b, c) !== turn(a, b, d) && turn(c, d, a) !== turn(c, d, b);

/**
 * Half of the buttons on each side, as near to their button as the labels fit without touching, in the order
 * that crosses the fewest lines. With `only`, just those, all on the left: the mouse seen from that side.
 * `skip` leaves out the buttons of the other view, and `height` is the one of the drawing.
 */
export function place(points: (Point | null)[], only?: number[], skip: number[] = [], height = HEIGHT): Spot[] {
  const width = (WIDTH * height) / HEIGHT;
  const all = points.map((at, button) => ({ button, at })).filter((s) => (only ? only.includes(s.button) : !skip.includes(s.button)));
  type Own = typeof all;
  const byX = [...all].sort((a, b) => (a.at?.x ?? width) - (b.at?.x ?? width));
  const half = only ? all.length : Math.ceil(all.length / 2);

  const heights = (own: Own) => {
    const ys: number[] = [];
    own.forEach((s, i) => ys.push(Math.max(s.at?.y ?? 0, i ? ys[i - 1] + GAP : GAP / 2)));
    for (let i = ys.length - 1, limit = Math.max(height, ys.length * GAP) - GAP / 2; i >= 0; i--, limit -= GAP) ys[i] = Math.min(ys[i], limit);
    return ys;
  };
  const crossings = (own: Own, edge: number) => {
    const ys = heights(own);
    let n = 0;
    own.forEach((a, i) => own.slice(i + 1).forEach((b, j) => {
      if (a.at && b.at && cross({ x: edge, y: ys[i] }, a.at, { x: edge, y: ys[i + 1 + j] }, b.at)) n++;
    }));
    return n;
  };

  return (["left", "right"] as const).flatMap((side) => {
    let own = (side === "left" ? byX.slice(0, half) : byX.slice(half)).sort((a, b) => (a.at?.y ?? height) - (b.at?.y ?? height));
    const edge = side === "left" ? STUB : width - STUB;
    // Swap neighbours while that uncrosses lines.
    for (let better = true; better; ) {
      better = false;
      for (let i = 0; i + 1 < own.length; i++) {
        const swapped = [...own.slice(0, i), own[i + 1], own[i], ...own.slice(i + 2)];
        if (crossings(swapped, edge) < crossings(own, edge)) (own = swapped), (better = true);
      }
    }
    const ys = heights(own);
    return own.map((s, i) => ({ ...s, side, y: ys[i] }));
  });
}
