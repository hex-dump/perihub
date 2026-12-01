import { describe, expect, it } from "vitest";
import { detectFormFactor, formFactorLabel } from "./keyboardFormFactor";

describe("detectFormFactor", () => {
  it("detects form factor from catalog model names", () => {
    expect(detectFormFactor("SteelSeries Apex 3 TKL")).toBe("tkl");
    expect(detectFormFactor("Razer Huntsman Mini")).toBe("60");
    expect(detectFormFactor("Wraith W60")).toBe("60");
    expect(detectFormFactor("Razer BlackWidow V4 75%")).toBe("75");
    expect(detectFormFactor("Logitech PRO K/DA")).toBe("tkl");
    expect(detectFormFactor("SteelSeries Apex 7")).toBe("100");
    expect(detectFormFactor("Logitech G915 X LS")).toBe("100");
  });

  it("prefers reported HID key usages when provided", () => {
    // Includes NumLock / numpad keys -> 100%
    expect(detectFormFactor("Unknown", [0x04, 0x3a, 0x53, 0x59])).toBe("100");
    // F-row + full nav cluster (Ins..PgDn) without numpad -> TKL
    expect(detectFormFactor("Unknown", [0x04, 0x3a, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e])).toBe("tkl");
    // F-row with compact nav -> 75%
    expect(detectFormFactor("Unknown", [0x04, 0x3a, 0x4c])).toBe("75");
    // Alphas only -> 60%
    expect(detectFormFactor("Unknown", [0x04, 0x05, 0x28])).toBe("60");
  });

  it("formats readable labels", () => {
    expect(formFactorLabel("60")).toBe("60%");
    expect(formFactorLabel("75")).toBe("75%");
    expect(formFactorLabel("tkl")).toBe("TKL");
    expect(formFactorLabel("100")).toBe("100%");
  });
});
