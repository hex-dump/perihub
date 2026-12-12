// The optional save test of "Test my device": one small change PeriHub already knows how to make, made the way the
// device's own page makes it, read back, read again after the device was unplugged and plugged back in, put back,
// and, where PeriHub undoes a change by itself, left to that undo. This is the only part of the wizard that writes:
// it starts only after the tester presses its button, never in read-only mode, and only through WriteTestApi (the
// readings of reportWizard.ts stay read-only). Which change, and what keeps the device safe while it is made, comes
// from the family of the device: each protection listed here is one the code of that family has.
import type {
  api as Api, DeviceStatus, G300Info, G300Settings, MouseInfo, MouseState, PeripheralInfo, UnsupportedReceiverDevice,
} from "./api";
import { errorText } from "./api";
import { colorName } from "./g300";
import { inEnglish, t, type MessageKey } from "./i18n/index.svelte";
import type { Answer, Probed, Target } from "./reportWizard";
import type { CheckResult } from "./machineReport";

export type { CheckResult };

/** What the test checks, by the id the report's block and tools/triage.py use. */
export type CheckId = "write_roundtrip" | "found_again" | "kept_after_replug" | "restored" | "undo_restored";
export const CHECK_IDS: readonly CheckId[] = ["write_roundtrip", "found_again", "kept_after_replug", "restored", "undo_restored"];

export type Family = "logitech-memory" | "g300" | "peripheral" | "logitech-receiver" | "corsair";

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
  | "otherPrograms";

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
 */
const FAMILY_PROTECTIONS: Record<Family, Protection[]> = {
  "logitech-memory": ["sameSave", "putsBack", "backupMemory", "backupsDialog", "readBackSectors", "validDpi"],
  g300: ["sameSave", "putsBack", "backupG300", "readBackG300", "validG300", "autoUndoG300"],
  peripheral: ["sameSave", "putsBack", "backupDevice", "validDevice", "readBackDevice", "autoUndoDevice", "profileSafe", "listedCommands"],
  "logitech-receiver": ["sameSave", "putsBack", "validDpi", "readBackDpi", "ownDpi"],
  corsair: ["sameSave", "putsBack", "sessionOnly", "giveBack", "otherPrograms"],
};

/** The one change the test makes, and where. */
export type Change =
  | { family: "logitech-memory"; productId: number; profile: number; level: number; experimental: boolean }
  | { family: "g300"; profile: number; level: number }
  | { family: "peripheral"; key: string; setting: "dpi" | "brightness"; index: number; save: boolean; light: string }
  | { family: "logitech-receiver"; receiverId: number; slot: number; savedDpi: number | null }
  | { family: "corsair"; productId: number };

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
  bluetooth: "settings.wizard.save.why.bluetooth",
  pending: "settings.wizard.save.why.pending",
  hostMode: "settings.wizard.save.why.hostMode",
  notRead: "settings.wizard.save.why.notRead",
  factory: "settings.wizard.save.why.factory",
  noValue: "settings.wizard.save.why.noValue",
  blind: "settings.wizard.save.why.blind",
  asleep: "settings.wizard.save.why.asleep",
  lightingOn: "settings.wizard.save.why.lightingOn",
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
  if (from + dpi.step <= dpi.max) return from + dpi.step;
  return from - dpi.step >= dpi.min ? from - dpi.step : null;
}

/** One step of a percentage up, or down at the top. */
function nextPercent(from: number, step: number): number | null {
  if (step <= 0) return null;
  if (from + step <= 100) return from + step;
  return from - step >= 0 ? from - step : null;
}

const G300_DPI = { min: 250, max: 2500, step: 250, list: [] };
/** The colour the Corsair test shows: plainly different from most lighting. */
export const TEST_COLOUR = "#0000ff";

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
  if (!info.readable) return { none: WHY.blind };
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
    const next = (v: number) => nextDpi(v, { ...dpi, list: [] });
    const to = next(levels[index]);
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
  return { none: WHY.noValue };
}

