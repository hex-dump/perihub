// What a Logitech HID++ 2.0 device tells about itself, in words: its kind and the features PeriHub
// names on its page. Feature ids are facts reported by the devices themselves; the kinds come from
// Logitech's HID++ 2.0 specification (0x0005 function 2).

import type { UnsupportedReceiverDevice } from "./api";
import { englishMessages, fill, t, type MessageKey, type Params } from "./i18n/index.svelte";

/** A translator: `t` for the interface, `english` for the text of reports, which stays English. */
export type Tx = (key: MessageKey, params?: Params) => string;
export const english: Tx = (key, params) => fill(englishMessages[key] ?? key, params);

const KINDS: MessageKey[] = [
  "devices.kind.keyboard",
  "devices.kind.remoteControl",
  "devices.kind.numpad",
  "devices.kind.mouse",
  "devices.kind.touchpad",
  "devices.kind.trackball",
  "devices.kind.presenter",
  "devices.kind.receiver",
];

/** A Logitech device's name with the brand once ("Logitech G610", never "Logitech Logitech G610"). */
export function logitechName(name: string): string {
  const trimmed = name.trimStart();
  return /^logitech(?:\s|$)/i.test(trimmed) ? trimmed : `Logitech ${name}`;
}

/** "Mouse", "Keyboard"…, or "Type 9" for a kind the specification does not list. */
export function kindName(kind: number | null, tx: Tx = t): string {
  if (kind === null) return tx("devices.kind.device");
  const key = KINDS[kind];
  return key ? tx(key) : tx("devices.kind.type", { n: kind });
}

/** The icon in the list of devices: keyboards and numpads as keyboards, everything else as a mouse. */
export function kindIcon(kind: number | null): "keyboard" | "mouse" {
  return kind === 0 || kind === 2 ? "keyboard" : "mouse";
}

/** Features grouped by what they let the user do. One device often has two ids for the same thing. */
const CAPABILITIES: [MessageKey, number[]][] = [
  ["devices.capability.battery", [0x1000, 0x1001, 0x1004]],
  ["devices.capability.dpi", [0x2201, 0x2202]],
  ["devices.capability.polling", [0x8060, 0x8061]],
  ["devices.capability.smartShift", [0x2110, 0x2111]],
  ["devices.capability.hiResWheel", [0x2121]],
  ["devices.capability.thumbWheel", [0x2150]],
  ["devices.capability.buttons", [0x1b04, 0x1b05]],
  ["devices.capability.lighting", [0x8070, 0x8071]],
  ["devices.capability.perKey", [0x8080, 0x8081]],
  ["devices.capability.brightness", [0x8040]],
  ["devices.capability.gameMode", [0x4521, 0x4522, 0x4523]],
  ["devices.capability.backlight", [0x1981, 0x1982]],
  ["devices.capability.fnSwap", [0x40a0, 0x40a2, 0x40a3]],
  ["devices.capability.layout", [0x4520, 0x4540]],
  ["devices.capability.easySwitch", [0x1814]],
  ["devices.capability.onboard", [0x8100, 0x8101]],
];

/** Buttons and keys of 0x1b04, by control id (the names follow Solaar's list of Logitech controls), and the thumb
 * wheel (0x2150), which PeriHub lists with them when it can take it. */
const CONTROLS: Record<number, MessageKey> = {
  0x0050: "devices.mx.controlLeft",
  0x0051: "devices.mx.controlRight",
  0x0052: "devices.mx.controlMiddle",
  0x0053: "devices.mx.controlBack",
  0x0056: "devices.mx.controlForward",
  0x005b: "devices.mx.controlTiltLeft",
  0x005d: "devices.mx.controlTiltRight",
  0x00c3: "devices.mx.controlGesture",
  0x00c4: "devices.mx.controlModeButton",
  0x00d7: "devices.mx.controlVirtualGesture",
  0x01a0: "devices.mx.controlActionRing",
  0x2150: "devices.mx.controlThumbWheel",
};

/** The id that stands for the thumb wheel among the buttons (not a 0x1b04 control id). */
export const THUMB_WHEEL = 0x2150;

/** The name of a 0x1b04 control, or "Control 0x00c5" for one PeriHub has no name for. */
export function controlName(cid: number, tx: Tx = t): string {
  const key = CONTROLS[cid];
  return key ? tx(key) : tx("devices.mx.controlUnknown", { id: `0x${cid.toString(16).padStart(4, "0")}` });
}

/** Effects of 0x8071, by the id the device reports for each (the names are Solaar's, from the
 * devices it supports). */
const EFFECTS: Record<number, MessageKey> = {
  0x00: "devices.effect.off",
  0x01: "devices.effect.fixed",
  0x02: "devices.effect.pulse",
  0x03: "devices.effect.cycle",
  0x04: "devices.effect.wave",
  0x08: "devices.effect.startup",
  0x09: "devices.effect.demo",
  0x0a: "devices.effect.breathing",
  0x0b: "devices.effect.ripple",
  0x0e: "devices.effect.decomposition",
  0x0f: "devices.effect.signature1",
  0x10: "devices.effect.signature2",
  0x15: "devices.effect.cycle",
  0x16: "devices.effect.wave",
  0x17: "devices.effect.ripple",
};

