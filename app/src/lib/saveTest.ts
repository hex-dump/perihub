// The optional save test of "Test my device": one small change PeriHub already knows how to make, made the way the
// device's own page makes it, read back, read again after the device was unplugged and plugged back in, put back,
// and, where PeriHub undoes a change by itself, left to that undo. This is the only part of the wizard that writes:
// it starts only after the tester presses its button, never in read-only mode, and only through WriteTestApi (the
// readings of reportWizard.ts stay read-only). Which change, and what keeps the device safe while it is made, comes
// from the family of the device: each protection listed here is one the code of that family has.
import type {
  api as Api, BlindValue, DeviceStatus, G300Info, G300Settings, MouseInfo, MouseState, PeripheralInfo, UnsupportedReceiverDevice,
} from "./api";
import { errorText } from "./api";
import { blindText } from "./blind";
import { colorName } from "./g300";
import { inEnglish, t, type MessageKey } from "./i18n/index.svelte";
import type { Answer, Probed, Target } from "./reportWizard";
import { lightsDrivable } from "./logitechFeatures";
import type { CheckResult } from "./machineReport";

export type { CheckResult };

/** What the test checks, by the id the report's block and tools/triage.py use. */
export type CheckId = "write_roundtrip" | "found_again" | "kept_after_replug" | "restored" | "undo_restored";
export const CHECK_IDS: readonly CheckId[] = ["write_roundtrip", "found_again", "kept_after_replug", "restored", "undo_restored"];

export type Family = "logitech-memory" | "g300" | "peripheral" | "logitech-receiver" | "corsair" | "keyboard-lighting";

/** What PeriHub does to keep a device safe, as the panel before the test says it. Each one is listed only for the
 * families whose code does it (see FAMILY_PROTECTIONS). */
export type Protection =
  | "sameSave"
  | "putsBack"
  | "backupMemory"
  | "backupsDialog"
  | "readBackSectors"
  | "validDpi"
  | "autoUndoMouse"
  | "failUndo"
  | "battery"
  | "backupG300"
  | "readBackG300"
  | "validG300"
  | "autoUndoG300"
  | "backupDevice"
  | "validDevice"
  | "readBackDevice"
  | "autoUndoDevice"
  | "profileSafe"
  | "listedCommands"
  | "readBackDpi"
  | "ownDpi"
  | "sessionOnly"
  | "giveBack"
  | "otherPrograms"
  | "sameSend"
  | "notStored"
  | "backResend"
  | "backOwn"
  | "backOwnResend"
  | "backReplug";

const PROTECTION_KEYS: Record<Protection, MessageKey> = {
  sameSave: "settings.wizard.safe.sameSave",
  putsBack: "settings.wizard.safe.putsBack",
  backupMemory: "settings.wizard.safe.backupMemory",
  backupsDialog: "settings.wizard.safe.backupsDialog",
  readBackSectors: "settings.wizard.safe.readBackSectors",
  validDpi: "settings.wizard.safe.validDpi",
  autoUndoMouse: "settings.wizard.safe.autoUndoMouse",
  failUndo: "settings.wizard.safe.failUndo",
  battery: "settings.wizard.safe.battery",
  backupG300: "settings.wizard.safe.backupG300",
  readBackG300: "settings.wizard.safe.readBackG300",
  validG300: "settings.wizard.safe.validG300",
  autoUndoG300: "settings.wizard.safe.autoUndoG300",
  backupDevice: "settings.wizard.safe.backupDevice",
  validDevice: "settings.wizard.safe.validDevice",
  readBackDevice: "settings.wizard.safe.readBackDevice",
  autoUndoDevice: "settings.wizard.safe.autoUndoDevice",
  profileSafe: "settings.wizard.safe.profileSafe",
  listedCommands: "settings.wizard.safe.listedCommands",
  readBackDpi: "settings.wizard.safe.readBackDpi",
  ownDpi: "settings.wizard.safe.ownDpi",
  sessionOnly: "settings.wizard.safe.sessionOnly",
  giveBack: "settings.wizard.safe.giveBack",
  otherPrograms: "settings.wizard.safe.otherPrograms",
  sameSend: "settings.wizard.safe.sameSend",
  notStored: "settings.wizard.safe.notStored",
  backResend: "settings.wizard.safe.backResend",
  backOwn: "settings.wizard.safe.backOwn",
  backOwnResend: "settings.wizard.safe.backOwnResend",
  backReplug: "settings.wizard.safe.backReplug",
};

/** A protection in the words of the interface. */
export const protectionText = (p: Protection): string => t(PROTECTION_KEYS[p]);

/**
 * The protections of each family, in the order the panel shows them. Where they come from in the code:
 * - logitech-memory (mouse.rs): backup_all before every save, Backups… on the mouse page (restore_backup), write_verified
 *   reads every sector back, save_profile accepts only DPI the mouse reports (validate, multiples of its step); on an
 *   experimental save the undo is armed before the first write (undo_at, pending-undo file, finish_pending_undo on the
 *   next connection) and a failed save puts the backup back at once (after_writing); through a receiver
 *   check_battery_for_radio_save refuses below 15 %.
 * - g300 (g300.rs): backup of the three profiles before every save, write_verified with the undo on a mismatch,
 *   encode_profile takes only DPI codes and the four polling rates the G300 stores, undo_at and finish_pending_undo.
 * - peripheral (peripheral/task.rs): backup() of the settings, check_settings against the limits, the read-back that
 *   undoes at once, undo_at and the pending file, undo_waits_for (never one profile's settings on another), the driver's
 *   own command list.
 * - logitech-receiver (logitech.rs): check_dpi, apply_dpi reads the DPI back, reset_dpi on the device's page.
 * - corsair (corsair/device.rs): lighting in software mode only, CONFIRM_WITHIN and release() on any error and on
 *   close, corsair_programs_running refuses while iCUE runs.
 * - keyboard-lighting (peripheral/task.rs set_blind, logitech_g213.rs, corsair_legacy.rs): the page's own Send, the
 *   driver's command list (Io), nothing stored in the keyboard (the module documentation of each driver, from its
 *   sources). Then one of the ways back of lightingBack, chosen by what PeriHub sent before the test.
 */
const FAMILY_PROTECTIONS: Record<Family, Protection[]> = {
  "logitech-memory": ["sameSave", "putsBack", "backupMemory", "backupsDialog", "readBackSectors", "validDpi"],
  g300: ["sameSave", "putsBack", "backupG300", "readBackG300", "validG300", "autoUndoG300"],
  peripheral: ["sameSave", "putsBack", "backupDevice", "validDevice", "readBackDevice", "autoUndoDevice", "profileSafe", "listedCommands"],
  "logitech-receiver": ["sameSave", "putsBack", "validDpi", "readBackDpi", "ownDpi"],
  corsair: ["sameSave", "putsBack", "sessionOnly", "giveBack", "otherPrograms"],
  "keyboard-lighting": ["sameSend", "notStored", "listedCommands"],
};