function receiverPlan({ receiver, device }: Extract<Target, { type: "logitech" }>, p: Probed): PlanResult {
  if (device.read_only || !device.dpi || device.onboard) return { none: WHY.readOnly };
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
    case "g300":
      return g300Plan(tg.info);
    case "peripheral":
      return peripheralPlan(tg.info);
    case "logitech":
      return receiverPlan(tg, p);
    case "corsair":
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
      return i.editable && !i.problem && i.readable ? { save: true, replug: i.can_save, undo: true } : none;
    }
    case "logitech": {
      const d: UnsupportedReceiverDevice = tg.device;
      return !d.read_only && d.dpi && !d.onboard ? { save: true, replug: true, undo: false } : none;
    }
    case "corsair":
      return tg.info.leds > 0 ? { save: true, replug: false, undo: true } : none;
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
        : t("settings.wizard.save.what.brightness", { light: c.light });
    case "logitech-receiver":
      return t("settings.wizard.save.what.dpi");
    case "corsair":
      return t("settings.wizard.save.what.lighting");
  }
}

/** A value as the tester sees it: "1600 DPI", "40 %", or the colour's name. */
export function valueText(plan: Pick<SaveTestPlan, "change" | "visual">, value: number | string): string {
  if (plan.visual) return colorName(String(value));
  return plan.change.family === "peripheral" && plan.change.setting === "brightness" ? value + " %" : value + " DPI";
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
  | { kind: "plug" }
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
        keep: async () => {
          if (c.experimental) await io.keepChanges();
        },
        undoNow: async () => {
          await io.undoLastWrite();
        },
        present: (s) => s.mouse?.product_id === c.productId,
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
        keep: () => io.g300KeepChanges(),
        undoNow: async () => {
          await io.g300UndoLastWrite();
        },
        present: (s) => s.g300 !== null,
      };
    }
    case "peripheral": {
      const valueOf = (info: PeripheralInfo) =>
        c.setting === "dpi" ? info.settings.dpi_levels[c.index] : (info.settings.leds[c.index]?.brightness ?? NaN);
      const write = async (v: number | string) => {
        const info = await io.peripheralInfo(c.key);
        const wanted = clone(info.settings);
        if (c.setting === "dpi") wanted.dpi_levels[c.index] = Number(v);
        else wanted.leds[c.index].brightness = Number(v);
        await io.peripheralChange(c.key, wanted, c.save, info.active_profile);
      };
      return {
        read: async () => valueOf(await io.peripheralInfo(c.key)),
        write,
        restore: write,
        keep: () => io.peripheralKeepChanges(c.key),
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
  }
}

/** The words of an answer for the checks: "unsure" and "skipped" check nothing. */
const fromAnswer = (a: Answer): CheckResult => (a === "yes" ? "passed" : a === "no" ? "failed" : "skipped");

/** Save tests running in this window: an unfinished test of theirs is theirs to finish (see UnfinishedTests). */
let running = 0;

/**
 * Runs the save test: changes the value, reads it back, keeps it for the unplugging check, puts the old value back and,
 * if asked, lets the 15 seconds run out on the change once more. Every check that does not run stays "skipped". The old
 * value goes back whatever happens before, also when the tester leaves the wizard (ctl.cancelled); if PeriHub closes
 * first, it goes back the next time PeriHub sees the device (the unfinished test noted before each write).
 */
export async function runSaveTest(
  plan: SaveTestPlan,
  io: WriteTestApi,
  options: SaveTestOptions,
  ctl: TestControl,
): Promise<SaveTestResult> {
  running++;
  try {
    return await run(plan, io, options, ctl);
  } finally {
    running--;
  }
}

