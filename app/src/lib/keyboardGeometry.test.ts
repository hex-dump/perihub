import { describe, expect, it } from "vitest";
import type { Physical } from "./api";
import { FORM_FACTORS } from "./keyboardFormFactor";
import { FN_KEY, capRects, capsBounds, fnTakesWin, keyboardCaps, neighbour, standardCaps } from "./keyboardGeometry";
import { capLegend, layoutCaps, type KeyCap } from "./keys";

const SHAPES: Physical[] = ["ansi", "iso", "jis", "abnt", "mixed"];

function overlaps(caps: KeyCap[]): string[] {
  const rects = caps.flatMap((c) => capRects(c).map((r) => ({ ...r, usage: c.usage })));
  const found: string[] = [];
  for (const [i, a] of rects.entries()) {
    for (const b of rects.slice(i + 1)) {
      if (a.usage === b.usage) continue;
      const apart = a.x + a.w <= b.x + 1e-9 || b.x + b.w <= a.x + 1e-9 || a.y + a.h <= b.y + 1e-9 || b.y + b.h <= a.y + 1e-9;
      if (!apart) found.push(`${a.usage.toString(16)}/${b.usage.toString(16)}`);
    }
  }
  return found;
}

describe("standard keyboards", () => {
  it("never overlap, keep every key once and stay on their board, in every size and shape", () => {
    for (const size of FORM_FACTORS) {
      for (const shape of SHAPES) {
        const caps = standardCaps(size, shape);
        const name = `${size} ${shape}`;
        expect(new Set(caps.map((c) => c.usage)).size, name).toBe(caps.length);
        expect(overlaps(caps), name).toEqual([]);
        for (const c of caps) expect(c.x - (c.lip ?? 0), name).toBeGreaterThanOrEqual(0);
      }
    }
  });

  it("have the usual number of keys", () => {
    const count = (shape: Physical) => FORM_FACTORS.map((size) => standardCaps(size, shape).length);
    // 60%, 65%, 75%, TKL, 96%, full size.
    expect(count("ansi")).toEqual([61, 68, 83, 87, 100, 104]);
    expect(count("iso")).toEqual([62, 69, 84, 88, 101, 105]);
    expect(count("abnt")).toEqual([63, 70, 85, 89, 103, 107]);
    expect(count("jis")).toEqual([66, 73, 88, 92, 105, 109]);
  });

  it("are as wide as their size, every row reaching the edge", () => {
    const widths = FORM_FACTORS.map((size) => capsBounds(standardCaps(size, "iso")).width);
    expect(widths).toEqual([15, 16, 16, 18.25, 19, 22.5]);
    for (const size of FORM_FACTORS) {
      for (const shape of SHAPES) {
        // The typing block of 60%, TKL and full size boards is 15 units wide; a 65% or 75% board is 16 on every row.
        const edge = size === "65" || size === "75" ? 16 : 15;
        const caps = standardCaps(size, shape).filter((c) => c.x < edge);
        for (const y of new Set(caps.map((c) => c.y))) {
          const row = caps.filter((c) => c.y <= y && c.y + c.h > y);
          expect(Math.max(...row.map((c) => c.x + c.w)), `${size} ${shape} row ${y}`).toBe(edge);
        }
      }
    }
  });

  it("put the keys of each shape where they belong", () => {
    const has = (size: (typeof FORM_FACTORS)[number], shape: Physical, usage: number) => standardCaps(size, shape).some((c) => c.usage === usage);
    expect(has("tkl", "ansi", 0x31)).toBe(true);
    expect(has("tkl", "iso", 0x31)).toBe(false);
    expect(has("tkl", "iso", 0x64)).toBe(true);
    expect(has("100", "abnt", 0x85)).toBe(true);
    expect(has("100", "abnt", 0x87)).toBe(true);
    for (const usage of [0x87, 0x88, 0x89, 0x8a, 0x8b]) expect(has("60", "jis", usage)).toBe(true);
    expect(has("60", "ansi", 0x29)).toBe(true);
    expect(has("60", "ansi", 0x35)).toBe(false);
    expect(has("60", "ansi", FN_KEY)).toBe(true);
    expect(has("100", "ansi", FN_KEY)).toBe(false);
    expect(has("100", "ansi", 0xe7)).toBe(true);
    const enter = standardCaps("tkl", "iso").find((c) => c.usage === 0x28)!;
    expect([enter.h, enter.lip]).toEqual([2, 0.25]);
  });

  it("draw Fn in the place of the right Win key when the keyboard's map says so (#218)", () => {
    const usages = (fnForWin: boolean) => standardCaps("tkl", "ansi", fnForWin).map((c) => c.usage);
    expect(usages(false)).toContain(0xe7);
    expect(usages(true)).toContain(FN_KEY);
    expect(usages(true)).not.toContain(0xe7);
    expect(usages(true).length).toBe(usages(false).length);
    const win = standardCaps("tkl", "ansi").find((c) => c.usage === 0xe7)!;
    const fn = standardCaps("tkl", "ansi", true).find((c) => c.usage === FN_KEY)!;
    expect([fn.x, fn.y, fn.w]).toEqual([win.x, win.y, win.w]);
    expect(keyboardCaps("tkl", "iso", undefined, true).some((c) => c.usage === FN_KEY)).toBe(true);
    expect(fnTakesWin([0x04, FN_KEY])).toBe(true);
    expect(fnTakesWin([0x04, FN_KEY, 0xe7])).toBe(false);
    expect(fnTakesWin([0x04])).toBe(false);
  });

  it("keep the Apex 3 TKL's own drawing", () => {
    for (const shape of SHAPES) expect(keyboardCaps("tkl", shape, "apex3tkl")).toBe(layoutCaps(shape));
    expect(keyboardCaps("100", "ansi", "apex3tkl").length).toBe(104);
    expect(overlaps(layoutCaps("iso"))).toEqual([]);
  });

  it("print keycap legends as real keycaps do", () => {
    expect(capLegend(0xe5, "us", "ansi")).toBe("Shift");
    expect(capLegend(0xe6, "it", "iso")).toBe("Alt Gr");
    expect(capLegend(0x5f, "us", "ansi")).toBe("7");
    expect(capLegend(0x53, "us", "ansi")).toBe("Num");
    expect(capLegend(FN_KEY, "us", "ansi")).toBe("Fn");
  });
});

