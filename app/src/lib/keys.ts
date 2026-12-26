import type { KeyAction, KeyBinding, SpecialFunction } from "./api";
import { t } from "./i18n/index.svelte";
import { systemLegends, type Legends, type Physical } from "./keyboardLayout.svelte";

/** Key names that do not depend on the layout (HID usage → keycap label). */
const NAMES: Record<number, string> = {
  0x28: "Enter", 0x29: "Esc", 0x2a: "⌫", 0x2b: "Tab", 0x2c: "Space", 0x39: "Caps Lock",
  0x46: "PrtSc", 0x47: "ScrLk", 0x48: "Pause", 0x49: "Ins", 0x4a: "Home", 0x4b: "PgUp",
  0x4c: "Del", 0x4d: "End", 0x4e: "PgDn", 0x4f: "→", 0x50: "←", 0x51: "↓", 0x52: "↑",
  0x53: "Num Lock", 0x54: "Num /", 0x55: "Num *", 0x56: "Num -", 0x57: "Num +", 0x58: "Num Enter",
  0x63: "Num .", 0x65: "Menu", 0x67: "Num =", 0x85: "Num ,",
  0x87: "Intl 1", 0x88: "Intl 2", 0x89: "Intl 3", 0x8a: "Intl 4", 0x8b: "Intl 5", 0x90: "Lang 1", 0x91: "Lang 2",
  0xe0: "Ctrl", 0xe1: "Shift", 0xe2: "Alt", 0xe3: "Win", 0xe4: "R Ctrl", 0xe5: "R Shift",
  0xe7: "R Win", 0xf0: "SteelSeries", 0xf1: "Fn",
};

/** Keys that every ISO layout shares (the ANSI-only key does not exist on an ISO board). */
const ISO = { 0x31: "ANSI \\", 0x64: "<", 0xe6: "Alt Gr" };

/** Symbols that change with the layout, as printed on the keycaps (from the xkb layouts). */
const LEGENDS: Record<Legends, Record<number, string>> = {
  us: {
    0x2d: "-", 0x2e: "=", 0x2f: "[", 0x30: "]", 0x31: "\\", 0x32: "ISO #", 0x33: ";", 0x34: "'",
    0x35: "`", 0x36: ",", 0x37: ".", 0x38: "/", 0x64: "ISO \\", 0xe6: "R Alt",
  },
  uk: {
    0x2d: "-", 0x2e: "=", 0x2f: "[", 0x30: "]", 0x31: "ANSI \\", 0x32: "#", 0x33: ";", 0x34: "'",
    0x35: "`", 0x36: ",", 0x37: ".", 0x38: "/", 0x64: "\\", 0xe6: "Alt Gr",
  },
  it: {
    0x2d: "'", 0x2e: "ì", 0x2f: "è", 0x30: "+", 0x31: "ANSI \\", 0x32: "ù", 0x33: "ò", 0x34: "à",
    0x35: "\\", 0x36: ",", 0x37: ".", 0x38: "-", 0x64: "<", 0xe6: "Alt Gr",
  },
  de: {
    ...ISO, 0x1c: "Z", 0x1d: "Y", 0x2d: "ß", 0x2e: "´", 0x2f: "Ü", 0x30: "+", 0x32: "#", 0x33: "Ö", 0x34: "Ä",
    0x35: "^", 0x36: ",", 0x37: ".", 0x38: "-",
  },
  fr: {
    ...ISO, 0x04: "Q", 0x10: ",", 0x14: "A", 0x1a: "Z", 0x1d: "W", 0x2d: ")", 0x2e: "=", 0x2f: "^", 0x30: "$",
    0x32: "*", 0x33: "M", 0x34: "ù", 0x35: "²", 0x36: ";", 0x37: ":", 0x38: "!",
  },
  es: {
    ...ISO, 0x2d: "'", 0x2e: "¡", 0x2f: "`", 0x30: "+", 0x32: "Ç", 0x33: "Ñ", 0x34: "´", 0x35: "º", 0x36: ",",
    0x37: ".", 0x38: "-",
  },
  pt: {
    ...ISO, 0x2d: "'", 0x2e: "«", 0x2f: "+", 0x30: "´", 0x32: "~", 0x33: "Ç", 0x34: "º", 0x35: "\\", 0x36: ",",
    0x37: ".", 0x38: "-",
  },
  se: {
    ...ISO, 0x2d: "+", 0x2e: "´", 0x2f: "Å", 0x30: "¨", 0x32: "'", 0x33: "Ö", 0x34: "Ä", 0x35: "§", 0x36: ",",
    0x37: ".", 0x38: "-",
  },
  no: {
    ...ISO, 0x2d: "+", 0x2e: "\\", 0x2f: "Å", 0x30: "¨", 0x32: "'", 0x33: "Ø", 0x34: "Æ", 0x35: "|", 0x36: ",",
    0x37: ".", 0x38: "-",
  },
  dk: {
    ...ISO, 0x2d: "+", 0x2e: "´", 0x2f: "Å", 0x30: "¨", 0x32: "'", 0x33: "Æ", 0x34: "Ø", 0x35: "½", 0x36: ",",
    0x37: ".", 0x38: "-",
  },
  // JIS: the symbols of xkb's jp layout, and the names of the Japanese keys.
  jp: {
    0x2d: "-", 0x2e: "^", 0x2f: "@", 0x30: "[", 0x31: "ANSI \\", 0x32: "]", 0x33: ";", 0x34: ":",
    0x35: "半角/全角", 0x36: ",", 0x37: ".", 0x38: "/", 0x39: "英数", 0x64: "ISO \\",
    0x87: "\\ ろ", 0x88: "かな", 0x89: "¥", 0x8a: "変換", 0x8b: "無変換", 0xe6: "R Alt",
  },
  // ABNT2 (xkb's br): the extra key next to the right Shift types / and ?.
  br: {
    ...ISO, 0x2d: "-", 0x2e: "=", 0x2f: "´", 0x30: "[", 0x32: "]", 0x33: "Ç", 0x34: "~", 0x35: "'", 0x36: ",",
    0x37: ".", 0x38: ";", 0x64: "\\", 0x87: "/",
  },
};