async function run(plan: SaveTestPlan, io: WriteTestApi, options: SaveTestOptions, ctl: TestControl): Promise<SaveTestResult> {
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
    return { checks, lines: lines() };
  };

  if (await io.readOnly().catch(() => false)) {
    for (const s of steps) s.state = "skip";
    details.write_roundtrip = "read-only mode is on";
    return done();
  }
  // An earlier test on this device whose old value is not back yet: a new one would take the changed value for the old.
  if (!plan.visual && unfinishedTests().some((u) => sameDevice(u.change, plan.change))) {
    for (const s of steps) s.state = "skip";
    details.write_roundtrip = "an earlier save test on this device has not put its old value back yet";
    return done();
  }
  /** Noted before each write, so that the old value goes back even if PeriHub closes before the test puts it back. */
  const note = (from: number | string, value: number | string) => {
    if (plan.visual) return;
    const noted = noteUnfinished({
      device: plan.device ?? plan.family,
      family: plan.family,
      change: plan.change,
      from: Number(from),
      to: Number(value),
      at: Date.now(),
    });
    if (!noted) throw new Error("PeriHub could not note the value to put back, so it changed nothing");
  };

  /** Waits until the device is gone (present false) or back: "ok", "skipped" by the tester, or "timeout". */
  const waitFor = async (present: boolean): Promise<"ok" | "skipped" | "timeout"> => {
    for (let waited = 0; ; waited += POLL_MS) {
      if (ctl.cancelled || ctl.skip) {
        ctl.skip = false;
        return "skipped";
      }
      const status = await io.status().catch(() => null);
      if (status && dev.present(status) === present) return "ok";
      if (waited >= UNPLUG_WAIT_MS) return "timeout";
      await sleep(POLL_MS);
    }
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
  try {
    if (!plan.visual) {
      before = await dev.read();
      const next = typeof before === "number" ? plan.next(before) : null;
      if (next === null) throw new Error("the value read now (" + before + ") has no step PeriHub can test");
      to = next;
    }
    note(before, to);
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
        waiting = { kind: "plug" };
        show();
        const back = await waitFor(true);
        waiting = null;
        checks.found_again = back === "ok" ? "passed" : back === "timeout" ? "failed" : "skipped";
        if (back === "timeout") details.found_again = "not found again within " + UNPLUG_WAIT_MS / 1000 + " s";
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
        set("replug", ok ? "ok" : checks.found_again === "skipped" ? "skip" : "fail", details.kept_after_replug ?? details.found_again);
      }
    }
  }

  // 3. The value from before, put back and read back: always, whatever happened above.
  set("restore", "run");
  try {
    // Not plugged back in yet: the old value can only go back once it is.
    if (!dev.present(await io.status())) {
      waiting = { kind: "plug" };
      show();
      const back = await waitFor(true);
      waiting = null;
      if (back !== "ok") throw new Error("the device is not connected: put " + english(before) + " back on its page");
    }
    const now = plan.visual ? to : await reread();
    if (plan.visual || now !== before) await dev.restore(before);
    if (plan.visual) {
      waiting = { kind: "ask", question: "back" };
      show();
      checks.restored = fromAnswer(await ctl.ask("back"));
      waiting = null;
      details.restored = "seen by the tester";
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
    await dev.keep().catch(() => {});
  } catch (e) {
    checks.restored = "failed";
    details.restored = errorText(e);
  }
  // Back and read back: nothing left to put back. A test that could not put it back leaves its note for later.
  if (checks.restored === "passed") dropUnfinished(plan.change);
  set("restore", checks.restored === "passed" ? "ok" : checks.restored === "failed" ? "fail" : "skip", details.restored);

  // 4. The change once more, not kept: PeriHub must put the old value back by itself.
  if (undo) {
    if (checks.restored !== "passed" || ctl.cancelled) {
      set("undo", "skip");
    } else {
      set("undo", "run");
      try {
        note(before, to);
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
      if (!plan.visual && (await dev.read().catch(() => null)) === before) dropUnfinished(plan.change);
    }
  }
  return done();
}

// ---- A test that did not finish ----

/** Where the save tests whose old value is not known to be back are noted, in the embedded browser. */
export const UNFINISHED_KEY = "perihub.saveTestUnfinished";

/**
 * A save test whose old value is not known to be back: noted before each write of the test, dropped once the old value
 * is back and read back. If PeriHub closes or crashes in between (while it waits for the unplugging, say), the value
 * goes back the next time PeriHub sees the device (UnfinishedTests). The core's own undo does not cover this: the test
 * keeps its change so that unplugging does not undo it, and a confirmed memory format or a device through a receiver
 * has no undo at all. Not for the Corsair lighting, which lasts for the session only.
 */
export interface UnfinishedTest {
  /** The device's name, for the notice. */
  device: string;
  family: Family;
  change: Change;
  /** The value before the test: the one that goes back. */
  from: number;
  /** The value the test wrote: the old one goes back only over this one. */
  to: number;
  /** When, in milliseconds since 1970. */
  at: number;
}

/** The device a change is made on: one unfinished test is kept for each. */
function deviceOf(c: Change): string {
  switch (c.family) {
    case "logitech-memory":
      return "mouse:" + c.productId;
    case "g300":
      return "g300";
    case "peripheral":
      return "peripheral:" + c.key;
    case "logitech-receiver":
      return "receiver:" + c.receiverId + ":" + c.slot;
    case "corsair":
      return "corsair:" + c.productId;
  }
}

const sameDevice = (a: Change, b: Change) => deviceOf(a) === deviceOf(b);

const isUnfinished = (u: unknown): u is UnfinishedTest => {
  const x = u as UnfinishedTest | null;
  return !!x && typeof x === "object" && typeof x.from === "number" && typeof x.to === "number" && typeof x.change?.family === "string";
};

/** The save tests whose old value is not known to be back. */
export function unfinishedTests(): UnfinishedTest[] {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(UNFINISHED_KEY) ?? "[]");
    if (Array.isArray(saved)) return saved.filter(isUnfinished);
  } catch {
    /* storage unavailable or not JSON */
  }
  return [];
}

