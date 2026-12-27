// Which LED lights which drawn key: from the names a keyboard's LED map gives (Peripheral key_colors), and from
// Logitech's per-key ids (0x8081). Only data PeriHub already has is mapped; nothing here is sent to a keyboard.
import type { CorsairInfo, KeyAction, PeripheralInfo, ReceiverReport, UnsupportedReceiverDevice } from "./api";
import { detectSize, type DetectedSize } from "./keyboardFormFactor";
import { keyActionLabel } from "./keys";
import { FN_KEY } from "./keyboardGeometry";

const SHORT: Record<string, string> = {
  "Caps Lock": "Caps",
  Space: "Spc",
  Pause: "Pau",
  "Num Lock": "Num",
  "Num Enter": "N↵",
  "R Shift": "RShf",
  "R Ctrl": "RCtl",
  "R Alt": "RAlt",
  "Alt Gr": "AltG",
  Shift: "Shf",
  Enter: "↵",
  "ANSI \\": "\\",
  "ISO \\": "\\",
  "ISO #": "#",
};

/** The short text printed on a square of the per-key grid. */
export function capText(key: KeyAction | null | undefined): string {
  if (!key) return "";
  const label = keyActionLabel(key);
  if (SHORT[label]) return SHORT[label];
  if (label.startsWith("Num ")) return `N${label.slice(4)}`;
  return label;
}

/** The HID usage a key table entry names (Fn: the number the drawing gives it): a key by its usage, a modifier by its bit (bit k is usage 0xe0 + k). */
export function usageOfAction(action: KeyAction | null | undefined): number | null {
  if (!action) return null;
  if (action.type === "fn") return FN_KEY;
  if (action.type === "key") return action.usage > 0 ? action.usage : null;
  if (action.type === "modifier") {
    const bit = Math.log2(action.bit);
    return Number.isInteger(bit) && bit >= 0 && bit < 8 ? 0xe0 + bit : null;
  }
  return null;
}

/** The usages a list of entries names, in order, without repeats. */
export function usagesOf(actions: readonly (KeyAction | null)[] | undefined): number[] {
  const seen = new Set<number>();
  for (const action of actions ?? []) {
    const usage = usageOfAction(action);
    if (usage !== null) seen.add(usage);
  }
  return [...seen];
}

/** LED index by the usage of the key it lights, where the map names it; the first LED wins if two name a key. */
export function ledByUsage(keys: readonly (KeyAction | null)[] | undefined): Map<number, number> {
  const map = new Map<number, number>();
  (keys ?? []).forEach((action, index) => {
    const usage = usageOfAction(action);
    if (usage !== null && !map.has(usage)) map.set(usage, index);
  });
  return map;
}

/** The HID usage of a Logitech 0x8081 key id: keyboard keys are their usage minus 3, the modifiers their usage
 * minus 0x78 (logitechFeatures.ts); media, G and logo keys have no usage. */
export function logitechKeyUsage(id: number): number | null {
  if (id >= 1 && id <= 103) return id + 3;
  if (id >= 104 && id <= 111) return id + 0x78;
  return null;
}

/** The size of a keyboard of another brand: the size of the LED map the user picked for it, else from the keys its LED
 * map and key table name, else its model. */
export function peripheralSize(info: Pick<PeripheralInfo, "model" | "limits"> & Partial<Pick<PeripheralInfo, "brand" | "source">>): DetectedSize {
  const picked = info.limits.key_colors?.map;
  if (picked?.chosen) return { size: picked.size, from: "map" };
  const usages = [...usagesOf(info.limits.key_colors?.keys), ...usagesOf(info.limits.keys?.factory)];
  return /qmk/i.test(info.source ?? "") ? qmkSize({ brand: info.brand ?? "", model: info.model }, usages) : detectSize(info.model, usages);
}

/** A QMK keyboard's size: any maker's, so only a name that tells it does. */
export const qmkSize = (k: { brand: string; model: string }, usages: readonly number[] = []): DetectedSize =>
  detectSize(`${k.brand} ${k.model}`, usages, false);

export function corsairSize(info: Pick<CorsairInfo, "model">): DetectedSize {
  return detectSize(info.model);
}

/** A Logitech keyboard's size: from the keys with a colour of their own (0x8081), else its name. */
export function logitechSize(device: Pick<UnsupportedReceiverDevice, "name" | "lighting">): DetectedSize {
  const usages = (device.lighting?.keys ?? []).map(logitechKeyUsage).filter((u): u is number => u !== null);
  return detectSize(device.name ?? "", usages);
}

const hex = (id: number) => id.toString(16).padStart(4, "0");

/** The key a Logitech keyboard's layout choice is kept under: its own USB id when it reports one, else the
 * receiver's id and its slot. */
export function logitechLayoutKey(receiver: Pick<ReceiverReport, "product_id" | "direct">, device: Pick<UnsupportedReceiverDevice, "wireless_id" | "slot">): string {
  if (device.wireless_id) return `046d:${hex(device.wireless_id)}`;
  return receiver.direct ? `046d:${hex(receiver.product_id)}` : `046d:${hex(receiver.product_id)}-${device.slot}`;
}

/** "#rrggbb" for black: an LED that is off. */
export const isOff = (color: string) => /^#0{6}$/i.test(color);