/** The one change the test makes, and where. */
export type Change =
  | { family: "logitech-memory"; productId: number; profile: number; level: number; experimental: boolean }
  | { family: "g300"; profile: number; level: number }
  | { family: "peripheral"; key: string; setting: "dpi" | "brightness" | "polling"; index: number; save: boolean; light: string }
  | { family: "logitech-receiver"; receiverId: number; slot: number; savedDpi: number | null }
  | { family: "corsair"; productId: number }
  | { family: "keyboard-lighting"; key: string };

export interface SaveTestPlan {
  family: Family;
  change: Change;
  /** The device's name, for the notice of a test that did not finish (set by saveTestPlan). */
  device?: string;
  /** The value before and the one the test sets: numbers, or a colour for the Corsair lighting (checked by eye). */
  from: number | string;
  to: number | string;
  /** Works out the value to set from the one read when the test starts (the device may have changed since the reading). */
  next: (from: number) => number | null;
  /** "device": the device keeps the change in its memory; "app": PeriHub sets it again when the device connects; null:
   * nothing stays, so there is no unplugging check. */
  persists: "device" | "app" | null;
  /** PeriHub undoes the change by itself when it is not kept: the 15 seconds can be checked. */
  undo: boolean;
  /** The change cannot be read back: the tester says what the lights show. */
  visual: boolean;
  protections: Protection[];
}

export type PlanResult = { plan: SaveTestPlan } | { none: MessageKey };

/** Why a device has no save test. */
const WHY = {
  readOnly: "settings.wizard.save.why.readOnly",
  notOpened: "settings.wizard.save.why.notOpened",
  bluetooth: "settings.wizard.save.why.bluetooth",
  pending: "settings.wizard.save.why.pending",
  hostMode: "settings.wizard.save.why.hostMode",
  notRead: "settings.wizard.save.why.notRead",
  factory: "settings.wizard.save.why.factory",
  noValue: "settings.wizard.save.why.noValue",
  blind: "settings.wizard.save.why.blind",
  asleep: "settings.wizard.save.why.asleep",
  lightingOn: "settings.wizard.save.why.lightingOn",
  lightMemory: "settings.wizard.save.why.lightMemory",
  lightsRam: "settings.wizard.save.why.lightsRam",
} satisfies Record<string, MessageKey>;

type Dpi = { min: number; max: number; step: number; list: number[] };

/** One step of DPI up, or down at the top of the range: a value the device itself reports. */
export function nextDpi(from: number, dpi: Dpi): number | null {
  if (dpi.list.length) {
    const at = dpi.list.indexOf(from);
    if (at < 0) return null;
    return dpi.list[at + 1] ?? dpi.list[at - 1] ?? null;
  }
  if (dpi.step <= 0) return null;
  if (from < dpi.min || from > dpi.max || (from - dpi.min) % dpi.step !== 0) return null;
  if (from + dpi.step <= dpi.max) return from + dpi.step;
  return from - dpi.step >= dpi.min ? from - dpi.step : null;
}

/** One step of a percentage up, or down at the top. */
function nextPercent(from: number, step: number): number | null {
  if (step <= 0) return null;
  if (from + step <= 100) return from + step;
  return from - step >= 0 ? from - step : null;
}

/** The next polling rate in the device's list (up, or down at the top). */
function nextRate(from: number, rates: number[]): number | null {
  const at = rates.indexOf(from);
  if (at < 0) return null;
  return rates[at + 1] ?? rates[at - 1] ?? null;
}

const G300_DPI = { min: 250, max: 2500, step: 250, list: [] };
/** The colour the Corsair test shows: plainly different from most lighting. */
export const TEST_COLOUR = "#0000ff";
/** The colour a keyboard's test shows instead when PeriHub last sent it TEST_COLOUR itself: a change the tester can see. */
export const OTHER_TEST_COLOUR = "#ff00ff";

/** A keyboard that cannot report its lighting, whose save test shows one colour and asks the tester (lightingPlan). */
interface LightingKeyboard {
  /** The setting the test sends: one colour for the whole keyboard. */
  colour: string;
  /** The settings its lighting is made of. */
  ids: string[];
  /** Those of them that light the whole keyboard at once: what was sent before the last of them no longer shows. */
  whole: string[];
  /** The choice of its page that gives the keyboard its own lighting back, if it has one. */
  own: [string, BlindValue] | null;
}

/** The keyboards with a lighting save test, by USB id; only settings their pages already send. */
const LIGHTING_KEYBOARDS: Record<string, LightingKeyboard> = {
  // Logitech G213 Prodigy (logitech_g213.rs): five areas, a breathing colour and the effects; the time and brightness
  // change the effect sent last. Nothing PeriHub sends gives it its own lighting back: its sources say it forgets what
  // was sent when it is unplugged.
  "046d:c336": {
    colour: "colour",
    ids: ["colour", "area-1", "area-2", "area-3", "area-4", "area-5", "breathing", "effect", "speed", "brightness"],
    whole: ["colour", "breathing", "effect"],
    own: null,
  },
  // Corsair K55 RGB (corsair_legacy.rs): three zones; "The keyboard itself" gives it its own lighting back.
  "1b1c:1b3d": {
    colour: "colour",
    ids: ["colour", "zone-1", "zone-2", "zone-3", "control"],
    whole: ["colour", "control"],
    own: ["control", { type: "choice", value: "The keyboard itself" }],
  },
};

/** How the lighting of a keyboard that cannot report it goes back after its test. */
export interface LightingBack {
  /** Sent first: the keyboard's own lighting (the Corsair K55 RGB's "The keyboard itself"). */
  own: [string, BlindValue] | null;
  /** Then what PeriHub sent before the test, again, in the order it was sent, as the page shows it. */
  resend: [string, BlindValue][];
  /** Nothing to send: the tester unplugs the keyboard and plugs it back in, which gives it its own lighting back. */
  replug: boolean;
  /** How, in English, for the report. */
  text: string;
}

/** How a keyboard's lighting goes back, from what PeriHub sent to it since it was connected (blind_order, and each
 * setting's last value, which its page shows). PeriHub cannot read the lighting, so it never claims to put back what
 * other software set: the keyboard's own lighting comes back through its own choice (the K55 RGB) or by unplugging it
 * (the G213, when PeriHub sent nothing that lights the whole keyboard). */