function storeUnfinished(list: UnfinishedTest[]): boolean {
  try {
    if (list.length) localStorage.setItem(UNFINISHED_KEY, JSON.stringify(list));
    else localStorage.removeItem(UNFINISHED_KEY);
    return true;
  } catch {
    return false;
  }
}

/** Notes a test before it writes; false if it could not be noted (the test then writes nothing). */
function noteUnfinished(u: UnfinishedTest): boolean {
  return storeUnfinished([...unfinishedTests().filter((x) => !sameDevice(x.change, u.change)), u]);
}

function dropUnfinished(c: Change) {
  storeUnfinished(unfinishedTests().filter((x) => !sameDevice(x.change, c)));
}

/** The core waits to undo a change of its own on this device: that undo comes first. */
function coreUndoWaiting(c: Change, s: DeviceStatus): boolean {
  switch (c.family) {
    case "logitech-memory":
      return !!s.mouse?.pending_undo;
    case "g300":
      return !!s.g300?.pending_undo;
    case "peripheral":
      return !!s.peripherals.find((p) => p.key === c.key)?.pending_undo;
    default:
      return false;
  }
}

/** What became of an unfinished test: its old value put back, already back, left alone because the value was changed
 * since, not sent in read-only mode, or not put back (the note stays, and it is tried again). */
export type UnfinishedResult =
  | { kind: "restored" | "already" | "changed"; test: UnfinishedTest; value: number }
  | { kind: "readOnly"; test: UnfinishedTest }
  | { kind: "failed"; test: UnfinishedTest; error: string };

/** How many times a device that just came back is read before PeriHub gives up for now. */
const FINISH_TRIES = 5;

/**
 * Puts the old value of an unfinished test back, the way the test does (device(...).restore), and reads it back. Only
 * over the value the test wrote: a value changed since is left alone. Nothing is sent in read-only mode.
 */