export function keyLabel(usage: number, legends: Legends = systemLegends()): string {
  const legend = LEGENDS[legends][usage] ?? NAMES[usage];
  if (legend) return legend;
  if (usage >= 0x04 && usage <= 0x1d) return String.fromCharCode(65 + usage - 0x04);
  if (usage >= 0x1e && usage <= 0x26) return String(usage - 0x1d);
  if (usage === 0x27) return "0";
  if (usage >= 0x3a && usage <= 0x45) return `F${usage - 0x39}`;
  if (usage >= 0x68 && usage <= 0x73) return `F${usage - 0x68 + 13}`;
  if (usage >= 0x59 && usage <= 0x61) return `Num ${usage - 0x58}`;
  if (usage === 0x62) return "Num 0";
  return `0x${usage.toString(16).padStart(2, "0")}`;
}

/** The label of a key drawn on a board. An ANSI board's backslash key is the key next to Enter that
 * every system types the same as ISO's (0x32): on a non-US layout it shows that key's symbol. */
export function capLabel(usage: number, legends: Legends, physical: Physical): string {
  if (usage === 0x31 && physical === "ansi" && legends !== "us") return keyLabel(0x32, legends);
  return keyLabel(usage, legends);
}

/** Factory functions of the SteelSeries layer (1 and 2 confirmed by pressing them on a real keyboard). */
export function functionLabel(code: number): string {
  switch (code) {
    case 1: return ""; // F9: does nothing, so the key shows no label
    case 2: return t("mouse.key.micMute");
    case 3: return t("mouse.key.brightnessDown");
    case 4: return t("mouse.key.brightnessUp");
    case 5: return t("mouse.key.winLock");
    default: return t("mouse.key.factoryFn", { code });
  }
}