export function lightingBack(info: PeripheralInfo, k: LightingKeyboard): LightingBack {
  const label = (id: string) => info.blind.find((b) => b.id === id)?.label ?? id;
  const sent = (info.blind_order ?? []).flatMap((id): [string, BlindValue][] => {
    const last = k.ids.includes(id) ? info.blind.find((b) => b.id === id)?.last : null;
    return last ? [[id, last]] : [];
  });
  const list = (s: [string, BlindValue][]) => s.map(([id, v]) => label(id) + " = " + inEnglish(() => blindText(v))).join(", ");
  if (k.own) {
    const own = "PeriHub gave the lighting back to the keyboard itself (" + label(k.own[0]) + " = " + inEnglish(() => blindText(k.own![1])) + ")";
    const text = sent.length ? own + ", then sent again what it had sent since the keyboard was connected: " + list(sent) : own;
    return { own: k.own, resend: sent, replug: false, text };
  }
  const from = sent.map(([id]) => k.whole.includes(id)).lastIndexOf(true);
  if (from < 0) {
    return {
      own: null,
      resend: [],
      replug: true,
      text: "the tester unplugged the keyboard and plugged it back in, for its own lighting: PeriHub had sent it nothing that lights the whole keyboard to send again",
    };
  }
  const resend = sent.slice(from);
  return { own: null, resend, replug: false, text: "PeriHub sent again the lighting it had sent last, as its page shows it: " + list(resend) };
}

/** The save test of a keyboard that cannot report its lighting (LIGHTING_KEYBOARDS), or null for another device. */
function lightingPlan(info: PeripheralInfo): PlanResult | null {
  const k = LIGHTING_KEYBOARDS[info.key];
  if (!k) return null;
  const colour = info.blind.find((b) => b.id === k.colour && b.kind.type === "color");
  if (!colour) return { none: WHY.noValue };
  const back = lightingBack(info, k);
  const takesOver = !!info.takes_over;
  const way: Protection = back.replug ? "backReplug" : !back.own ? "backResend" : back.resend.length ? "backOwnResend" : "backOwn";
  const protections: Protection[] = [...FAMILY_PROTECTIONS["keyboard-lighting"]];
  if (takesOver) protections.push("giveBack", "otherPrograms");
  protections.push(way);
  return {
    plan: {
      family: "keyboard-lighting",
      change: { family: "keyboard-lighting", key: info.key },
      from: "",
      to: colour.last?.value === TEST_COLOUR ? OTHER_TEST_COLOUR : TEST_COLOUR,
      next: () => null,
      // The keyboard forgets it when unplugged: nothing to check after unplugging. A keyboard PeriHub takes over
      // gives itself back after 20 seconds unless kept (only checked when it started on its own lighting).
      persists: null,
      undo: takesOver && !back.resend.length,
      visual: true,
      protections,
    },
  };
}

/** A Logitech mouse with onboard memory that can be saved to on this connection. */
function mousePlan(m: MouseInfo, s: MouseState | null): PlanResult {
  if (typeof m.bluetooth === "number") return { none: WHY.bluetooth };
  if (!m.writable || !(m.verified || m.experimental)) return { none: WHY.readOnly };
  if (m.pending_undo) return { none: WHY.pending };
  if (m.host_mode) return { none: WHY.hostMode };
  if (!s) return { none: WHY.notRead };
  // A mouse that never had a save uses its factory profiles: its first save writes a whole new profile list.
  if (s.profile_list !== "own") return { none: WHY.factory };
  const profile = s.profiles.find((p) => p.number === s.active_profile);
  if (!profile) return { none: WHY.hostMode };
  const levels = profile.settings.dpi_levels;
  const level = profile.settings.default_dpi_index;
  const from = levels[level];
  // save_profile refuses levels that are not multiples of the step: such a profile cannot be saved as it is.
  const off = (d: number) => m.dpi.step > 0 && (d - m.dpi.min) % m.dpi.step !== 0;
  const next = (v: number) => nextDpi(v, m.dpi);
  const to = from === undefined ? null : next(from);
  if (to === null || levels.some(off)) return { none: WHY.noValue };
  const protections = [...FAMILY_PROTECTIONS["logitech-memory"]];
  if (m.experimental) protections.push("autoUndoMouse", "failUndo");
  if (m.receiver) protections.push("battery");
  return {
    plan: {
      family: "logitech-memory",
      change: { family: "logitech-memory", productId: m.product_id, profile: profile.number, level, experimental: m.experimental },
      from,
      to,
      next,
      persists: "device",
      // Only an experimental save is undone by itself (mouse.rs backup_before_writing).
      undo: m.experimental,
      visual: false,
      protections,
    },
  };
}

function g300Plan(info: G300Info): PlanResult {
  if (!info.editable) return { none: WHY.readOnly };
  if (info.pending_undo) return { none: WHY.pending };
  const profile = info.profiles[info.active_profile - 1];
  // Without a polling rate or a default level read, a save would set one: not a change of one value.
  if (!profile || profile.report_rate_hz === null || profile.default_level === null) return { none: WHY.notRead };
  const level = info.active_level;
  const from = profile.dpi_levels[level];
  const next = (v: number) => nextDpi(v, G300_DPI);
  const to = from === undefined ? null : next(from);
  if (to === null) return { none: WHY.noValue };
  return {
    plan: {
      family: "g300",
      change: { family: "g300", profile: profile.number, level },
      from,
      to,
      next,
      persists: "device",
      undo: true,
      visual: false,
      protections: [...FAMILY_PROTECTIONS.g300],
    },
  };
}

function peripheralPlan(info: PeripheralInfo): PlanResult {
  if (!info.editable || info.problem) return { none: WHY.readOnly };
  if (!info.readable) return lightingPlan(info) ?? { none: WHY.blind };
  if (info.pending_undo) return { none: WHY.pending };
  const base = { family: "peripheral" as const, key: info.key, save: info.can_save };
  const plan = (change: Change, from: number, to: number, next: (v: number) => number | null): PlanResult => ({
    plan: {
      family: "peripheral",
      change,
      from,
      to,
      next,
      // A change that is not saved lives in the device's RAM: unplugging it is no test of anything.
      persists: info.can_save ? "device" : null,
      undo: true,
      visual: false,
      protections: [...FAMILY_PROTECTIONS.peripheral],
    },
  });
  const dpi = info.limits.dpi;
  const levels = info.settings.dpi_levels;
  if (info.kind === "mouse" && dpi && levels.length) {
    const index = Math.min(Math.max((info.active_dpi ?? 1) - 1, 0), levels.length - 1);
    const off = (d: number) => d < dpi.min || d > dpi.max || (dpi.step > 0 && (d - dpi.min) % dpi.step !== 0);
    const next = (v: number) => nextDpi(v, { ...dpi, list: [] });
    const to = levels.some(off) ? null : next(levels[index]);
    if (to !== null) return plan({ ...base, setting: "dpi", index, light: "" }, levels[index], to, next);
  }
  const index = info.settings.leds.findIndex((l, i) => l.brightness !== null && (info.limits.leds[i]?.brightness_step ?? 0) > 0);
  if (index >= 0) {
    const step = info.limits.leds[index].brightness_step!;
    const from = info.settings.leds[index].brightness!;
    const next = (v: number) => nextPercent(v, step);
    const to = next(from);
    if (to !== null) return plan({ ...base, setting: "brightness", index, light: info.limits.leds[index].name }, from, to, next);
  }
  const rates = info.limits.polling_hz;
  if (info.settings.polling_hz !== null && rates.length > 1) {
    const from = info.settings.polling_hz;
    const next = (v: number) => nextRate(v, rates);
    const to = next(from);
    if (to !== null) return plan({ ...base, setting: "polling", index: 0, light: "" }, from, to, next);
  }
  return { none: WHY.noValue };
}