export async function finishUnfinishedTest(
  test: UnfinishedTest,
  io: WriteTestApi,
  sleep: (ms: number) => Promise<void> = (ms) => new Promise<void>((r) => setTimeout(r, ms)),
): Promise<UnfinishedResult> {
  if (await io.readOnly().catch(() => false)) return { kind: "readOnly", test };
  // Kept after the write in any case: the mouse's format may be experimental now even if it was not during the test,
  // and keeping a save that has no undo does nothing.
  const change: Change = test.change.family === "logitech-memory" ? { ...test.change, experimental: true } : test.change;
  const dev = device(change, io);
  const read = async () => {
    for (let i = 0; ; i++) {
      try {
        const value = Number(await dev.read());
        if (Number.isNaN(value)) throw new Error(t("shell.saveTest.notRead"));
        return value;
      } catch (e) {
        if (i + 1 >= FINISH_TRIES) throw e;
        await sleep(1000);
      }
    }
  };
  try {
    const now = await read();
    if (now === test.from || now !== test.to) {
      dropUnfinished(test.change);
      return { kind: now === test.from ? "already" : "changed", test, value: now };
    }
    await dev.restore(test.from);
    await dev.keep().catch(() => {});
    const back = await read();
    // A device PeriHub set no DPI on before the test has its own back (as in the test's restored check).
    const own = test.change.family === "logitech-receiver" && test.change.savedDpi === null;
    if (back !== test.from && !own) throw new Error(t("shell.saveTest.readsBack", { value: valueText({ change: test.change, visual: false }, back) }));
    dropUnfinished(test.change);
    return { kind: "restored", test, value: back };
  } catch (e) {
    return { kind: "failed", test, error: errorText(e) };
  }
}

/** The notice for what became of an unfinished test, in the words of the interface. */
export function unfinishedText(r: UnfinishedResult): string {
  const plan = { change: r.test.change, visual: false };
  const params = {
    device: r.test.device,
    what: changeText(plan),
    from: valueText(plan, r.test.from),
    to: valueText(plan, r.test.to),
  };
  switch (r.kind) {
    case "restored":
      return t("shell.saveTest.restored", { ...params, value: valueText(plan, r.value) });
    case "already":
      return t("shell.saveTest.already", { ...params, value: valueText(plan, r.value) });
    case "changed":
      return t("shell.saveTest.changed", { ...params, value: valueText(plan, r.value) });
    case "readOnly":
      return t("shell.saveTest.readOnly", params);
    case "failed":
      // Only the mouse page has Backups… to put the copy made before the save back.
      return r.test.family === "logitech-memory"
        ? t("shell.saveTest.failedBackups", { ...params, error: r.error })
        : t("shell.saveTest.failedPage", { ...params, error: r.error });
  }
}

/**
 * Finishes the unfinished tests as their devices show up: give it every status. Each one is tried once each time its
 * device is there (at start, and after it was unplugged), and again when read-only mode is turned off; not while the
 * core still has an undo of its own to make on the device, and not while a save test runs in this window.
 */
export class UnfinishedTests {
  private tried = new Set<string>();
  private busy = false;
  private wasReadOnly = false;

  constructor(
    private io: WriteTestApi,
    private report: (r: UnfinishedResult) => void,
    private sleep?: (ms: number) => Promise<void>,
  ) {}

  async check(status: DeviceStatus, readOnlyOn: boolean): Promise<void> {
    if (this.wasReadOnly && !readOnlyOn) this.tried.clear();
    this.wasReadOnly = readOnlyOn;
    const tests = unfinishedTests();
    const there = (u: UnfinishedTest) => device(u.change, this.io).present(status);
    for (const u of tests) if (!there(u)) this.tried.delete(deviceOf(u.change));
    // A running test puts its own value back; what it could not is tried with the next status after it.
    if (this.busy || running > 0) return;
    this.busy = true;
    try {
      for (const u of tests) {
        const key = deviceOf(u.change);
        if (this.tried.has(key) || !there(u) || coreUndoWaiting(u.change, status)) continue;
        this.tried.add(key);
        this.report(await finishUnfinishedTest(u, this.io, this.sleep));
      }
    } finally {
      this.busy = false;
    }
  }
}