export function bindingLabel(binding: KeyBinding | undefined, legends?: Legends): string {
  if (!binding) return "";
  switch (binding.type) {
    case "key": return keyLabel(binding.usage, legends);
    case "function": return functionLabel(binding.code);
    case "none": return "";
    case "raw": return "?";
  }
}

export interface KeyCap {
  usage: number;
  x: number;
  y: number;
  w: number;
  h: number;
  /** Key that exists on the keyboard but cannot be remapped by the firmware. */
  locked?: boolean;
  /** A two-row Enter (ISO, JIS, ABNT2): its top row reaches this many units further left. */
  lip?: number;
}

/** The label printed on a drawn keycap: as on real keycaps, the right-hand modifiers and the keypad keys carry
 * no "R" or "Num" (the accessible name keeps them, from capLabel). */
export function capLegend(usage: number, legends: Legends, physical: Physical): string {
  const label = capLabel(usage, legends, physical).replace(/^(ISO|ANSI) /, "");
  if (usage === 0xf0) return "SS";
  if (usage === 0x53) return "Num";
  if (usage === 0x58) return "Enter";
  if (usage >= 0x54 && usage <= 0x63) return label.replace(/^Num /, "");
  if (usage === 0x67 || usage === 0x85) return label.replace(/^Num /, "");
  if (usage >= 0xe4 && usage <= 0xe7) return label.replace(/^R /, "");
  return label;
}

type Row = (number | [number, number] | { gap: number } | { lock: number; w: number })[];

function row(y: number, items: Row, startX = 0): KeyCap[] {
  const caps: KeyCap[] = [];
  let x = startX;
  for (const item of items) {
    if (typeof item === "number") {
      caps.push({ usage: item, x, y, w: 1, h: 1 });
      x += 1;
    } else if (Array.isArray(item)) {
      caps.push({ usage: item[0], x, y, w: item[1], h: 1 });
      x += item[1];
    } else if ("gap" in item) {
      x += item.gap;
    } else {
      caps.push({ usage: item.lock, x, y, w: item.w, h: 1, locked: true });
      x += item.w;
    }
  }
  return caps;
}

// Rows that are the same in ANSI and ISO, in key units, as on the real keyboard: there are no
// Print Screen, Scroll Lock and Pause keys (the volume roller sits there), and the bottom row ends
// with Alt, Win, SteelSeries and Ctrl.
const FUNCTION_ROW = row(0, [0x29, { gap: 1 }, 0x3a, 0x3b, 0x3c, 0x3d, { gap: 0.5 }, 0x3e, 0x3f, 0x40, 0x41,
  { gap: 0.5 }, 0x42, 0x43, 0x44, 0x45]);
const NUMBER_ROW = row(1.25, [0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e,
  [0x2a, 2], { gap: 0.25 }, 0x49, 0x4a, 0x4b]);
const NAV_ROW = row(2.25, [0x4c, 0x4d, 0x4e], 15.25);
const BOTTOM_ROW = row(5.25, [[0xe0, 1.25], [0xe3, 1.25], [0xe2, 1.25], [0x2c, 6.25], [0xe6, 1.25], [0xe7, 1.25],
  [0xf0, 1.25], [0xe4, 1.25], { gap: 0.25 }, 0x50, 0x51, 0x4f]);
export const LETTERS_TOP = [0x14, 0x1a, 0x08, 0x15, 0x17, 0x1c, 0x18, 0x0c, 0x12, 0x13, 0x2f, 0x30];
export const LETTERS_HOME = [0x04, 0x16, 0x07, 0x09, 0x0a, 0x0b, 0x0d, 0x0e, 0x0f, 0x33, 0x34];
export const LETTERS_BOTTOM = [0x1d, 0x1b, 0x06, 0x19, 0x05, 0x11, 0x10, 0x36, 0x37, 0x38];

/** TKL ANSI: single-row Enter, wide left Shift, backslash above Enter. */
const TKL_ANSI: KeyCap[] = [
  ...FUNCTION_ROW,
  ...NUMBER_ROW,
  ...row(2.25, [[0x2b, 1.5], ...LETTERS_TOP, [0x31, 1.5]]),
  ...NAV_ROW,
  ...row(3.25, [[0x39, 1.75], ...LETTERS_HOME, [0x28, 2.25]]),
  ...row(4.25, [[0xe1, 2.25], ...LETTERS_BOTTOM, [0xe5, 2.75], { gap: 1.25 }, 0x52]),
  ...BOTTOM_ROW,
];

