import { describe, expect, it } from "vitest";
import type { LedMap } from "./api";
import { advance, assignKey, flatKeys, ledKeyAction, ledKeyUsage, ledOf, mapForIssue, mapJson, namedCount, nextUnnamed, onlyLed, withKeys } from "./ledMap";

const map: LedMap = {
  format: 1,
  family: "evision",
  id: "x",
  name: "X",
  size: "100",
  layout: "ansi",
  controllers: [],
  verified: false,
  notes: "",
  columns: 3,
  keys: [
    [0x29, 0, 0x04],
    [0, "fn", 0xe1],
  ],
};
const FENCE = "```";

describe("LED map helpers", () => {
  it("turns rows into LEDs and back", () => {
    expect(flatKeys(map)).toEqual([0x29, 0, 0x04, 0, "fn", 0xe1]);
    expect(withKeys(map, flatKeys(map)).keys).toEqual(map.keys);
    expect(withKeys(map, [1, 2, 3, 4, 5, 6]).keys).toEqual([[1, 2, 3], [4, 5, 6]]);
  });

  it("names what an LED holds as the key table does, modifiers by their bit", () => {
    expect(ledKeyAction(0)).toBeNull();
    expect(ledKeyAction(0x04)).toEqual({ type: "key", usage: 0x04 });
    expect(ledKeyAction(0xe1)).toEqual({ type: "modifier", bit: 0x02 });
    expect(ledKeyAction(0xe7)).toEqual({ type: "modifier", bit: 0x80 });
    expect(ledKeyAction("fn")).toEqual({ type: "fn" });
    expect(ledKeyUsage("fn")).toBeNull();
    expect(ledKeyUsage(0)).toBeNull();
    expect(ledKeyUsage(0xe1)).toBe(0xe1);
  });

  it("puts a key under one LED only", () => {
    const flat = flatKeys(map);
    const moved = assignKey(flat, 3, 0x29);
    expect(moved).toEqual([0, 0, 0x04, 0x29, "fn", 0xe1]);
    expect(assignKey(flat, 0, 0)).toEqual([0, 0, 0x04, 0, "fn", 0xe1]);
    expect(assignKey(flat, 1, "fn")).toEqual([0x29, "fn", 0x04, 0, 0, 0xe1]);
    expect(assignKey(flat, 3, 0)).toEqual(flat);
    expect(ledOf(moved, 0x29)).toBe(3);
    expect(ledOf(moved, 0x99)).toBeUndefined();
  });

  it("moves on to the next LED with no key, wrapping round", () => {
    const flat = flatKeys(map);
    expect(namedCount(flat)).toBe(4);
    expect(nextUnnamed(flat, 0)).toBe(1);
    expect(nextUnnamed(flat, 1)).toBe(3);
    expect(nextUnnamed(flat, 3)).toBe(1);
    expect(nextUnnamed([1, 2], 0)).toBeNull();
    expect(advance(assignKey(flat, 1, 0x05), 1, 0x05)).toBe(3);
    expect(advance(assignKey(flat, 2, 0), 2, 0)).toBe(3);
    expect(advance([1, 2], 1, 0)).toBe(1);
  });

  it("lights one LED and no other", () => {
    expect(onlyLed(4, 2)).toEqual(["#000000", "#000000", "#ffffff", "#000000"]);
    expect(onlyLed(2, 0, "#ff0000")).toEqual(["#ff0000", "#000000"]);
  });

  it("finds the map in text pasted from an issue", () => {
    const json = '{"format": 1}';
    expect(mapJson(json)).toBe(json);
    expect(mapJson("Here:\n" + FENCE + "json\n" + json + "\n" + FENCE + "\nthanks")).toBe(json);
    expect(mapJson(FENCE + "\n" + json + "\n" + FENCE)).toBe(json);
    expect(mapJson("my map is " + json + " ok")).toBe(json);
    expect(mapJson("  nothing  ")).toBe("nothing");
  });

  it("writes the text for an issue with the map in a code block", () => {
    const text = mapForIssue("320f:5064", "EVision RGB keyboard 320f 5064", '{"a": 1}\n');
    expect(text).toBe(
      "LED map for EVision RGB keyboard 320f 5064 (320f:5064) from PeriHub's LED map editor:\n\n" + FENCE + "json\n" + '{"a": 1}' + "\n" + FENCE + "\n",
    );
    expect(mapJson(text)).toBe('{"a": 1}');
  });
});