/** The name of a 0x8071 effect, or "Effect 0x0012" for one PeriHub does not know. */
export function effectName(id: number, tx: Tx = t): string {
  const key = EFFECTS[id];
  return key ? tx(key) : tx("devices.effect.unknown", { id: `0x${id.toString(16).padStart(4, "0")}` });
}

const SW_LED_KINDS: Record<number, MessageKey> = {
  1: "devices.swLed.kind.battery",
  2: "devices.swLed.kind.dpi",
  3: "devices.swLed.kind.profile",
  4: "devices.swLed.kind.logo",
  5: "devices.swLed.kind.decoration",
};

/** The modes of a light of 0x1300, by bit (the names are libratbag's). */
const SW_LED_MODES: [number, MessageKey][] = [
  [0x01, "devices.swLed.mode.off"],
  [0x02, "devices.swLed.mode.on"],
  [0x04, "devices.swLed.mode.blinking"],
  [0x08, "devices.swLed.mode.travelling"],
  [0x10, "devices.swLed.mode.rampingUp"],
  [0x20, "devices.swLed.mode.rampingDown"],
  [0x40, "devices.swLed.mode.heartbeat"],
  [0x80, "devices.swLed.mode.breathing"],
];

/** What a light of 0x1300 is, from the type the mouse reports. */
export function swLedKind(kind: number, tx: Tx = t): string {
  const key = SW_LED_KINDS[kind];
  return key ? tx(key) : tx("devices.swLed.kind.unknown", { n: kind });
}

/** The modes of a mask, in words: "off, on". */
export function swLedModes(mask: number, tx: Tx = t): string {
  return SW_LED_MODES.filter(([bit]) => (mask & bit) !== 0).map(([, key]) => tx(key)).join(", ") || tx("devices.swLed.mode.none");
}

/** The mode a light showed, in words. */
export function swLedMode(mode: number | null, tx: Tx = t): string {
  if (mode === null) return tx("devices.swLed.mode.notRead");
  const key = SW_LED_MODES.find(([bit]) => bit === mode)?.[1];
  return key ? tx(key) : tx("devices.swLed.mode.unknown", { mode: `0x${mode.toString(16).padStart(2, "0")}` });
}

/** Where a 0x8071 lighting zone is, from the location the device reports. */
export function zoneName(location: number, kind: number | null, tx: Tx = t): string {
  const main = kind === 0 || kind === 2 ? tx("devices.zone.keys") : tx("devices.zone.main");
  if (location === 1) return main;
  if (location >= 6 && location <= 11) return tx("devices.zone.numbered", { main, n: location - 5 });
  const names: (MessageKey | "")[] = ["devices.zone.zone", "", "devices.zone.logo", "devices.zone.left", "devices.zone.right", "devices.zone.all"];
  const key = names[location];
  return key ? tx(key) : key === "" ? "" : tx("devices.zone.unknown", { n: location });
}

/** The keyboard layout 0x4540 reports. Only codes seen on a real keyboard get a name: Solaar reads 4
 * as AZERTY, but a German G915 X LS answers 4 (issue #30). */
export function layoutName(code: number, tx: Tx = t): string {
  if (code === 4) return tx("devices.layout.german4");
  return tx("devices.layout.code", { n: code });
}

/** The effects PeriHub sets on a keyboard it drives (0x8071 ids), in the core's `host::effect`. */
export const EFFECT = { off: 0x00, fixed: 0x01, breathing: 0x0a, cycle: 0x15, wave: 0x16, ripple: 0x17 } as const;
const SET_EFFECTS: number[] = Object.values(EFFECT);

/** Older keyboards such as the G915 list the colour cycle, wave and ripple under older ids (0x03, 0x04,
 * 0x0b, Logitech's 0x8071 specification): PeriHub knows them by the newer ids, and the core sends each
 * the layout the keyboard lists (issue #157). */
const OLDER: Record<number, number> = { 0x03: EFFECT.cycle, 0x04: EFFECT.wave, 0x0b: EFFECT.ripple };

/** The id PeriHub knows an effect the keyboard lists by. */
export function canonicalEffect(id: number): number {
  return OLDER[id] ?? id;
}

/** PeriHub can set this effect. */
export function settableEffect(id: number): boolean {
  return SET_EFFECTS.includes(canonicalEffect(id));
}

/** Effects with a colour of their own, and with a period. */
export function effectTakesColor(id: number): boolean {
  return id === EFFECT.fixed || id === EFFECT.breathing || id === EFFECT.ripple;
}
export function effectTakesPeriod(id: number): boolean {
  return id === EFFECT.breathing || id === EFFECT.cycle || id === EFFECT.wave;
}