function receiverPlan({ receiver, device }: Extract<Target, { type: "logitech" }>, p: Probed): PlanResult {
  if (device.read_only) return { none: WHY.readOnly };
  // A keyboard PeriHub drives is not read-only: the test has no change for it, and the report must not say it has none
  // because PeriHub only reads it (issue #253). One that saves its startup effects and light timers has a page for that.
  if (!device.dpi && lightsDrivable(device)) return { none: p.live?.light_memory ? WHY.lightMemory : WHY.lightsRam };
  if (!device.dpi || device.onboard) return { none: WHY.readOnly };
  if (!receiver.open_slots.includes(device.slot)) return { none: WHY.asleep };
  if (!p.live || p.live.dpi === null) return { none: WHY.notRead };
  const caps: Dpi = device.dpi;
  const next = (v: number) => nextDpi(v, caps);
  const to = next(p.live.dpi);
  if (to === null) return { none: WHY.noValue };
  return {
    plan: {
      family: "logitech-receiver",
      change: { family: "logitech-receiver", receiverId: receiver.product_id, slot: device.slot, savedDpi: p.live.saved_dpi },
      from: p.live.dpi,
      to,
      next,
      // The device's RAM: PeriHub sets the DPI again every time the device connects (logitech.rs saved_dpi).
      persists: "app",
      undo: false,
      visual: false,
      protections: [...FAMILY_PROTECTIONS["logitech-receiver"]],
    },
  };
}

/** The save test for the device just read, or why there is none. */
export function saveTestPlan(p: Probed): PlanResult {
  const r = planFor(p);
  if ("plan" in r) r.plan.device = p.candidate.name;
  return r;
}

function planFor(p: Probed): PlanResult {
  const c = p.candidate;
  const tg = c.target;
  switch (tg.type) {
    case "mouse":
      return mousePlan(tg.mouse, p.mouseState);
    case "unopened":
      return { none: WHY.notOpened };
    case "g300":
      return g300Plan(tg.info);
    case "peripheral":
      return peripheralPlan(tg.info);
    case "logitech":
      return receiverPlan(tg, p);
    case "corsair":
      if (tg.info.read_only) return { none: WHY.readOnly };
      if (tg.info.leds === 0) return { none: WHY.noValue };
      if (tg.info.lighting) return { none: WHY.lightingOn };
      return {
        plan: {
          family: "corsair",
          change: { family: "corsair", productId: tg.info.product_id },
          from: "",
          to: TEST_COLOUR,
          next: () => null,
          persists: null,
          undo: true,
          visual: true,
          protections: [...FAMILY_PROTECTIONS.corsair],
        },
      };
    default:
      return { none: WHY.readOnly };
  }
}

/** What a device offers to test, from what the status says of it (without reading it): for the prompt that asks for
 * the checks still missing. Coarser than saveTestPlan, which also needs the reading. */
export function saveTestOffers(tg: Target): { save: boolean; replug: boolean; undo: boolean } {
  const none = { save: false, replug: false, undo: false };
  switch (tg.type) {
    case "mouse": {
      const m = tg.mouse;
      const ok = typeof m.bluetooth !== "number" && m.writable && (m.verified || m.experimental) && m.profile_list === "own";
      return ok ? { save: true, replug: true, undo: m.experimental } : none;
    }
    case "g300":
      return tg.info.editable ? { save: true, replug: true, undo: true } : none;
    case "peripheral": {
      const i = tg.info;
      if (i.editable && !i.problem && !i.readable && LIGHTING_KEYBOARDS[i.key]) return { save: true, replug: false, undo: !!i.takes_over };
      return i.editable && !i.problem && i.readable ? { save: true, replug: i.can_save, undo: true } : none;
    }
    case "logitech": {
      const d: UnsupportedReceiverDevice = tg.device;
      return !d.read_only && d.dpi && !d.onboard ? { save: true, replug: true, undo: false } : none;
    }
    case "corsair":
      return tg.info.leds > 0 && !tg.info.read_only ? { save: true, replug: false, undo: true } : none;
    default:
      return none;
  }
}

/** What the test changes, in the words of the interface: "the DPI of level 2 of profile 1". */
export function changeText(plan: Pick<SaveTestPlan, "change">): string {
  const c = plan.change;
  switch (c.family) {
    case "logitech-memory":
    case "g300":
      return t("settings.wizard.save.what.level", { level: c.level + 1, profile: c.profile });
    case "peripheral":
      return c.setting === "dpi"
        ? t("settings.wizard.save.what.dpiLevel", { level: c.index + 1 })
        : c.setting === "brightness"
          ? t("settings.wizard.save.what.brightness", { light: c.light })
          : t("settings.wizard.save.what.polling");
    case "logitech-receiver":
      return t("settings.wizard.save.what.dpi");
    case "corsair":
    case "keyboard-lighting":
      return t("settings.wizard.save.what.lighting");
  }
}

/** A value as the tester sees it: "1600 DPI", "40 %", "1000 Hz", or the colour's name. */
export function valueText(plan: Pick<SaveTestPlan, "change" | "visual">, value: number | string): string {
  if (plan.visual) return colorName(String(value));
  if (plan.change.family === "peripheral") {
    if (plan.change.setting === "brightness") return value + " %";
    if (plan.change.setting === "polling") return value + " Hz";
  }
  return value + " DPI";
}

// ---- Running it ----

/** What the save test may call: the readings it compares, and the writes the device pages already make. */
export type WriteTestApi = Pick<
  typeof Api,
  | "status"
  | "readOnly"
  | "mouseState"
  | "saveProfile"
  | "keepChanges"
  | "undoLastWrite"
  | "g300Info"
  | "g300Save"
  | "g300KeepChanges"
  | "g300UndoLastWrite"
  | "peripheralInfo"
  | "peripheralChange"
  | "peripheralKeepChanges"
  | "peripheralUndo"
  | "logitechLive"
  | "logitechSetDpi"
  | "logitechResetDpi"
  | "corsairSetLighting"
  | "corsairLightingOff"
  | "peripheralSetBlind"
  | "saveTestBegin"
  | "saveTestEnd"
  | "saveTestNote"
  | "saveTestDrop"
>;

export type StepId = "write" | "replug" | "restore" | "undo";

export interface TestStep {
  id: StepId;
  state: "wait" | "run" | "ok" | "fail" | "skip";
  detail?: string;
}

