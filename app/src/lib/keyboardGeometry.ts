// Where the keys of a keyboard are, in key units (1 = the width of a letter key), for every size PeriHub draws
// (60%, 65%, 75%, TKL, 96%, full size) and every shape (ANSI, ISO, JIS, ABNT2, and ANSI + ISO: ISO's Enter with ANSI's left Shift). Rows are built from the standard
// physical layouts; the Apex 3 TKL keeps its own drawing (keys.ts), which has no Print Screen, Scroll Lock and
// Pause and has a SteelSeries key in its bottom row.
import type { Physical } from "./api";
import type { FormFactor } from "./keyboardFormFactor";
import { LETTERS_BOTTOM, LETTERS_HOME, LETTERS_TOP, layoutCaps, type KeyCap } from "./keys";

/** The Fn key: it sends nothing to the computer, so it has no HID usage; PeriHub names it by this number. */
export const FN_KEY = 0xf1;

/** A keyboard whose own drawing PeriHub has. */
export type Variant = "apex3tkl";

type Item = number | [usage: number, width: number] | { gap: number };

function row(y: number, items: Item[], startX = 0): KeyCap[] {
  const caps: KeyCap[] = [];
  let x = startX;
  for (const item of items) {
    if (typeof item === "number") {
      caps.push({ usage: item, x, y, w: 1, h: 1 });
      x += 1;
    } else if (Array.isArray(item)) {
      caps.push({ usage: item[0], x, y, w: item[1], h: 1 });
      x += item[1];
    } else {
      x += item.gap;
    }
  }
  return caps;
}

const F = (n: number) => 0x3a + n - 1;
const DIGITS = [0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27];
const [CTRL, SHIFT, ALT, WIN, R_CTRL, R_SHIFT, R_ALT, R_WIN] = [0xe0, 0xe1, 0xe2, 0xe3, 0xe4, 0xe5, 0xe6, 0xe7];
const MENU = 0x65;
const [INS, HOME, PGUP, DEL, END, PGDN] = [0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e];
const [RIGHT, LEFT, DOWN, UP] = [0x4f, 0x50, 0x51, 0x52];
/** JIS: 無変換, 変換, かな. */
const [MUHENKAN, HENKAN, KANA] = [0x8b, 0x8a, 0x88];

/** The five rows of the typing block, 15 units wide, top at `top`. `compact`: the right Shift leaves room for
 * an arrow column (65% and 75%). `escFirst`: Esc in the place of the grave key (60% and 65%). `mods`: the
 * bottom row, from the left Ctrl to the right Ctrl, the Space filling what is left of `bottomWidth`. */
function typingBlock(physical: Physical, top: number, opts: { compact: boolean; escFirst: boolean; bottomWidth: number; fnRow: boolean }): KeyCap[] {
  const { compact, escFirst, bottomWidth, fnRow } = opts;
  const first = escFirst ? 0x29 : 0x35;
  const jis = physical === "jis";
  const caps: KeyCap[] = [];
  // Numbers: JIS has ¥ before a one-unit Backspace.
  caps.push(...row(top, jis ? [first, ...DIGITS, 0x2d, 0x2e, 0x89, 0x2a] : [first, ...DIGITS, 0x2d, 0x2e, [0x2a, 2]]));
  // Top letters, and the Enter of every shape but ANSI, two rows tall.
  if (physical === "ansi") {
    caps.push(...row(top + 1, [[0x2b, 1.5], ...LETTERS_TOP, [0x31, 1.5]]));
    caps.push(...row(top + 2, [[0x39, 1.75], ...LETTERS_HOME, [0x28, 2.25]]));
  } else {
    caps.push(...row(top + 1, [[0x2b, 1.5], ...LETTERS_TOP]));
    caps.push({ usage: 0x28, x: 13.75, y: top + 1, w: 1.25, h: 2, lip: 0.25 });
    caps.push(...row(top + 2, [[0x39, 1.75], ...LETTERS_HOME, 0x32]));
  }
  // Shift row: ISO and ABNT2 add a key after the left Shift, JIS and ABNT2 one before the right Shift.
  const right = compact ? 1.75 : 2.75;
  const shiftRows: Record<Physical, Item[]> = {
    ansi: [[SHIFT, 2.25], ...LETTERS_BOTTOM, [R_SHIFT, right]],
    iso: [[SHIFT, 1.25], 0x64, ...LETTERS_BOTTOM, [R_SHIFT, right]],
    mixed: [[SHIFT, 2.25], ...LETTERS_BOTTOM, [R_SHIFT, right]],
    abnt: compact
      ? [[SHIFT, 1], 0x64, ...LETTERS_BOTTOM, 0x87, [R_SHIFT, 1]]
      : [[SHIFT, 1.25], 0x64, ...LETTERS_BOTTOM, 0x87, [R_SHIFT, right - 1]],
    jis: compact
      ? [[SHIFT, 1.75], ...LETTERS_BOTTOM, 0x87, [R_SHIFT, 1.25]]
      : [[SHIFT, 2.25], ...LETTERS_BOTTOM, 0x87, [R_SHIFT, right - 1]],
  };
  caps.push(...row(top + 3, shiftRows[physical]));
  // Bottom row: three modifiers, Space, and the right-hand ones; JIS puts 無変換 before Space and 変換, かな after it.
  const rightMods: Item[] = compact
    ? [[R_ALT, 1], [FN_KEY, 1], [R_CTRL, 1]]
    : [[R_ALT, 1.25], [fnRow ? R_WIN : FN_KEY, 1.25], [MENU, 1.25], [R_CTRL, 1.25]];
  const left: Item[] = [[CTRL, 1.25], [WIN, 1.25], [ALT, 1.25], ...(jis ? [MUHENKAN] : [])];
  const after: Item[] = [...(jis ? [HENKAN, KANA] : []), ...rightMods];
  const width = (items: Item[]) => items.reduce<number>((sum, i) => sum + (typeof i === "number" ? 1 : Array.isArray(i) ? i[1] : i.gap), 0);
  const space = bottomWidth - width(left) - width(after);
  caps.push(...row(top + 4, [...left, [0x2c, space], ...after]));
  return caps;
}