/** The two-row Enter of ISO, JIS and ABNT2. */
const TALL_ENTER: KeyCap = { usage: 0x28, x: 13.75, y: 2.25, w: 1.25, h: 2, lip: 0.25 };

/** TKL ISO: two-row Enter, extra key next to the left Shift. */
const TKL_ISO: KeyCap[] = [
  ...FUNCTION_ROW,
  ...NUMBER_ROW,
  ...row(2.25, [[0x2b, 1.5], ...LETTERS_TOP]),
  TALL_ENTER,
  ...NAV_ROW,
  ...row(3.25, [[0x39, 1.75], ...LETTERS_HOME, 0x32]),
  ...row(4.25, [[0xe1, 1.25], 0x64, ...LETTERS_BOTTOM, [0xe5, 2.75], { gap: 1.25 }, 0x52]),
  ...BOTTOM_ROW,
];

/** TKL ANSI + ISO: ISO's two-row Enter, ANSI's wide left Shift. */
const TKL_MIXED: KeyCap[] = [
  ...FUNCTION_ROW,
  ...NUMBER_ROW,
  ...row(2.25, [[0x2b, 1.5], ...LETTERS_TOP]),
  TALL_ENTER,
  ...NAV_ROW,
  ...row(3.25, [[0x39, 1.75], ...LETTERS_HOME, 0x32]),
  ...row(4.25, [[0xe1, 2.25], ...LETTERS_BOTTOM, [0xe5, 2.75], { gap: 1.25 }, 0x52]),
  ...BOTTOM_ROW,
];

/** TKL ABNT2: ISO with one more key (0x87) before a shorter right Shift. */
const TKL_ABNT: KeyCap[] = [
  ...FUNCTION_ROW,
  ...NUMBER_ROW,
  ...row(2.25, [[0x2b, 1.5], ...LETTERS_TOP]),
  TALL_ENTER,
  ...NAV_ROW,
  ...row(3.25, [[0x39, 1.75], ...LETTERS_HOME, 0x32]),
  ...row(4.25, [[0xe1, 1.25], 0x64, ...LETTERS_BOTTOM, 0x87, [0xe5, 1.75], { gap: 1.25 }, 0x52]),
  ...BOTTOM_ROW,
];

/** TKL JIS: ¥ (0x89) before a short Backspace, two-row Enter, ろ (0x87) before a short right Shift, and
 * a short Space between 無変換 (0x8b) on one side and 変換 (0x8a) and かな (0x88) on the other. */
const TKL_JIS: KeyCap[] = [
  ...FUNCTION_ROW,
  ...row(1.25, [0x35, 0x1e, 0x1f, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x2d, 0x2e, 0x89, 0x2a,
    { gap: 0.25 }, 0x49, 0x4a, 0x4b]),
  ...row(2.25, [[0x2b, 1.5], ...LETTERS_TOP]),
  TALL_ENTER,
  ...NAV_ROW,
  ...row(3.25, [[0x39, 1.75], ...LETTERS_HOME, 0x32]),
  ...row(4.25, [[0xe1, 2.25], ...LETTERS_BOTTOM, 0x87, [0xe5, 1.75], { gap: 1.25 }, 0x52]),
  ...row(5.25, [[0xe0, 1.25], [0xe3, 1.25], [0xe2, 1.25], 0x8b, [0x2c, 3.25], 0x8a, 0x88, [0xe6, 1.25],
    [0xe7, 1.25], [0xf0, 1.25], [0xe4, 1.25], { gap: 0.25 }, 0x50, 0x51, 0x4f]),
];

const CAPS: Record<Physical, KeyCap[]> = { ansi: TKL_ANSI, iso: TKL_ISO, jis: TKL_JIS, abnt: TKL_ABNT, mixed: TKL_MIXED };