/** What the test waits for from the tester, shown with the step. */
export type Waiting =
  | null
  | { kind: "unplug" }
  /** `cable`: the mouse is back already, but on a connection PeriHub only reads it on (its receiver). */
  | { kind: "plug"; cable?: boolean }
  | { kind: "undo"; seconds: number }
  | { kind: "ask"; question: "colour" | "back" };

export interface TestControl {
  progress(steps: TestStep[], waiting: Waiting): void;
  /** For what cannot be read back: what the tester sees. */
  ask(question: "colour" | "back"): Promise<Answer>;
  /** The tester pressed Skip on what the test waits for; the test sets it back. */
  skip: boolean;
  /** The wizard was left: what is left is skipped, and the old value still goes back. */
  cancelled: boolean;
  sleep?: (ms: number) => Promise<void>;
}

export interface SaveTestOptions {
  replug: boolean;
  undo: boolean;
}

export interface SaveTestResult {
  checks: Record<CheckId, CheckResult>;
  /** The lines of the report, in English. */
  lines: string[];
  /** The device still holds the test's value: PeriHub puts the old one back once its USB cable is connected. */
  waitsForCable: boolean;
}

/** How often the status is asked while the tester unplugs the device, and how long the test waits for each half. */
export const POLL_MS = 500;
export const UNPLUG_WAIT_MS = 120_000;
/** The core undoes a change 20 seconds after it (the interface says 15): a little more than that. */
export const UNDO_WAIT_MS = 40_000;
/** A device that is back may need a moment before it answers its first reading. */
const REREAD_TRIES = 10;

/** Every check of a plan before the test runs: "skipped" (also a check the tester left out), or "n/a" where the device
 * has nothing to check. */
export function initialChecks(plan: SaveTestPlan | null): Record<CheckId, CheckResult> {
  const replug: CheckResult = plan?.persists ? "skipped" : "n/a";
  return {
    write_roundtrip: plan ? "skipped" : "n/a",
    found_again: replug,
    kept_after_replug: replug,
    restored: plan ? "skipped" : "n/a",
    undo_restored: plan?.undo ? "skipped" : "n/a",
  };
}

interface Device {
  read(): Promise<number | string>;
  write(value: number | string): Promise<void>;
  /** Puts the value from before back: a write of it, except on a device PeriHub sets again at every connection. */
  restore(value: number | string): Promise<void>;
  /** Stops the 15-second undo of the last write (nothing where there is none). */
  keep(): Promise<void>;
  /** Puts the last backup back, when the undo did not come by itself. */
  undoNow(): Promise<void>;
  present(status: DeviceStatus): boolean;
  /** It is there, but on a connection PeriHub only reads it on: not `present` for the test, which has a value to put back. */
  readHere?(status: DeviceStatus): boolean;
  /** For lighting that cannot be read back: how it goes back, once the test has sent its colour. */
  wayBack?(): LightingBack | null;
}

const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value));

function device(c: Change, io: WriteTestApi): Device {
  switch (c.family) {
    case "logitech-memory": {
      const profile = async () => {
        const p = (await io.mouseState()).profiles.find((x) => x.number === c.profile);
        if (!p) throw new Error("profile " + c.profile + " is not there any more");
        return p;
      };
      const write = async (v: number | string) => {
        const settings = clone((await profile()).settings);
        settings.dpi_levels[c.level] = Number(v);
        await io.saveProfile(c.profile, settings);
      };
      return {
        read: async () => (await profile()).settings.dpi_levels[c.level],
        write,
        restore: write,
        // Also when the test started on a connection without the undo: a mouse unplugged from its cable may be back
        // through its receiver, where every save is undone unless it is kept (#379). Without an undo this does nothing.
        keep: async () => {
          if ((await io.keepChanges()) === false) throw new Error("PeriHub undid the save before it was kept");
        },
        undoNow: async () => {
          await io.undoLastWrite();
        },
        // Unplugged from its cable, a mouse whose receiver is connected too comes back through it at once. Where PeriHub
        // only reads it there (a memory format nobody has saved to on that model, such as 10 on a G502 X Wireless, #490)
        // the old value cannot go back: the test waits for the cable.
        present: (s) => s.mouse?.product_id === c.productId && s.mouse.writable,
        readHere: (s) => s.mouse?.product_id === c.productId && !s.mouse.writable && s.mouse.writable_format,
      };
    }
    case "g300": {
      const profile = async () => {
        const p = (await io.g300Info()).profiles[c.profile - 1];
        if (!p) throw new Error("profile " + c.profile + " is not there any more");
        return p;
      };
      const write = async (v: number | string) => {
        const p = await profile();
        // The same settings as the G300 page's editor starts from, with one DPI level changed.
        const settings: G300Settings = {
          color: p.color,
          report_rate_hz: p.report_rate_hz ?? 1000,
          dpi_levels: p.dpi_levels.map((d, i) => (i === c.level ? Number(v) : d)),
          default_level: p.default_level ?? 0,
          shift_dpi: p.shift_dpi,
          buttons: clone(p.buttons),
        };
        await io.g300Save(c.profile, settings);
      };
      return {
        read: async () => (await profile()).dpi_levels[c.level],
        write,
        restore: write,
        keep: async () => {
          await io.g300KeepChanges();
        },
        undoNow: async () => {
          await io.g300UndoLastWrite();
        },
        present: (s) => s.g300 !== null,
      };
    }
    case "peripheral": {
      const valueOf = (info: PeripheralInfo) =>
        c.setting === "dpi"
          ? info.settings.dpi_levels[c.index]
          : c.setting === "brightness"
            ? (info.settings.leds[c.index]?.brightness ?? NaN)
            : (info.settings.polling_hz ?? NaN);
      const write = async (v: number | string) => {
        const info = await io.peripheralInfo(c.key);
        const wanted = clone(info.settings);
        if (c.setting === "dpi") wanted.dpi_levels[c.index] = Number(v);
        else if (c.setting === "brightness") wanted.leds[c.index].brightness = Number(v);
        else wanted.polling_hz = Number(v);
        await io.peripheralChange(c.key, wanted, c.save, info.active_profile);
      };
      return {
        read: async () => valueOf(await io.peripheralInfo(c.key)),
        write,
        restore: write,
        keep: async () => {
          await io.peripheralKeepChanges(c.key);
        },
        undoNow: async () => {
          await io.peripheralUndo(c.key);
        },
        present: (s) => s.peripherals.some((p) => p.key === c.key),
      };
    }
    case "logitech-receiver": {
      return {
        read: async () => (await io.logitechLive(c.receiverId, c.slot)).dpi ?? NaN,
        write: (v) => io.logitechSetDpi(c.receiverId, c.slot, Number(v)),
        // PeriHub set no DPI before the test: it stops setting one, and the device has its own back.
        restore: async (v) => {
          if (c.savedDpi === null) await io.logitechResetDpi(c.receiverId, c.slot);
          else await io.logitechSetDpi(c.receiverId, c.slot, Number(v));
        },
        keep: async () => {},
        undoNow: async () => {},
        present: (s) =>
          s.receivers.some((r) => r.product_id === c.receiverId && r.open_slots.includes(c.slot) && r.unsupported.some((d) => d.slot === c.slot)),
      };
    }
    case "corsair": {
      const lighting = async () => (await io.status()).corsair.find((i) => i.product_id === c.productId)?.lighting ?? "";
      return {
        read: lighting,
        write: async (v) => {
          await io.corsairSetLighting(c.productId, String(v));
        },
        restore: () => io.corsairLightingOff(c.productId),
        keep: async () => {},
        undoNow: () => io.corsairLightingOff(c.productId),
        present: (s) => s.corsair.some((i) => i.product_id === c.productId),
      };
    }
    case "keyboard-lighting": {
      const k = LIGHTING_KEYBOARDS[c.key];
      if (!k) throw new Error(c.key + " has no lighting test");
      const send = async (id: string, value: BlindValue) => {
        await io.peripheralSetBlind(c.key, id, value);
      };
      let back: LightingBack | null = null;
      return {
        read: async () => ((await io.status()).peripherals.find((p) => p.key === c.key)?.taken_over ? "on" : ""),
        write: async (v) => {
          // What goes back is what PeriHub had sent when the test began, as the page shows it, before its colour.
          if (!back) {
            const info = (await io.status()).peripherals.find((p) => p.key === c.key);
            if (!info) throw new Error("the keyboard is not connected");
            back = lightingBack(info, k);
          }
          await send(k.colour, { type: "color", value: String(v) });
        },
        // Nothing was sent if the way back is not known yet. Unplugging is the tester's (run waits for it).
        restore: async () => {
          if (!back || back.replug) return;
          for (const [id, value] of back.own ? [back.own, ...back.resend] : back.resend) await send(id, value);
        },
        keep: async () => {
          const info = (await io.status()).peripherals.find((p) => p.key === c.key);
          if (info?.takes_over && info.taken_over) await io.peripheralKeepChanges(c.key);
        },
        undoNow: async () => {
          await io.peripheralUndo(c.key);
        },
        present: (s) => s.peripherals.some((p) => p.key === c.key),
        wayBack: () => back,
      };
    }
  }
}

