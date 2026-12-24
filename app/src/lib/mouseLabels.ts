// Where the label of each button goes beside the drawing of a mouse (components/MouseDrawing.svelte).
export const WIDTH = 316;
export const HEIGHT = 420;
const GAP = 56;

export interface Point { x: number; y: number }
export interface Spot { button: number; side: "left" | "right"; y: number; at: Point | null }

/**
 * Half of the buttons on each side, as near to their button as the labels fit without touching.
 * With `only`, just those, all on the left: the mouse seen from that side.
 */
export function place(points: (Point | null)[], only?: number[]): Spot[] {
  const all = points.map((at, button) => ({ button, at })).filter((s) => !only || only.includes(s.button));
  const byX = [...all].sort((a, b) => (a.at?.x ?? WIDTH) - (b.at?.x ?? WIDTH));
  const half = only ? all.length : Math.ceil(all.length / 2);
  return (["left", "right"] as const).flatMap((side) => {
    const own = (side === "left" ? byX.slice(0, half) : byX.slice(half)).sort((a, b) => (a.at?.y ?? HEIGHT) - (b.at?.y ?? HEIGHT));
    const ys: number[] = [];
    own.forEach((s, i) => ys.push(Math.max(s.at?.y ?? 0, i ? ys[i - 1] + GAP : GAP / 2)));
    for (let i = ys.length - 1, limit = Math.max(HEIGHT, ys.length * GAP) - GAP / 2; i >= 0; i--, limit -= GAP) ys[i] = Math.min(ys[i], limit);
    return own.map((s, i) => ({ ...s, side, y: ys[i] }));
  });
}