/** The function row of a TKL or a full-size board: Esc, three groups of four, then Print Screen, Scroll Lock, Pause. */
const FUNCTION_ROW: Item[] = [0x29, { gap: 1 }, F(1), F(2), F(3), F(4), { gap: 0.5 }, F(5), F(6), F(7), F(8), { gap: 0.5 },
  F(9), F(10), F(11), F(12), { gap: 0.25 }, 0x46, 0x47, 0x48];

/** The navigation block and the arrows of a TKL, right of the typing block, from row `top`. */
function navigation(top: number): KeyCap[] {
  return [
    ...row(top, [INS, HOME, PGUP], 15.25),
    ...row(top + 1, [DEL, END, PGDN], 15.25),
    ...row(top + 3, [UP], 16.25),
    ...row(top + 4, [LEFT, DOWN, RIGHT], 15.25),
  ];
}

/** The keypad, from row `top`, at `x`. ABNT2 splits its Plus key and adds the keypad comma under it. A 96% has it
 * against the typing block, its 0 one unit wide beside the arrows. */
function keypad(top: number, physical: Physical, x = 18.5): KeyCap[] {
  const tight = x < 18.5;
  const abnt = physical === "abnt";
  return [
    ...row(top, [0x53, 0x54, 0x55, 0x56], x),
    ...row(top + 1, [0x5f, 0x60, 0x61], x),
    { usage: 0x57, x: x + 3, y: top + 1, w: 1, h: abnt ? 1 : 2 },
    ...(abnt ? [{ usage: 0x85, x: x + 3, y: top + 2, w: 1, h: 1 }] : []),
    ...row(top + 2, [0x5c, 0x5d, 0x5e], x),
    ...row(top + 3, [0x59, 0x5a, 0x5b], x),
    { usage: 0x58, x: x + 3, y: top + 3, w: 1, h: 2 },
    ...(tight ? row(top + 4, [0x62, 0x63], x + 1) : row(top + 4, [[0x62, 2], 0x63], x)),
  ];
}

/** Every key of a standard board of this size and shape. */
export function standardCaps(size: FormFactor, physical: Physical, fnForWin = false): KeyCap[] {
  const caps = standardBoard(size, physical);
  // Many boards have Fn where the right Win key would be: draw it there, so it can be coloured and named.
  return fnForWin ? caps.map((c) => (c.usage === R_WIN ? { ...c, usage: FN_KEY } : c)) : caps;
}

/** True when a keyboard's keys (usages, with `FN_KEY` for Fn) name an Fn key but no right Win key: its Fn takes the
 * place the drawing gives the right Win key. */
export function fnTakesWin(usages: readonly number[]): boolean {
  return usages.includes(FN_KEY) && !usages.includes(R_WIN);
}

