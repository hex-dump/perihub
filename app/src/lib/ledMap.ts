// LED maps in the interface: the key under each LED of a keyboard's per-key lighting (the core's ledmap.rs). These
// helpers turn a map's rows into one list of LEDs and back, assign a key to an LED, and read a map from the text a
// user pasted. Nothing here talks to a keyboard.
import type { KeyAction, LedKey, LedMap } from "./api";
import { FN_KEY } from "./keyboardGeometry";

/** One entry per LED, in LED order (row after row). */
export function flatKeys(map: Pick<LedMap, "keys">): LedKey[] {
  return map.keys.flat();
}

/** The map with its keys set from a list of LEDs, cut into rows of `columns`. */
export function withKeys(map: LedMap, flat: readonly LedKey[]): LedMap {
  const keys: LedKey[][] = [];
  for (let i = 0; i < flat.length; i += map.columns) keys.push(flat.slice(i, i + map.columns));
  return { ...map, keys };
}

/** What the key table calls the key an LED holds (a modifier's usage is e0 plus its bit). */
export function ledKeyAction(key: LedKey): KeyAction | null {
  if (key === "fn") return { type: "fn" };
  if (key === 0) return null;
  if (key >= 0xe0 && key <= 0xe7) return { type: "modifier", bit: 1 << (key - 0xe0) };
  return { type: "key", usage: key };
}

/** The usage a drawn key has, when an LED holds it (Fn: FN_KEY, the number the drawing gives it). */
export function ledKeyUsage(key: LedKey): number | null {
  return key === "fn" ? FN_KEY : key === 0 ? null : key;
}

/** The LED that holds a usage, if any. */
export function ledOf(flat: readonly LedKey[], usage: number): number | undefined {
  const at = flat.indexOf(usage);
  return at < 0 ? undefined : at;
}

/** The key goes under `led`: it leaves the LED that held it, since a key is under one LED only. 0 clears the LED; "fn"
 * moves the Fn key the same way. */
export function assignKey(flat: readonly LedKey[], led: number, key: LedKey): LedKey[] {
  const next = flat.map((k, i) => (i !== led && key !== 0 && k === key ? 0 : k));
  next[led] = key;
  return next;
}

/** The LED to go to after `key` was put under `led` (`flat` already holds it): the next one with no key, or the next one
 * after an LED that was cleared. */
export function advance(flat: readonly LedKey[], led: number, key: LedKey): number {
  if (key === 0) return Math.min(led + 1, flat.length - 1);
  return nextUnnamed(flat, led) ?? led;
}

/** How many LEDs name a key. */
export function namedCount(flat: readonly LedKey[]): number {
  return flat.filter((k) => k !== 0).length;
}

/** The next LED after `from` (wrapping round) that names no key; null when every LED names one. */
export function nextUnnamed(flat: readonly LedKey[], from: number): number | null {
  for (let step = 1; step <= flat.length; step++) {
    const i = (from + step) % flat.length;
    if (flat[i] === 0) return i;
  }
  return null;
}

/** Every LED off but one: how a single LED is found on the keyboard. */
export function onlyLed(count: number, led: number, color = "#ffffff"): string[] {
  return Array.from({ length: count }, (_, i) => (i === led ? color : "#000000"));
}

/** The JSON of a map out of text pasted from an issue or a file: the text between code fences, or from the first
 * "{" to the last "}". The core checks the map itself. */
export function mapJson(text: string): string {
  const fenced = /```(?:json)?\s*\n([\s\S]*?)```/i.exec(text);
  const body = fenced ? fenced[1] : text;
  const from = body.indexOf("{");
  const to = body.lastIndexOf("}");
  return from >= 0 && to > from ? body.slice(from, to + 1) : body.trim();
}

/** What to paste in an issue: a line saying what it is, then the map in a code block. English, as the test report. */
export function mapForIssue(deviceKey: string, deviceName: string, json: string): string {
  return ["LED map for " + deviceName + " (" + deviceKey + ") from PeriHub's LED map editor:", "", "```json", json.trimEnd(), "```", ""].join("\n");
}