export function layoutCaps(physical: Physical): KeyCap[] {
  return CAPS[physical];
}

export const LAYOUT_WIDTH = 18.25;
export const LAYOUT_HEIGHT = 6.25;

// ---- Mouse ----

export const G502_HERO = 0xc08b;
export const G502_X_WIRELESS = 0xc098;
export const G502_X_PLUS = 0xc095;
export const G502_HERO_WIRELESS = 0xc08d;

export function isG502(productId: number): boolean {
  return productId === G502_HERO || productId === G502_X_WIRELESS;
}

/** The G604 (also found over Bluetooth, which has another USB id but the same model). */
export const G604 = 0x4085;

/**
 * The G604's buttons in the order of its profile slots. The names are those of Logitech's setup guide (15
 * programmable controls: main and secondary click, wheel click, DPI up and down, scroll up, right, down and left,
 * and G4 to G9); the order of the slots follows libratbag's device description. The 16th slot has no control.
 * Scroll up and scroll down are the wheel's own steps, bound as functions in slots 14 and 15.
 */
function g604ButtonNames(): string[] {
  return [
    t("mouse.click.left"),
    t("mouse.click.right"),
    t("mouse.g502.wheelClick"),
    "G4",
    "G5",
    "G6",
    "G7",
    "G8",
    "G9",
    t("mouse.fn.dpiDown"),
    t("mouse.fn.dpiUp"),
    t("mouse.fn.tiltLeft"),
    t("mouse.fn.tiltRight"),
    t("mouse.fn.scrollDown"),
    t("mouse.fn.scrollUp"),
  ];
}

/** Labels of the G502 family buttons; other models get generic names. */
function g502ButtonNames(): string[] {
  return [
    t("mouse.click.left"),
    t("mouse.click.right"),
    t("mouse.g502.wheelClick"),
    t("mouse.click.back"),
    t("mouse.click.forward"),
    t("mouse.fn.sniper"),
    t("mouse.fn.dpiDown"),
    t("mouse.fn.dpiUp"),
    t("mouse.g502.profileSwitch"),
    t("mouse.g502.tiltRight"),
    t("mouse.g502.tiltLeft"),
  ];
}

/**
 * The buttons of the G502 X PLUS and G502 X LIGHTSPEED in the order of their profile slots, which is not the G502 HERO's: its factory profile has
 * DPI Shift before forward, tilt left before tilt right and both before the DPI buttons. A tester pressed 5, 9, 10 and
 * 11 (issue #490).
 */
function g502XButtonNames(): string[] {
  return [
    t("mouse.click.left"),
    t("mouse.click.right"),
    t("mouse.g502.wheelClick"),
    t("mouse.click.back"),
    t("mouse.fn.sniper"),
    t("mouse.click.forward"),
    t("mouse.g502.tiltLeft"),
    t("mouse.g502.tiltRight"),
    t("mouse.g502.profileSwitch"),
    t("mouse.fn.dpiUp"),
    t("mouse.fn.dpiDown"),
  ];
}

/** Labels of the models that have a list; the other models get generic names. */
function modelButtonNames(productId: number): string[] | undefined {
  if (productId === G502_X_PLUS || productId === G502_X_WIRELESS) return g502XButtonNames();
  if (isG502(productId)) return g502ButtonNames();
  if (productId === G604) return g604ButtonNames();
  return undefined;
}

export function mouseButtonName(productId: number, index: number): string {
  return modelButtonNames(productId)?.[index] ?? t("mouse.button.generic", { n: index + 1 });
}

export const MOUSE_CLICKS: { button: number; label: string }[] = [
  { button: 1, get label() { return t("mouse.click.left"); } },
  { button: 2, get label() { return t("mouse.click.right"); } },
  { button: 3, get label() { return t("mouse.click.middle"); } },
  { button: 4, get label() { return t("mouse.click.back"); } },
  { button: 5, get label() { return t("mouse.click.forward"); } },
];