/** The words of an answer for the checks: "unsure" and "skipped" check nothing. */
const fromAnswer = (a: Answer): CheckResult => (a === "yes" ? "passed" : a === "no" ? "failed" : "skipped");

/**
 * Runs the save test: changes the value, reads it back, keeps it for the unplugging check, puts the old value back and,
 * if asked, lets the 15 seconds run out on the change once more. Every check that does not run stays "skipped". The old
 * value goes back whatever happens before, also when the tester leaves the wizard (ctl.cancelled); if PeriHub closes or
 * the window is closed first, PeriHub puts it back as soon as the device is there (the note made before each write,
 * see save_test.rs), with or without a window.
 */
export async function runSaveTest(
  plan: SaveTestPlan,
  io: WriteTestApi,
  options: SaveTestOptions,
  ctl: TestControl,
): Promise<SaveTestResult> {
  const began = { on: false };
  try {
    return await run(plan, io, options, ctl, began);
  } finally {
    // What the test could not put back goes back now that it is over.
    if (began.on) await io.saveTestEnd(plan.change).catch(() => {});
  }
}

async function run(
  plan: SaveTestPlan,
  io: WriteTestApi,
  options: SaveTestOptions,
  ctl: TestControl,
  began: { on: boolean },
): Promise<SaveTestResult> {
  const sleep = ctl.sleep ?? ((ms: number) => new Promise<void>((r) => setTimeout(r, ms)));
  const dev = device(plan.change, io);
  const checks = initialChecks(plan);
  const details: Partial<Record<CheckId, string>> = {};
  const replug = !!plan.persists && options.replug;
  const undo = plan.undo && options.undo;
  const steps: TestStep[] = [
    { id: "write", state: "wait" },
    ...(replug ? [{ id: "replug" as const, state: "wait" as const }] : []),
    { id: "restore", state: "wait" },
    ...(undo ? [{ id: "undo" as const, state: "wait" as const }] : []),
  ];
  let waiting: Waiting = null;
  /** The last status seen has the device on a connection PeriHub only reads it on. */
  let elsewhere = false;
  let waitsForCable = false;
  const show = () => ctl.progress(steps.map((s) => ({ ...s })), waiting);
  const set = (id: StepId, state: TestStep["state"], detail?: string) => {
    const s = steps.find((x) => x.id === id);
    if (s) Object.assign(s, { state, detail });
    show();
  };
  const english = (v: number | string) => inEnglish(() => valueText(plan, v));
  const lines = () => {
    const kept = plan.persists === "device" ? ", saved to the device's memory" : plan.persists === "app" ? ", set again by PeriHub at every connection" : ", for this session only";
    const what = inEnglish(() => changeText(plan));
    return [
      "Save test (run by PeriHub after the tester agreed, " + plan.family + "): " + what + ", " + english(plan.from) + " -> " + english(plan.to) + kept,
      ...CHECK_IDS.map((id) => "  " + id + ": " + checks[id] + (details[id] ? " (" + details[id] + ")" : "")),
    ];
  };
  const done = (): SaveTestResult => {
    waiting = null;
    show();
    return { checks, lines: lines(), waitsForCable };
  };

  if (await io.readOnly().catch(() => false)) {
    for (const s of steps) s.state = "skip";
    details.write_roundtrip = "read-only mode is on";
    return done();
  }
  // An earlier test on this device whose old value is not back yet: a new one would take the changed value for the old.
  // Once begun, PeriHub leaves the device to this test until it ends.
  began.on = await io.saveTestBegin(plan.change).catch(() => false);
  if (!began.on) {
    for (const s of steps) s.state = "skip";
    details.write_roundtrip = "an earlier save test on this device has not put its old value back yet";
    return done();
  }
  /** Noted before each write, so that the old value goes back even if PeriHub closes before the test puts it back. */
  const note = async (from: number | string, value: number | string) => {
    if (plan.visual) return;
    const device = plan.device ?? plan.family;
    const test: UnfinishedTest = { device, change: plan.change, from: Number(from), to: Number(value), at: Date.now() };
    await io.saveTestNote(test).catch(() => {
      throw new Error("PeriHub could not note the value to put back, so it changed nothing");
    });
  };
  /** The old value is back and read back: nothing left to put back. */
  const drop = () => io.saveTestDrop(plan.change).catch(() => {});

  const askToPlug = () => {
    waiting = elsewhere ? { kind: "plug", cable: true } : { kind: "plug" };
    show();
  };
  /** Waits until the device is gone (present false) or back: "ok", "skipped" by the tester, or "timeout". */
  const waitFor = async (present: boolean): Promise<"ok" | "skipped" | "timeout"> => {
    for (let waited = 0; ; waited += POLL_MS) {
      if (ctl.cancelled || ctl.skip) {
        ctl.skip = false;
        return "skipped";
      }
      const status = await io.status().catch(() => null);
      if (status) {
        elsewhere = !!dev.readHere?.(status);
        if (dev.present(status) === present) return "ok";
        if (waiting?.kind === "plug" && !!waiting.cable !== elsewhere) askToPlug();
      }
      if (waited >= UNPLUG_WAIT_MS) return "timeout";
      await sleep(POLL_MS);
    }
  };
  /** Asks for the device to be unplugged and plugged back in, and waits for both: "ok", "skipped" or "timeout". */
  const unplugged = async (): Promise<"ok" | "skipped" | "timeout"> => {
    waiting = { kind: "unplug" };
    show();
    const gone = await waitFor(false);
    if (gone === "ok") askToPlug();
    const back = gone === "ok" ? await waitFor(true) : gone;
    waiting = null;
    return back;
  };
  /** Reads, trying again while a device that just came back is opened. */
  const reread = async () => {
    for (let i = 0; ; i++) {
      try {
        return await dev.read();
      } catch (e) {
        if (i + 1 >= REREAD_TRIES || ctl.cancelled) throw e;
        await sleep(1000);
      }
    }
  };

  // 1. The change, read back.
  set("write", "run");
  let before: number | string = plan.from;
  let to: number | string = plan.to;
  let threw = false;
  try {
    if (!plan.visual) {
      before = await dev.read();
      const next = typeof before === "number" ? plan.next(before) : null;
      if (next === null) throw new Error("the value read now (" + before + ") has no step PeriHub can test");
      to = next;
    }
    await note(before, to);
    await dev.write(to);
    if (plan.visual) {
      waiting = { kind: "ask", question: "colour" };
      show();
      checks.write_roundtrip = fromAnswer(await ctl.ask("colour"));
      waiting = null;
      details.write_roundtrip = "seen by the tester";
    } else {
      const back = await dev.read();
      checks.write_roundtrip = back === to ? "passed" : "failed";
      details.write_roundtrip = "read back " + english(back);
    }
  } catch (e) {
    threw = true;
    checks.write_roundtrip = "failed";
    details.write_roundtrip = errorText(e);
  }
  const wrote = checks.write_roundtrip === "passed";
  set("write", wrote ? "ok" : checks.write_roundtrip === "failed" ? "fail" : "skip", details.write_roundtrip);
  // Kept, so that unplugging the device does not undo it (the undo also runs when the device connects again).
  if (wrote) await dev.keep().catch(() => {});

  // 2. Unplugged and plugged back in: found again, and still changed.
  if (replug) {
    if (!wrote || ctl.cancelled) {
      set("replug", "skip");
    } else {
      set("replug", "run");
      waiting = { kind: "unplug" };
      show();
      const gone = await waitFor(false);
      if (gone !== "ok") {
        waiting = null;
        set("replug", "skip", gone === "timeout" ? "not unplugged" : undefined);
      } else {
        askToPlug();
        const back = await waitFor(true);
        waiting = null;
        // On its receiver, where PeriHub only reads it, the mouse was found: only the check with the cable is missing.
        const lost = back === "timeout" && !elsewhere;
        checks.found_again = back === "ok" ? "passed" : lost ? "failed" : "skipped";
        if (back !== "ok" && elsewhere) details.found_again = "back through its receiver, not with its USB cable";
        if (lost) details.found_again = "not found again within " + UNPLUG_WAIT_MS / 1000 + " s";
        if (back === "ok") {
          try {
            const value = await reread();
            checks.kept_after_replug = value === to ? "passed" : "failed";
            details.kept_after_replug = "read back " + english(value);
          } catch (e) {
            checks.kept_after_replug = "failed";
            details.kept_after_replug = errorText(e);
          }
        }
        const ok = checks.found_again === "passed" && checks.kept_after_replug === "passed";
        if (ok) await note(before, to).catch(() => {});
        set("replug", ok ? "ok" : checks.found_again === "skipped" ? "skip" : "fail", details.kept_after_replug ?? details.found_again);
      }
    }
  }

  // 3. The value from before, put back and read back: always, whatever happened above.
  set("restore", "run");
  let kept = false;
  try {
    // Not plugged back in yet: the old value can only go back once it is.
    const status = await io.status();
    if (!dev.present(status)) {
      elsewhere = !!dev.readHere?.(status);
      askToPlug();
      const back = await waitFor(true);
      waiting = null;
      // Not a failure: nothing was tried. The note stays, and save_test.rs puts the value back with the cable.
      waitsForCable = back !== "ok" && elsewhere;
      if (waitsForCable) throw new Error("PeriHub only reads the mouse through its receiver: " + english(before) + " goes back when its USB cable is connected");
      if (back !== "ok") throw new Error("the device is not connected: put " + english(before) + " back on its page");
    }
    const now = plan.visual ? to : await reread();
    const way = dev.wayBack?.() ?? null;
    // Nothing PeriHub can send gives the keyboard its own lighting back: unplugging it does.
    const replugged = way?.replug ? await unplugged() : "ok";
    if (!way?.replug && (plan.visual || now !== before)) await dev.restore(before);
    if (replugged !== "ok") {
      checks.restored = replugged === "timeout" ? "failed" : "skipped";
      details.restored = "the keyboard was not unplugged and plugged back in: it may show the test's colour until it is";
    } else if (plan.visual) {
      waiting = { kind: "ask", question: "back" };
      show();
      checks.restored = fromAnswer(await ctl.ask("back"));
      waiting = null;
      details.restored = "seen by the tester" + (way ? "; " + way.text : "");
      // The change never took: the lighting from before says nothing about the way back (issue #508).
      if (threw && checks.restored === "passed") {
        checks.restored = "skipped";
        details.restored = "the change failed, so its way back was not tested; the tester sees the lighting from before";
      }
    } else {
      const back = await reread();
      checks.restored = back === before ? "passed" : "failed";
      details.restored = "read back " + english(back);
      // A device PeriHub stopped setting a DPI on has its own back, which may not be the one before the test.
      if (back !== before && plan.change.family === "logitech-receiver" && plan.change.savedDpi === null) {
        checks.restored = "passed";
        details.restored = "the device's own DPI, " + english(back) + "; it showed " + english(before) + " before the test";
      }
    }
    try {
      await dev.keep();
      kept = true;
    } catch (e) {
      // A Logitech memory save can still be undone after a successful read-back. Do not start another test write
      // or call the restoration successful until the restore has also been kept.
      if (plan.change.family === "logitech-memory" && checks.restored === "passed") {
        checks.restored = "failed";
        details.restored += "; could not confirm the restore was kept: " + errorText(e);
      }
    }
  } catch (e) {
    checks.restored = waitsForCable ? "skipped" : "failed";
    details.restored = errorText(e);
  }
  // Back, read back and kept: nothing left to put back. A test that could not put it back leaves its note for later, and so
  // does one that could not keep it: the undo of that save may still bring the test's value back.
  if (checks.restored === "passed" && kept) await drop();
  set("restore", checks.restored === "passed" ? "ok" : checks.restored === "failed" ? "fail" : "skip", details.restored);

  // 4. The change once more, not kept: PeriHub must put the old value back by itself.
  if (undo) {
    if (!wrote || checks.restored !== "passed" || ctl.cancelled) {
      set("undo", "skip");
    } else {
      set("undo", "run");
      try {
        await note(before, to);
        await dev.write(to);
        if (!plan.visual && (await dev.read()) !== to) throw new Error("the change did not take, so there was nothing to undo");
        let back = false;
        for (let waited = 0; waited <= UNDO_WAIT_MS && !ctl.cancelled; waited += 1000) {
          waiting = { kind: "undo", seconds: Math.max(0, Math.ceil((UNDO_WAIT_MS - waited) / 1000)) };
          show();
          await sleep(1000);
          const value = await dev.read().catch(() => null);
          if (value !== null && (plan.visual ? value === "" : value === before)) {
            back = true;
            break;
          }
        }
        waiting = null;
        if (ctl.cancelled && !back) {
          checks.undo_restored = "skipped";
          await dev.undoNow().catch(() => {});
        } else if (!back) {
          checks.undo_restored = "failed";
          details.undo_restored = "still changed after " + UNDO_WAIT_MS / 1000 + " s";
          await dev.undoNow().catch(() => {});
        } else if (plan.visual) {
          waiting = { kind: "ask", question: "back" };
          show();
          checks.undo_restored = fromAnswer(await ctl.ask("back"));
          waiting = null;
        } else {
          checks.undo_restored = "passed";
          details.undo_restored = "read back " + english(before);
        }
      } catch (e) {
        checks.undo_restored = "failed";
        details.undo_restored = errorText(e);
        await dev.restore(before).catch(() => {});
        await dev.keep().catch(() => {});
      }
      set("undo", checks.undo_restored === "passed" ? "ok" : checks.undo_restored === "failed" ? "fail" : "skip", details.undo_restored);
      if (!plan.visual && (await dev.read().catch(() => null)) === before) await drop();
    }
  }
  return done();
}