function standardBoard(size: FormFactor, physical: Physical): KeyCap[] {
  switch (size) {
    case "60":
      return typingBlock(physical, 0, { compact: false, escFirst: true, bottomWidth: 15, fnRow: false });
    case "65":
      return [
        ...typingBlock(physical, 0, { compact: true, escFirst: true, bottomWidth: 13, fnRow: false }),
        ...row(0, [DEL], 15),
        ...row(1, [PGUP], 15),
        ...row(2, [PGDN], 15),
        ...row(3, [UP, END], 14),
        ...row(4, [LEFT, DOWN, RIGHT], 13),
      ];
    case "75":
      return [
        ...row(0, [0x29, { gap: 0.25 }, F(1), F(2), F(3), F(4), { gap: 0.25 }, F(5), F(6), F(7), F(8), { gap: 0.25 },
          F(9), F(10), F(11), F(12), { gap: 0.25 }, 0x46, DEL]),
        ...typingBlock(physical, 1.25, { compact: true, escFirst: false, bottomWidth: 13, fnRow: false }),
        ...row(1.25, [HOME], 15),
        ...row(2.25, [PGUP], 15),
        ...row(3.25, [PGDN], 15),
        ...row(4.25, [UP, END], 14),
        ...row(5.25, [LEFT, DOWN, RIGHT], 13),
      ];
    case "96":
      return [
        ...row(0, [0x29, F(1), F(2), F(3), F(4), F(5), F(6), F(7), F(8), F(9), F(10), F(11), F(12), 0x46, DEL, HOME, END, PGUP, PGDN]),
        ...typingBlock(physical, 1.25, { compact: true, escFirst: false, bottomWidth: 13, fnRow: false }),
        ...row(4.25, [UP], 14),
        ...row(5.25, [LEFT, DOWN, RIGHT], 13),
        ...keypad(1.25, physical, 15),
      ];
    case "tkl":
    case "100":
      return [
        ...row(0, FUNCTION_ROW),
        ...typingBlock(physical, 1.25, { compact: false, escFirst: false, bottomWidth: 15, fnRow: true }),
        ...navigation(1.25),
        ...(size === "100" ? keypad(1.25, physical) : []),
      ];
  }
}

/** The keys to draw for a keyboard: its own drawing where PeriHub has one, else the standard board. */
export function keyboardCaps(size: FormFactor, physical: Physical, variant?: Variant, fnForWin = false): KeyCap[] {
  if (variant === "apex3tkl" && size === "tkl") return layoutCaps(physical);
  return standardCaps(size, physical, fnForWin);
}

/** The board's width and height in key units, from its keys (the Enter's lip included). */
export function capsBounds(caps: readonly KeyCap[]): { width: number; height: number } {
  let width = 0;
  let height = 0;
  for (const c of caps) {
    width = Math.max(width, c.x + c.w);
    height = Math.max(height, c.y + c.h);
  }
  return { width, height };
}

/** The rectangles a key covers: one, or two for an Enter with a lip. */
export function capRects(cap: KeyCap): { x: number; y: number; w: number; h: number }[] {
  const main = { x: cap.x, y: cap.y, w: cap.w, h: cap.h };
  return cap.lip ? [main, { x: cap.x - cap.lip, y: cap.y, w: cap.lip, h: 1 }] : [main];
}

export type Direction = "left" | "right" | "up" | "down";

/** The key next to `from` in a direction, for moving between keys with the arrow keys: the nearest key whose
 * centre lies that way, rows weighed more than columns so Left and Right stay on the row. */
export function neighbour(caps: readonly KeyCap[], from: KeyCap, direction: Direction): KeyCap | null {
  const cx = from.x + from.w / 2;
  const cy = from.y + 0.5;
  let best: KeyCap | null = null;
  let bestScore = Infinity;
  for (const cap of caps) {
    if (cap === from) continue;
    const x = cap.x + cap.w / 2;
    // A tall key (Enter, keypad Plus) is reached from either of its rows.
    const y = Math.max(cap.y + 0.5, Math.min(cy, cap.y + cap.h - 0.5));
    const dx = x - cx;
    const dy = y - cy;
    const along = direction === "left" ? -dx : direction === "right" ? dx : direction === "up" ? -dy : dy;
    const across = direction === "left" || direction === "right" ? Math.abs(dy) : Math.abs(dx);
    if (along <= 0.01) continue;
    if ((direction === "left" || direction === "right") && across > 0.6) continue;
    const score = along + across * 3;
    if (score < bestScore) {
      bestScore = score;
      best = cap;
    }
  }
  return best;
}