const CTRL = 1;
/** What people know by its name, not by its keys. The letter is the one on the keycap: its key depends on the layout. */
/** A shortcut most programs know, by the letter its key types (its place changes with the layout) or by the key itself. */
export interface Command { modifiers: number; letter?: string; usage?: number; window?: boolean; label: string }
const [SHIFTED, ALTED, WINDOWS] = [0x02, 0x04, 0x08];

export const COMMANDS: Command[] = [
  { modifiers: CTRL, letter: "C", get label() { return t("mouse.command.copy"); } },
  { modifiers: CTRL, letter: "V", get label() { return t("mouse.command.paste"); } },
  { modifiers: CTRL, letter: "X", get label() { return t("mouse.command.cut"); } },
  { modifiers: CTRL, letter: "A", get label() { return t("mouse.command.selectAll"); } },
  { modifiers: CTRL, letter: "Z", get label() { return t("mouse.command.undo"); } },
  { modifiers: CTRL, letter: "Y", get label() { return t("mouse.command.redo"); } },
  { modifiers: CTRL, letter: "S", get label() { return t("mouse.command.save"); } },
  { modifiers: CTRL, letter: "F", get label() { return t("mouse.command.find"); } },
  { modifiers: CTRL, letter: "N", get label() { return t("mouse.command.new"); } },
  { modifiers: CTRL, letter: "O", get label() { return t("mouse.command.open"); } },
  { modifiers: CTRL, letter: "T", get label() { return t("mouse.command.newTab"); } },
  { modifiers: CTRL, letter: "W", get label() { return t("mouse.command.closeTab"); } },
  { modifiers: CTRL, usage: 0x2b, get label() { return t("mouse.command.nextTab"); } },
  { modifiers: CTRL | SHIFTED, usage: 0x2b, get label() { return t("mouse.command.previousTab"); } },
  // The keypad's + and -: the others move with the layout.
  { modifiers: CTRL, usage: 0x57, get label() { return t("mouse.command.zoomIn"); } },
  { modifiers: CTRL, usage: 0x56, get label() { return t("mouse.command.zoomOut"); } },
  { modifiers: CTRL, usage: 0x27, get label() { return t("mouse.command.zoomReset"); } },
  { modifiers: ALTED, usage: 0x2b, window: true, get label() { return t("mouse.command.switchWindow"); } },
  { modifiers: WINDOWS, letter: "D", window: true, get label() { return t("mouse.command.showDesktop"); } },
  { modifiers: WINDOWS, letter: "L", window: true, get label() { return t("mouse.command.lock"); } },
  { modifiers: 0, usage: 0x46, window: true, get label() { return t("mouse.command.screenshot"); } },
];

export const commandOf = (modifiers: number, key: number) =>
  COMMANDS.find((c) => c.modifiers === modifiers && (c.usage ? c.usage === key : c.letter === keyLabel(key)));

export const SPECIAL_FUNCTIONS: { value: SpecialFunction; label: string }[] = [
  { value: "dpi_up", get label() { return t("mouse.fn.dpiUp"); } },
  { value: "dpi_down", get label() { return t("mouse.fn.dpiDown"); } },
  { value: "dpi_cycle", get label() { return t("mouse.fn.dpiCycle"); } },
  { value: "dpi_default", get label() { return t("mouse.fn.dpiDefault"); } },
  { value: "dpi_shift", get label() { return t("mouse.fn.sniper"); } },
  { value: "profile_next", get label() { return t("mouse.fn.profileNext"); } },
  { value: "profile_prev", get label() { return t("mouse.fn.profilePrev"); } },
  { value: "profile_cycle", get label() { return t("mouse.fn.profileCycle"); } },
  { value: "g_shift", label: "G-Shift" },
  { value: "tilt_left", get label() { return t("mouse.fn.tiltLeft"); } },
  { value: "tilt_right", get label() { return t("mouse.fn.tiltRight"); } },
  { value: "scroll_up", get label() { return t("mouse.fn.scrollUp"); } },
  { value: "scroll_down", get label() { return t("mouse.fn.scrollDown"); } },
  { value: "battery_status", get label() { return t("mouse.fn.batteryStatus"); } },
  { value: "mode_switch", get label() { return t("mouse.fn.modeSwitch"); } },
  { value: "host_switch", get label() { return t("mouse.fn.hostSwitch"); } },
  { value: "no_action", get label() { return t("mouse.fn.noAction"); } },
];