// ---- A test that did not finish ----

/**
 * A save test whose old value is not known to be back: noted by PeriHub (save_test.rs, in a file next to its settings)
 * before each write of the test, dropped once the old value is back and read back. If PeriHub closes or crashes in
 * between, or the window is closed while the test waits for the unplugging, PeriHub puts the value back as soon as it
 * runs and the device is there, with or without a window: it has no web view while it sits in the tray. The core's own
 * undo does not cover this: the test keeps its change so that unplugging does not undo it, and a confirmed memory format
 * or a device through a receiver has no undo at all. Not for lighting (a Corsair's, or that of a keyboard that cannot report
 * it), which lasts until the device is unplugged.
 */
export interface UnfinishedTest {
  /** The device's name, for the notice. */
  device: string;
  change: Change;
  /** The value before the test: the one that goes back. */
  from: number;
  /** The value the test wrote: the old one goes back only over this one. */
  to: number;
  /** When, in milliseconds since 1970. */
  at: number;
}

/** Why an old value did not go back: what the device said, what it reads after the write, or no value at all. */
export type UnfinishedFailure = { why: "device"; message: string } | { why: "readsBack"; value: number } | { why: "notRead" };

/** What became of an unfinished test: its old value put back, already back, left alone because the value was changed
 * since, not sent in read-only mode, or not put back (the note stays, and it is tried again). */
