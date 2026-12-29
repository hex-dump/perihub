import { describe, expect, it } from "vitest";
import { G502_HERO, G502_HERO_WIRELESS } from "./keys";
import { adjustPhysicalLedColor, srgbInverseTransfer, supportsPhysicalLedAdjustment } from "./ledColorAdjust";

describe("supportsPhysicalLedAdjustment", () => {
  it("matches wired G502 HERO (0xc08b) only", () => {
    expect(supportsPhysicalLedAdjustment({ product_id: G502_HERO, receiver: false, bluetooth: null })).toBe(true);
    expect(supportsPhysicalLedAdjustment({ product_id: G502_HERO, receiver: true, bluetooth: null })).toBe(false);
    expect(supportsPhysicalLedAdjustment({ product_id: G502_HERO, receiver: false, bluetooth: 0xb024 })).toBe(false);
    expect(supportsPhysicalLedAdjustment({ product_id: G502_HERO_WIRELESS, receiver: false, bluetooth: null })).toBe(false);
    expect(supportsPhysicalLedAdjustment({ product_id: 0xc08f, receiver: false, bluetooth: null })).toBe(false);
  });
});

describe("adjustPhysicalLedColor", () => {
  it("returns the exact raw color at 0% (and clamps negative amounts)", () => {
    expect(adjustPhysicalLedColor("#ff8040", 0)).toBe("#ff8040");
    expect(adjustPhysicalLedColor("#FF8040", 0)).toBe("#FF8040");
    expect(adjustPhysicalLedColor("#ff8040", -15)).toBe("#ff8040");
  });

  it("preserves black, primaries, secondaries, and neutral grays at any amount", () => {
    for (const hex of ["#000000", "#ff0000", "#00ff00", "#0000ff", "#ffff00", "#00ffff", "#ff00ff", "#ffffff", "#800000", "#7f7f7f"]) {
      expect(adjustPhysicalLedColor(hex, 50)).toBe(hex);
      expect(adjustPhysicalLedColor(hex, 100)).toBe(hex);
    }
  });

  it("preserves peak brightness while reducing washed-out midtones", () => {
    const parse = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

    // Full-brightness orange: red stays 255, green drops monotonically toward peak-normalized sRGB inverse transfer.
    const at50 = adjustPhysicalLedColor("#ff8000", 50);
    const at100 = adjustPhysicalLedColor("#ff8000", 100);
    const [r50, g50, b50] = parse(at50);
    const [r100, g100, b100] = parse(at100);
    const expectedG100 = Math.round(255 * srgbInverseTransfer(128 / 255));

    expect(r50).toBe(255);
    expect(r100).toBe(255);
    expect(b50).toBe(0);
    expect(b100).toBe(0);
    expect(g100).toBe(expectedG100);
    expect(g50).toBeLessThan(128);
    expect(g50).toBeGreaterThan(g100);

    // Dimmed color: peak channel (0x80 = 128) is preserved exactly.
    const dimmed100 = adjustPhysicalLedColor("#804020", 100);
    const [dr, dg, db] = parse(dimmed100);
    expect(Math.max(dr, dg, db)).toBe(0x80);
    expect(dr).toBe(0x80);
    expect(dg).toBe(Math.round(0x80 * srgbInverseTransfer(0x40 / 0x80)));
    expect(db).toBe(Math.round(0x80 * srgbInverseTransfer(0x20 / 0x80)));
  });

  it("clamps amounts above 100 and leaves invalid hex untouched", () => {
    expect(adjustPhysicalLedColor("#ff8000", 150)).toBe(adjustPhysicalLedColor("#ff8000", 100));
    expect(adjustPhysicalLedColor("not-a-color", 50)).toBe("not-a-color");
  });
});