export const CONSUMER_KEYS: { usage: number; label: string }[] = [
  { usage: 0xcd, get label() { return t("mouse.media.playPause"); } },
  { usage: 0xb5, get label() { return t("mouse.media.next"); } },
  { usage: 0xb6, get label() { return t("mouse.media.previous"); } },
  { usage: 0xb7, get label() { return t("mouse.media.stop"); } },
  { usage: 0xe2, get label() { return t("mouse.media.mute"); } },
  { usage: 0xe9, get label() { return t("mouse.media.volumeUp"); } },
  { usage: 0xea, get label() { return t("mouse.media.volumeDown"); } },
  { usage: 0x192, get label() { return t("mouse.media.calculator"); } },
  { usage: 0x194, get label() { return t("mouse.media.fileExplorer"); } },
  { usage: 0x18a, get label() { return t("mouse.media.mail"); } },
  { usage: 0x223, get label() { return t("mouse.media.browserHome"); } },
  { usage: 0x224, get label() { return t("mouse.media.browserBack"); } },
  { usage: 0x225, get label() { return t("mouse.media.browserForward"); } },
  { usage: 0x227, get label() { return t("mouse.media.browserRefresh"); } },
];

export const MODIFIERS: { bit: number; label: string }[] = [
  { bit: 0x01, label: "Ctrl" },
  { bit: 0x02, label: "Shift" },
  { bit: 0x04, label: "Alt" },
  { bit: 0x08, label: "Win" },
  { bit: 0x40, label: "Alt Gr" },
];

/**
 * LED zone names by HID++ location (1 = primary, 2 = logo). The G502 HERO Wireless reports the same
 * locations as the wired G502 HERO, but there location 1 lights the G logo and 2 the DPI indicator
 * (issue #28).
 */
export function ledZoneName(productId: number, location: number): string {
  if (productId === G502_HERO && location === 1) return t("mouse.zone.dpiIndicator");
  if (productId === G502_HERO && location === 2) return t("mouse.zone.gLogo");
  if (productId === G502_HERO_WIRELESS && location === 1) return t("mouse.zone.gLogo");
  if (productId === G502_HERO_WIRELESS && location === 2) return t("mouse.zone.dpiIndicator");
  if (location === 1) return t("mouse.zone.main");
  if (location === 2) return t("mouse.zone.logo");
  return t("mouse.zone.generic", { n: location });
}

/** Media usages by name, for a key table entry. */
function mediaNames(): Record<number, string> {
  return {
    ...Object.fromEntries(CONSUMER_KEYS.map((k) => [k.usage, k.label])),
    0x183: t("mouse.media.player"),
    0x196: t("mouse.media.browser"),
  };
}

/** What an entry of a keyboard's key table does, as the page shows it. A modifier's bit k is the key with usage
 * 0xe0 + k, so it reads like that key. */
export function keyActionLabel(action: KeyAction, legends: Legends = systemLegends()): string {
  switch (action.type) {
    case "key": return action.usage === 0 ? t("mouse.key.disabled") : keyLabel(action.usage, legends);
    case "modifier": {
      const bit = Math.log2(action.bit);
      return Number.isInteger(bit) ? keyLabel(0xe0 + bit, legends) : t("mouse.key.modifiersRaw", { code: action.bit.toString(16).padStart(2, "0") });
    }
    case "media": return mediaNames()[action.usage] ?? t("mouse.key.mediaRaw", { code: action.usage.toString(16).padStart(3, "0") });
    case "fn": return "Fn";
    case "other": return action.bytes.map((b) => b.toString(16).padStart(2, "0")).join(" ");
  }
}

export function reportRateLabel(ms: number): string {
  return `${Math.round(1000 / ms)} Hz`;
}