export interface HeldTest {
  reason: "otherUnit" | "unconfirmed" | "expired" | "profile";
  value: number | null;
}

export type UnfinishedResult =
  | { kind: "restored" | "already" | "changed"; test: UnfinishedTest; value: number; own?: boolean }
  | { kind: "readOnly"; test: UnfinishedTest }
  | { kind: "failed"; test: UnfinishedTest; error: UnfinishedFailure; held?: HeldTest };

/** Where PeriHub 0.12 noted the unfinished tests, in the web view's storage. */
export const OLD_UNFINISHED_KEY = "perihub.saveTestUnfinished";

/** Hands the notes of the web view to PeriHub, once (it keeps its own note of a device that has one). If that fails,
 * they stay for the next start. */
export async function handOverUnfinished(io: Pick<typeof Api, "saveTestImport">): Promise<void> {
  let saved: unknown = [];
  try {
    const text = localStorage.getItem(OLD_UNFINISHED_KEY);
    if (text === null) return;
    saved = JSON.parse(text);
  } catch {
    /* storage unavailable or not JSON: nothing to hand over */
  }
  if (Array.isArray(saved) && saved.length) await io.saveTestImport(saved);
  try {
    localStorage.removeItem(OLD_UNFINISHED_KEY);
  } catch {
    /* storage unavailable */
  }
}

/** The notice for what became of an unfinished test, in the words of the interface. */
export function unfinishedText(r: UnfinishedResult): string {
  const plan = { change: r.test.change, visual: false };
  const why = (e: UnfinishedFailure) =>
    e.why === "device" ? errorText(e.message) : e.why === "readsBack" ? t("shell.saveTest.readsBack", { value: valueText(plan, e.value) }) : t("shell.saveTest.notRead");
  const params = {
    device: r.test.device,
    what: changeText(plan),
    from: valueText(plan, r.test.from),
    to: valueText(plan, r.test.to),
  };
  switch (r.kind) {
    case "restored":
      if (r.own) return t("shell.saveTest.ownDpi", { ...params, value: valueText(plan, r.value) });
      return t("shell.saveTest.restored", { ...params, value: valueText(plan, r.value) });
    case "already":
      return t("shell.saveTest.already", { ...params, value: valueText(plan, r.value) });
    case "changed":
      return t("shell.saveTest.changed", { ...params, value: valueText(plan, r.value) });
    case "readOnly":
      return t("shell.saveTest.readOnly", params);
    case "failed":
      if (r.held) {
        const reasons = {
          otherUnit: t("shell.saveTest.otherUnit"),
          unconfirmed: t("shell.saveTest.unconfirmed"),
          expired: t("shell.saveTest.expired"),
          profile: t("shell.saveTest.profile"),
        };
        const current = r.held.value === null ? "" : " " + t("shell.saveTest.current", { value: valueText(plan, r.held.value) });
        return t("shell.saveTest.held", params) + " " + reasons[r.held.reason] + current;
      }
      // Only the mouse page has Backups… to put the copy made before the save back.
      return r.test.change.family === "logitech-memory"
        ? t("shell.saveTest.failedBackups", { ...params, error: why(r.error) })
        : t("shell.saveTest.failedPage", { ...params, error: why(r.error) });
  }
}
