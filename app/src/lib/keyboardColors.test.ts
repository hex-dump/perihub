import { describe, expect, it } from "vitest";
import type { KeyAction, PeripheralLimits } from "./api";
import { isOff, ledByUsage, logitechKeyUsage, logitechLayoutKey, logitechSize, peripheralSize, usageOfAction, usagesOf } from "./keyboardColors";
import { standardCaps } from "./keyboardGeometry";

const key = (usage: number): KeyAction => ({ type: "key", usage });

describe("the key each LED lights", () => {
  it("is named by a key's usage or a modifier's bit, nothing else", () => {
    expect(usageOfAction(key(0x04))).toBe(0x04);
    expect(usageOfAction(key(0))).toBeNull();
    expect(usageOfAction({ type: "modifier", bit: 0x01 })).toBe(0xe0);
    expect(usageOfAction({ type: "modifier", bit: 0x20 })).toBe(0xe5);
    expect(usageOfAction({ type: "modifier", bit: 0x03 })).toBeNull();
    expect(usageOfAction({ type: "media", usage: 0xcd })).toBeNull();
    expect(usageOfAction({ type: "fn" })).toBe(0xf1);
    expect(usageOfAction(null)).toBeNull();
  });

  it("maps a drawn key to its LED, the first LED winning", () => {
    const map = ledByUsage([key(0x29), null, key(0x04), { type: "modifier", bit: 0x02 }, key(0x04), { type: "fn" }]);
    expect([...map]).toEqual([[0x29, 0], [0x04, 2], [0xe1, 3], [0xf1, 5]]);
    expect(usagesOf([key(0x04), key(0x04), null, { type: "modifier", bit: 0x80 }])).toEqual([0x04, 0xe7]);
    expect(isOff("#000000")).toBe(true);
    expect(isOff("#ff0000")).toBe(false);
  });

  it("maps Logitech's per-key ids to usages", () => {
    expect(logitechKeyUsage(1)).toBe(0x04); // A
    expect(logitechKeyUsage(80)).toBe(0x53); // Num Lock
    expect(logitechKeyUsage(104)).toBe(0xe0); // left Ctrl
    expect(logitechKeyUsage(111)).toBe(0xe7);
    expect(logitechKeyUsage(210)).toBeNull(); // logo
  });
});

describe("the size of keyboards of other brands", () => {
  const limits = (keys: (KeyAction | null)[]): PeripheralLimits => ({
    dpi: null, polling_hz: [], options: [], leds: [], key_colors: { columns: 21, keys, note: "" },
  });

  it("comes from the keys of the LED map when it names every letter, else from the model", () => {
    const tkl = standardCaps("tkl", "iso").map((c) => key(c.usage));
    expect(peripheralSize({ model: "RGB keyboard 320f 5064", limits: limits(tkl) })).toEqual({ size: "tkl", from: "keys" });
    expect(peripheralSize({ model: "Huntsman Mini", limits: limits([key(0x04)]) })).toEqual({ size: "60", from: "model" });
  });

  it("of a Logitech keyboard comes from its per-key ids", () => {
    const ids = standardCaps("100", "ansi").map((c) => (c.usage >= 0xe0 ? c.usage - 0x78 : c.usage - 3)).filter((id) => id > 0);
    const lighting = { keys: ids } as never;
    expect(logitechSize({ name: "G815", lighting })).toEqual({ size: "100", from: "keys" });
    expect(logitechSize({ name: "PRO X RAPID", lighting: null })).toEqual({ size: "tkl", from: "model" });
    expect(logitechSize({ name: "G316 X 75", lighting: null })).toEqual({ size: "75", from: "model" });
  });

  it("keeps a Logitech keyboard's layout under its own id where it has one", () => {
    expect(logitechLayoutKey({ product_id: 0xc547, direct: false }, { wireless_id: 0x408e, slot: 2 })).toBe("046d:408e");
    expect(logitechLayoutKey({ product_id: 0xc547, direct: false }, { wireless_id: null, slot: 2 })).toBe("046d:c547-2");
    expect(logitechLayoutKey({ product_id: 0xc33f, direct: true }, { wireless_id: null, slot: 0xff })).toBe("046d:c33f");
  });
});