describe("moving between keys with the arrow keys", () => {
  const caps = standardCaps("tkl", "ansi");
  const key = (usage: number) => caps.find((c) => c.usage === usage)!;
  const iso = standardCaps("tkl", "iso");

  it("stays on the row left and right, and goes to the nearest key up and down", () => {
    expect(neighbour(caps, key(0x04), "right")?.usage).toBe(0x16); // A → S
    expect(neighbour(caps, key(0x04), "left")?.usage).toBe(0x39); // A → Caps Lock
    expect(neighbour(caps, key(0x04), "up")?.usage).toBe(0x14); // A → Q
    expect(neighbour(caps, key(0x04), "down")?.usage).toBe(0x1d); // A → Z
    // The two-row Enter is reached from the home row too.
    expect(neighbour(iso, iso.find((c) => c.usage === 0x32)!, "right")?.usage).toBe(0x28);
    expect(neighbour(iso, iso.find((c) => c.usage === 0x30)!, "right")?.usage).toBe(0x28);
    expect(neighbour(caps, key(0x29), "left")).toBeNull();
  });
});

describe("ANSI + ISO", () => {
  it("has ISO's two-row Enter and ANSI's wide left Shift, with no key beside it", () => {
    for (const caps of [standardCaps("tkl", "mixed"), layoutCaps("mixed")]) {
      const at = (usage: number) => caps.find((c) => c.usage === usage);
      expect(at(0x28)?.lip).toBeGreaterThan(0);
      expect(at(0xe1)?.w).toBe(2.25);
      expect(at(0x32)).toBeDefined();
      expect([at(0x31), at(0x64)]).toEqual([undefined, undefined]);
    }
  });
});