/** The directions of a wave, with the 0x8071 capability bit that says the keyboard has each. */
const DIRECTIONS: [number, MessageKey, number][] = [
  [1, "devices.direction.leftToRight", 0x0020],
  [6, "devices.direction.rightToLeft", 0x0400],
  [2, "devices.direction.topToBottom", 0x0040],
  [7, "devices.direction.bottomToTop", 0x0800],
  [3, "devices.direction.fromCentre", 0x0080],
  [8, "devices.direction.toCentre", 0x1000],
  [4, "devices.direction.inward", 0x0100],
  [5, "devices.direction.outward", 0x0200],
];

/** The directions a wave with capabilities `caps` can take, the keyboard's default first. */
export function waveDirections(caps: number): { value: number; label: string }[] {
  return [
    { value: 0, label: t("devices.direction.default") },
    ...DIRECTIONS.filter(([, , bit]) => caps & bit).map(([value, label]) => ({ value, label: t(label) })),
  ];
}

/** PeriHub can drive the device's lights in host mode, as in the core's `lights_drivable`: it lists
 * 0x8071 and a way to host mode (0x8101, or 0x8100 on a keyboard with colours per key such as the G915),
 * PeriHub read its zones, and PeriHub does not change its DPI. */
export function lightsDrivable(device: UnsupportedReceiverDevice): boolean {
  const ids = new Set(device.features.map((f) => f.id));
  const dpiChangeable = !!device.dpi && !device.onboard;
  const hostMode = ids.has(0x8101) || (ids.has(0x8100) && ids.has(0x8081));
  if (device.read_only) return false;
  return ids.has(0x8071) && hostMode && !!device.lighting?.effects?.zones.length && !dpiChangeable;
}

/** PeriHub can get the keyboard's G keys and run software macros with them, as in the core's
 * `gkeys_usable`: it lists 0x8010. */
export function gkeysUsable(device: UnsupportedReceiverDevice): boolean {
  const dpiChangeable = !!device.dpi && !device.onboard;
  return !device.read_only && !dpiChangeable && device.features.some((f) => f.id === 0x8010);
}

/** Groups of keys by their 0x8081 ids (keyboard usage codes minus 3, modifiers minus 0x78, and
 * Logitech's own ids for media, G and logo keys). */
const KEY_GROUPS: [MessageKey, (id: number) => boolean][] = [
  ["devices.keyGroup.letters", (id) => id >= 1 && id <= 26],
  ["devices.keyGroup.numbers", (id) => id >= 27 && id <= 36],
  ["devices.keyGroup.fKeys", (id) => id >= 55 && id <= 66],
  ["devices.keyGroup.arrows", (id) => id >= 67 && id <= 79],
  ["devices.keyGroup.numpad", (id) => id >= 80 && id <= 96],
  ["devices.keyGroup.modifiers", (id) => id >= 104 && id <= 111],
  ["devices.keyGroup.media", (id) => id >= 150 && id <= 160],
  ["devices.keyGroup.gKeys", (id) => id >= 180 && id <= 188],
  ["devices.keyGroup.logo", (id) => id === 210],
];

/** The logo's key id (0x8081). */
export const LOGO_KEY = 210;

/** The keys "Colours per key" sets: all those with a colour of their own, except the logo when the
 * keyboard has a logo zone. The logo keeps that zone's effect: while the keys show colours per key the
 * frame decides what the logo shows, so the core gives the logo's key the zone's colour, black when it
 * is off, and plays its breathing or colour cycle on it (issue #30). */
export function perKeyKeys(lighting: { keys: number[]; effects: { zones: { location: number }[] } | null }): number[] {
  const logoZone = lighting.effects?.zones.some((z) => z.location === 2) ?? false;
  return logoZone ? lighting.keys.filter((k) => k !== LOGO_KEY) : lighting.keys;
}

/** The keyboard's keys with their own colour, in groups; the keys of no group go in "Other keys". */
export function keyGroups(keys: number[]): { name: string; keys: number[] }[] {
  const groups = KEY_GROUPS.map(([name, has]) => ({ name: t(name), keys: keys.filter(has) }));
  const others = keys.filter((id) => !KEY_GROUPS.some(([, has]) => has(id)));
  groups.splice(5, 0, { name: t("devices.keyGroup.rest"), keys: others });
  return groups.filter((g) => g.keys.length);
}

/** What the device can do, in words, in a fixed order, and how many other features it lists. */
export function capabilities(device: UnsupportedReceiverDevice): { named: string[]; others: number } {
  const ids = new Set(device.features.map((f) => f.id));
  const named = CAPABILITIES.filter(([, list]) => list.some((id) => ids.has(id))).map(([name]) => t(name));
  const known = new Set(CAPABILITIES.flatMap(([, list]) => list));
  // The root, feature table, firmware, name, firmware updates (0x00c0 to 0x00c3 and 0x00d0, by Solaar's names; PeriHub
  // never calls them) and the device's hidden features say nothing to the user.
  const basic = new Set([0x0000, 0x0001, 0x0002, 0x0003, 0x0005, 0x00c0, 0x00c1, 0x00c2, 0x00c3, 0x00d0]);
  const others = device.features.filter((f) => !known.has(f.id) && !basic.has(f.id) && !(f.kind & 0x40)).length;
  return { named, others };
}
