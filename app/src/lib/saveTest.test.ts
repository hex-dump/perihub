import { beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("./api", () => ({ errorText: (e: unknown) => (e instanceof Error ? e.message : String(e)) }));

import type {
  BlindValue, CorsairInfo, DeviceStatus, G300Info, LogitechLive, MouseInfo, MouseState, PeripheralInfo, ReceiverReport,
  UnsupportedReceiverDevice,
} from "./api";
import { candidates, type Answer, type Probed } from "./reportWizard";
import {
  changeText, handOverUnfinished, initialChecks, nextDpi, OLD_UNFINISHED_KEY, protectionText, runSaveTest, saveTestOffers, saveTestPlan,
  unfinishedText, valueText,
  type Change, type SaveTestPlan, type TestControl, type TestStep, type UnfinishedResult, type UnfinishedTest, type Waiting,
  type WriteTestApi,
} from "./saveTest";

/** PeriHub's side of the notes (save_test.rs): one note per device, and the tests that run. */
const device = (c: Change) => JSON.stringify(c.family === "logitech-memory" ? [c.family, c.productId] : c.family === "g300" ? [c.family] : c);
let notes: UnfinishedTest[] = [];
let running = new Set<string>();
let noteFails = false;
const rust = {
  saveTestBegin: vi.fn(async (c: Change) => {
    if (notes.some((n) => device(n.change) === device(c))) return false;
    running.add(device(c));
    return true;
  }),
  saveTestEnd: vi.fn(async (c: Change) => void running.delete(device(c))),
  saveTestNote: vi.fn(async (n: UnfinishedTest) => {
    if (noteFails) throw "cannot note the value to put back: disk full";
    notes = [...notes.filter((x) => device(x.change) !== device(n.change)), n];
  }),
  saveTestDrop: vi.fn(async (c: Change) => void (notes = notes.filter((x) => device(x.change) !== device(c)))),
};

beforeEach(() => {
  localStorage.clear();
  notes = [];
  running = new Set();
  noteFails = false;
  for (const f of Object.values(rust)) f.mockClear();
});

const mouse = {
  product_id: 0xc08b, model: "G502 HERO", name: "G502 HERO Gaming Mouse", verified: true, experimental: false,
  pending_undo: false, receiver: false, bluetooth: null, link: null, host_mode: false,
  firmware: [{ kind: 0, name: "U1", version: "27.2.1" }], dpi: { min: 100, max: 25600, step: 50, list: [] },
  report_rates_ms: [1, 2], led_zones: [], features: [], onboard: null, writable: true, writable_format: true,
  switches_back: true, profile_list: "own",
} as unknown as MouseInfo;

const mouseState = (dpi = 1600, list: MouseState["profile_list"] = "own") =>
  ({
    active_profile: 1, active_dpi_index: 1, current_dpi: dpi, macro_space: 0, profile_list: list,
    profiles: [{ number: 1, enabled: true, settings: { report_rate_ms: 1, dpi_levels: [800, dpi, 3200], default_dpi_index: 1, shift_dpi_index: 0, buttons: [], gshift_buttons: [], leds: [] } }],
  }) as MouseState;

const g300 = {
  product_id: 0xc246, model: "G300", active_profile: 1, active_level: 0, active_raw: "", editable: true, pending_undo: false,
  profiles: [{ number: 1, color: "#ff0000", report_rate_hz: 1000, dpi_levels: [500, 1000], default_level: 0, shift_dpi: null, buttons: [] }],
} as unknown as G300Info;

const corsair = {
  product_id: 0x1b4f, model: "M65", kind: "mouse", tested: false, receiver: null, leds: 3, firmware: "1.0", mode: 1,
  polling_hz: 1000, dpi: 800, read_errors: [], lighting: null,
} as unknown as CorsairInfo;

const peripheral = {
  key: "0b05:195c", vendor_id: 0x0b05, product_id: 0x195c, brand: "ASUS", model: "ROG Keris", kind: "mouse",
  source: "libratbag (MIT)", tested: false, profiles: 3, firmware: "1.02.03", battery: null, active_profile: 1, active_dpi: 1,
  readable: true, settings: { dpi_levels: [800], polling_hz: 1000, options: {}, leds: [] },
  limits: { dpi: { min: 100, max: 16000, step: 100 }, polling_hz: [1000], options: [], leds: [] },
  buttons: [], details: [], blind: [], editable: true, can_save: true, changes_stay: false, problem: null,
  pending_undo: false, raw: [],
} as unknown as PeripheralInfo;

const wireless = {
  slot: 1, name: "MX Master 3S", kind: 3, protocol: "4.5", wireless_id: null, device_info: null, firmware: [], features: [],
  dpi: { min: 200, max: 8000, step: 50, list: [] }, report_rates_ms: [], onboard: null, lighting: null, led_zones: [],
  battery: null, battery_reply: null, read_only: false, read_errors: [],
} as unknown as UnsupportedReceiverDevice;
const bolt = {
  product_id: 0xc548, name: "Logi Bolt receiver", collections: [], bolt: true, unifying: false, reachable: true, denied: false,
  open_slots: [1], slots: [], unsupported: [wireless],
} as unknown as ReceiverReport;

// A G515 LS TKL through a LIGHTSPEED receiver (issue #253): lights driven by PeriHub, no DPI, nothing a mouse has.
const keyboardLights = {
  ...wireless, name: "G515 LS TKL", kind: 0, dpi: null,
  features: [0x8071, 0x8081, 0x8101].map((id) => ({ id, kind: 0, version: 0 })),
  lighting: { brightness: null, effects: { zones: [{ index: 0, location: 1, effects: [] }], startup: null, shutdown: null, idle_s: 600, sleep_s: 900 }, keys: [], layout: null, raw: [], errors: [] },
} as unknown as UnsupportedReceiverDevice;
const lightsReceiver = (device: UnsupportedReceiverDevice = keyboardLights) =>
  ({ ...bolt, product_id: 0xc547, bolt: false, unsupported: [device] }) as unknown as ReceiverReport;

const status = (part: Partial<DeviceStatus>): DeviceStatus =>
  ({ mouse: null, g300: null, corsair: [], peripherals: [], receivers: [], qmk: [], ...part }) as DeviceStatus;

const probe = (s: Partial<DeviceStatus>, more: Partial<Probed> = {}): Probed => ({
  candidate: candidates(status(s), [])[0], live: null, mouseLive: null, mouseState: null, readings: [], ...more,
});
const planOf = (p: Probed): SaveTestPlan => {
  const r = saveTestPlan(p);
  if (!("plan" in r)) throw new Error("no plan: " + r.none);
  return r.plan;
};
const whyNot = (p: Probed) => {
  const r = saveTestPlan(p);
  return "none" in r ? r.none : null;
};

describe("the plan and the panel, by family", () => {
  it("a Logitech mouse with onboard memory: one DPI level, the backups, the sectors read back", () => {
    const plan = planOf(probe({ mouse }, { mouseState: mouseState() }));
    expect([plan.family, plan.from, plan.to, plan.persists, plan.undo]).toEqual(["logitech-memory", 1600, 1650, "device", false]);
    expect(plan.protections).toEqual(["sameSave", "putsBack", "backupMemory", "backupsDialog", "readBackSectors", "validDpi"]);
    // The 15 seconds are only there for an experimental save, and the battery check only through a receiver.
    const experimental = planOf(probe({ mouse: { ...mouse, experimental: true, verified: false, receiver: true } }, { mouseState: mouseState() }));
    expect(experimental.undo).toBe(true);
    expect(experimental.protections.slice(-3)).toEqual(["autoUndoMouse", "failUndo", "battery"]);
    expect(protectionText("battery")).toBe("Through the receiver it does not save while the battery is below 15 % and not charging.");
  });

  it("no save test where it would not be one small, safe change", () => {
    expect(whyNot(probe({ mouse: { ...mouse, bluetooth: 0xb024 } }, { mouseState: mouseState() }))).toBe("settings.wizard.save.why.bluetooth");
    expect(whyNot(probe({ mouse }, { mouseState: mouseState(1600, "factory") }))).toBe("settings.wizard.save.why.factory");
    expect(whyNot(probe({ mouse: { ...mouse, pending_undo: true } }, { mouseState: mouseState() }))).toBe("settings.wizard.save.why.pending");
    expect(whyNot(probe({ mouse: { ...mouse, host_mode: true } }, { mouseState: mouseState() }))).toBe("settings.wizard.save.why.hostMode");
    expect(whyNot(probe({ mouse }))).toBe("settings.wizard.save.why.notRead");
    // A level the mouse could not save as it is (not a multiple of its step).
    expect(whyNot(probe({ mouse }, { mouseState: mouseState(1625) }))).toBe("settings.wizard.save.why.noValue");
    expect(whyNot(probe({ peripherals: [{ ...peripheral, editable: false }] }))).toBe("settings.wizard.save.why.readOnly");
    expect(whyNot(probe({ corsair: [{ ...corsair, lighting: "#ffffff" }] }))).toBe("settings.wizard.save.why.lightingOn");
    expect(whyNot(probe({ corsair: [{ ...corsair, read_only: true }] }))).toBe("settings.wizard.save.why.readOnly");
    expect(whyNot(probe({ receivers: [{ ...bolt, open_slots: [] }] }, { live: { dpi: 1000, saved_dpi: null } as LogitechLive }))).toBe(
      "settings.wizard.save.why.asleep",
    );
  });

  it("a keyboard whose lights PeriHub drives is not called read-only: it keeps its settings elsewhere (issue #253)", () => {
    const memory = { current: { idle_s: 600, sleep_s: 900 }, pending_undo: false };
    // It saves its startup effects and light timers from its page: the test does not cover that yet, and says so.
    expect(whyNot(probe({ receivers: [lightsReceiver()] }, { live: { dpi: null, light_memory: memory } as unknown as LogitechLive }))).toBe(
      "settings.wizard.save.why.lightMemory",
    );
    // Lights only in RAM: nothing the keyboard keeps.
    expect(whyNot(probe({ receivers: [lightsReceiver()] }, { live: { dpi: null, light_memory: null } as unknown as LogitechLive }))).toBe(
      "settings.wizard.save.why.lightsRam",
    );
    // A device PeriHub really only reads still says so.
    const only = { ...keyboardLights, read_only: true };
    expect(whyNot(probe({ receivers: [lightsReceiver(only)] }, { live: { dpi: null, light_memory: memory } as unknown as LogitechLive }))).toBe(
      "settings.wizard.save.why.readOnly",
    );
    expect(whyNot(probe({ receivers: [lightsReceiver({ ...keyboardLights, features: [] })] }))).toBe("settings.wizard.save.why.readOnly");
  });

  it("the G300, another brand, a device through a receiver and a Corsair", () => {
    const g = planOf(probe({ g300 }));
    expect([g.from, g.to, g.undo]).toEqual([500, 750, true]);
    expect(g.protections).toEqual(["sameSave", "putsBack", "backupG300", "readBackG300", "validG300", "autoUndoG300"]);
    const p = planOf(probe({ peripherals: [peripheral] }));
    expect([p.from, p.to, p.persists]).toEqual([800, 900, "device"]);
    expect(planOf(probe({ peripherals: [{ ...peripheral, can_save: false }] })).persists).toBe(null);
    // When neither DPI nor LED brightness is writable (e.g. an ASUS mouse with DPI_COLORS + RAW_BRIGHTNESS),
    // fall back to polling rate instead of offering no save test at all.
    const pollingOnly: PeripheralInfo = {
      ...peripheral,
      key: "0b05:1a1a",
      model: "ROG Chakram X",
      settings: { dpi_levels: [400, 800, 1600, 3200], polling_hz: 1000, options: { debounce: 2 }, leds: [{ mode: 0, brightness: null, color: "#00ff00" }] },
      limits: { dpi: null, polling_hz: [125, 250, 500, 1000], options: [], leds: [{ name: "LED 1", modes: [[0, "Static"]], brightness_step: null, color: true }] },
    };
    const pollPlan = planOf(probe({ peripherals: [pollingOnly] }));
    expect([pollPlan.change, pollPlan.from, pollPlan.to, pollPlan.persists, pollPlan.undo]).toEqual([
      { family: "peripheral", key: "0b05:1a1a", setting: "polling", index: 0, save: true, light: "" },
      1000, 500, "device", true,
    ]);
    expect(changeText(pollPlan)).toBe("the polling rate");
    expect(valueText(pollPlan, 1000)).toBe("1000 Hz");
    expect(whyNot(probe({ peripherals: [{ ...pollingOnly, limits: { ...pollingOnly.limits, polling_hz: [1000] } }] }))).toBe("settings.wizard.save.why.noValue");
    // A keyboard that can only save its startup effect (e.g. G910 Orion Spectrum in issue #660, save_partial: true)
    // must test polling rate in RAM only (save: false, persists: null), otherwise cannot_save refuses it.
    const startupOnly: PeripheralInfo = {
      ...peripheral,
      key: "046d:c335",
      brand: "Logitech",
      model: "G910 Orion Spectrum",
      kind: "keyboard",
      can_save: true,
      save_partial: true,
      settings: { dpi_levels: [], polling_hz: 1000, options: { startup: 1 }, leds: [] },
      limits: { dpi: null, polling_hz: [1000, 500, 250, 125], options: [], leds: [] },
    };
    const startupOnlyPlan = planOf(probe({ peripherals: [startupOnly] }));
    expect([startupOnlyPlan.change, startupOnlyPlan.from, startupOnlyPlan.to, startupOnlyPlan.persists, startupOnlyPlan.undo]).toEqual([
      { family: "peripheral", key: "046d:c335", setting: "polling", index: 0, save: false, light: "" },
      1000, 500, null, true,
    ]);
    expect(saveTestOffers(probe({ peripherals: [startupOnly] }).candidate.target)).toEqual({ save: true, replug: false, undo: true });
    // An off-step DPI (like 872 DPI with step 50, issue #538) must never propose an invalid target (922) or fail
    // on restore: nextDpi returns null and peripheralPlan falls back to brightness or polling rate.
    expect(nextDpi(872, { min: 100, max: 35000, step: 50, list: [] })).toBeNull();
    expect(nextDpi(872, { min: 100, max: 35000, step: 1, list: [] })).toBe(873);
    expect(nextDpi(50, { min: 100, max: 35000, step: 50, list: [] })).toBeNull();
    const offStepDpi: PeripheralInfo = {
      ...peripheral,
      key: "1532:00c1",
      brand: "Razer",
      model: "Viper V3 Pro (Wireless)",
      can_save: false,
      changes_stay: true,
      settings: { dpi_levels: [872], polling_hz: 1000, options: {}, leds: [] },
      limits: { dpi: { min: 100, max: 35000, step: 50 }, polling_hz: [125, 500, 1000, 2000, 4000, 8000], options: [], leds: [] },
    };
    const offStepPlan = planOf(probe({ peripherals: [offStepDpi] }));
    expect([offStepPlan.change, offStepPlan.from, offStepPlan.to]).toEqual([
      { family: "peripheral", key: "1532:00c1", setting: "polling", index: 0, save: false, light: "" },
      1000, 2000,
    ]);
    // Another off-step level in the list also skips DPI because core validation checks every level.
    const secondOffStep: PeripheralInfo = {
      ...offStepDpi,
      active_dpi: 1,
      settings: { dpi_levels: [800, 872], polling_hz: 1000, options: {}, leds: [] },
    };
    expect(planOf(probe({ peripherals: [secondOffStep] })).change).toMatchObject({ setting: "polling" });
    const offStepNoFallback: PeripheralInfo = { ...offStepDpi, limits: { ...offStepDpi.limits, polling_hz: [1000] } };
    expect(whyNot(probe({ peripherals: [offStepNoFallback] }))).toBe("settings.wizard.save.why.noValue");
    const r = planOf(probe({ receivers: [bolt] }, { live: { dpi: 1000, saved_dpi: null } as LogitechLive }));
    expect([r.from, r.to, r.persists, r.undo]).toEqual([1000, 1050, "app", false]);
    expect(r.protections).toEqual(["sameSave", "putsBack", "validDpi", "readBackDpi", "ownDpi"]);
    const c = planOf(probe({ corsair: [corsair] }));
    expect([c.visual, c.persists, c.undo]).toEqual([true, null, true]);
    expect(c.protections).toEqual(["sameSave", "putsBack", "sessionOnly", "giveBack", "otherPrograms"]);
  });

  it("checks that do not apply are n/a from the start", () => {
    expect(initialChecks(planOf(probe({ corsair: [corsair] })))).toEqual({
      write_roundtrip: "skipped", found_again: "n/a", kept_after_replug: "n/a", restored: "skipped", undo_restored: "skipped",
    });
    expect(Object.values(initialChecks(null)).every((r) => r === "n/a")).toBe(true);
  });

  it("offers from the status alone, for the prompt", () => {
    const c = (s: Partial<DeviceStatus>) => candidates(status(s), [])[0].target;
    expect(saveTestOffers(c({ mouse }))).toEqual({ save: true, replug: true, undo: false });
    expect(saveTestOffers(c({ corsair: [corsair] }))).toEqual({ save: true, replug: false, undo: true });
    expect(saveTestOffers(c({ corsair: [{ ...corsair, read_only: true }] }))).toEqual({ save: false, replug: false, undo: false });
    expect(saveTestOffers(c({ mouse: { ...mouse, bluetooth: 0xb024 } })).save).toBe(false);
  });
});

/** A keyboard that cannot report its lighting (logitech_g213.rs, corsair_legacy.rs): what its page sends. */
const colourSetting = (id: string, label: string) => ({ id, label, kind: { type: "color" }, last: null });
const g213 = {
  ...peripheral, key: "046d:c336", vendor_id: 0x046d, product_id: 0xc336, brand: "Logitech", model: "G213 Prodigy", kind: "keyboard",
  readable: false, can_save: false, profiles: 1, active_profile: null, active_dpi: null,
  settings: { dpi_levels: [], polling_hz: null, options: {}, leds: [] }, limits: { dpi: null, polling_hz: [], options: [], leds: [] },
  blind: [
    colourSetting("colour", "Whole keyboard, one colour"),
    colourSetting("area-4", "Arrows and home keys"),
    colourSetting("breathing", "Breathing, in this colour"),
    { id: "effect", label: "Effect", kind: { type: "choice", values: ["Off", "Colour cycle"] }, last: null },
    { id: "speed", label: "Time of one cycle (ms), for the effect sent last", kind: { type: "range", min: 1000, max: 20000, step: 100 }, last: null },
  ],
  blind_order: [],
} as unknown as PeripheralInfo;
const k55 = {
  ...g213, key: "1b1c:1b3d", vendor_id: 0x1b1c, product_id: 0x1b3d, brand: "Corsair", model: "K55 RGB",
  takes_over: true, taken_over: false, on_trial: false,
  blind: [
    colourSetting("colour", "Whole keyboard, one colour"),
    colourSetting("zone-1", "Left zone"),
    { id: "control", label: "Who controls the lighting", kind: { type: "choice", values: ["PeriHub, with the colours above", "The keyboard itself"] }, last: null },
  ],
} as unknown as PeripheralInfo;
/** The keyboard after PeriHub sent these settings, in this order, since it was connected. */
const sentTo = (info: PeripheralInfo, sent: [string, BlindValue][]): PeripheralInfo => ({
  ...info,
  blind: info.blind.map((b) => ({ ...b, last: sent.filter(([id]) => id === b.id).at(-1)?.[1] ?? b.last })),
  blind_order: sent.map(([id]) => id).filter((id, i, all) => all.lastIndexOf(id) === i),
});
const colour = (value: string): BlindValue => ({ type: "color", value });
const choice = (value: string): BlindValue => ({ type: "choice", value });

describe("the lighting test of a keyboard that cannot report it", () => {
  it("shows one colour on the whole keyboard and lists how the lighting goes back", () => {
    const plan = planOf(probe({ peripherals: [g213] }));
    expect([plan.family, plan.change, plan.to, plan.visual, plan.persists, plan.undo]).toEqual([
      "keyboard-lighting", { family: "keyboard-lighting", key: "046d:c336" }, "#0000ff", true, null, false,
    ]);
    // Nothing sent yet: PeriHub cannot send the G213's own lighting, and says the unplugging gives it back.
    expect(plan.protections).toEqual(["sameSend", "notStored", "listedCommands", "backReplug"]);
    expect(protectionText("backReplug")).toContain("unplug the keyboard and plug it back in");
    // A colour of one area does not light the whole keyboard: still nothing to send back.
    expect(planOf(probe({ peripherals: [sentTo(g213, [["area-4", colour("#00ff00")]])] })).protections.at(-1)).toBe("backReplug");
    const sent = planOf(probe({ peripherals: [sentTo(g213, [["effect", choice("Colour cycle")]])] }));
    expect(sent.protections.at(-1)).toBe("backResend");
    expect(protectionText("backResend")).toContain("as the keyboard's page shows it");
    // Blue already on the keyboard from PeriHub: another colour, so that the change shows.
    expect(planOf(probe({ peripherals: [sentTo(g213, [["colour", colour("#0000ff")]])] })).to).toBe("#ff00ff");
    expect(initialChecks(plan)).toEqual({
      write_roundtrip: "skipped", found_again: "n/a", kept_after_replug: "n/a", restored: "skipped", undo_restored: "n/a",
    });
  });

  it("the K55 RGB gets its own lighting back through its page's choice and tests automatic give-back when idle", () => {
    const fresh = planOf(probe({ peripherals: [k55] }));
    expect(fresh.protections).toEqual(["sameSend", "notStored", "listedCommands", "giveBack", "otherPrograms", "backOwn"]);
    expect(fresh.undo).toBe(true);
    const active = planOf(probe({ peripherals: [sentTo(k55, [["zone-1", colour("#ff0000")]])] }));
    expect(active.protections.at(-1)).toBe("backOwnResend");
    expect(active.undo).toBe(false);
    const c = (s: Partial<DeviceStatus>) => candidates(status(s), [])[0].target;
    expect(saveTestOffers(c({ peripherals: [k55] }))).toEqual({ save: true, replug: false, undo: true });
  });

  it("only those keyboards, and not when the page may not change anything", () => {
    expect(whyNot(probe({ peripherals: [{ ...g213, key: "1038:1610" }] }))).toBe("settings.wizard.save.why.blind");
    expect(whyNot(probe({ peripherals: [{ ...g213, editable: false }] }))).toBe("settings.wizard.save.why.readOnly");
    expect(whyNot(probe({ peripherals: [{ ...g213, problem: "the keyboard lists 8070 at index 0d" }] }))).toBe("settings.wizard.save.why.readOnly");
    const c = (s: Partial<DeviceStatus>) => candidates(status(s), [])[0].target;
    expect(saveTestOffers(c({ peripherals: [g213] }))).toEqual({ save: true, replug: false, undo: false });
    expect(saveTestOffers(c({ peripherals: [{ ...g213, key: "1038:1610" }] })).save).toBe(false);
  });
});

/** A G300 kept in memory: what it stores, whether it is plugged in, and its 15-second undo. */
function fakeG300(opts: { forgets?: boolean; undoAfter?: number | null } = {}) {
  const info = structuredClone(g300);
  let plugged = true;
  let backup: G300Info | null = null;
  let undoIn: number | null = null;
  const calls: string[] = [];
  const io = {
    ...rust,
    readOnly: vi.fn(async () => false),
    status: vi.fn(async () => status({ g300: plugged ? info : null })),
    g300Info: vi.fn(async () => {
      if (!plugged) throw new Error("no G300");
      return structuredClone(info);
    }),
    g300Save: vi.fn(async (_profile: number, settings: { dpi_levels: number[] }) => {
      calls.push("save " + settings.dpi_levels[0]);
      backup = structuredClone(info);
      info.profiles[0].dpi_levels = [...settings.dpi_levels];
      undoIn = opts.undoAfter === undefined ? 3 : opts.undoAfter;
    }),
    g300KeepChanges: vi.fn(async () => {
      calls.push("keep");
      undoIn = null;
    }),
    g300UndoLastWrite: vi.fn(async () => {
      calls.push("undo now");
      if (backup) Object.assign(info, structuredClone(backup));
    }),
  } as unknown as WriteTestApi;
  const tick = () => {
    if (undoIn !== null && --undoIn <= 0 && backup) {
      Object.assign(info, structuredClone(backup));
      undoIn = null;
    }
  };
  const control = (react: (w: Waiting) => void = () => {}): TestControl & { seen: Waiting[]; last: TestStep[] } => {
    const ctl = {
      skip: false,
      cancelled: false,
      seen: [] as Waiting[],
      last: [] as TestStep[],
      progress(steps: TestStep[], w: Waiting) {
        ctl.last = steps;
        if (w) ctl.seen.push(w);
        react(w);
      },
      ask: async (): Promise<Answer> => "yes",
      sleep: async () => tick(),
    };
    return ctl;
  };
  /** The tester unplugs and plugs back in when asked. */
  const tester = (w: Waiting) => {
    if (w?.kind === "unplug") {
      plugged = false;
      if (opts.forgets) info.profiles[0].dpi_levels = [500, 1000];
    }
    if (w?.kind === "plug") plugged = true;
  };
  return { io, info, calls, control, tester };
}

describe("runSaveTest", () => {
  it.each([false, true])("restores after a rejected write without trying the change again (#363, changed=%s)", async (changed) => {
    const g305 = { ...mouse, model: "G305", product_id: 0xc53f, experimental: true, verified: false, receiver: true };
    const plan = planOf(probe({ mouse: g305 }, { mouseState: mouseState(800) }));
    let dpi = 800;
    const writes: number[] = [];
    const io = {
      ...rust,
      readOnly: async () => false,
      status: async () => status({ mouse: g305 }),
      mouseState: async () => mouseState(dpi),
      saveProfile: async (_profile: number, settings: { dpi_levels: number[] }) => {
        const next = settings.dpi_levels[1];
        writes.push(next);
        if (changed || next === 800) dpi = next;
        if (next !== 800) throw new Error("invalid argument (0x02)");
      },
      keepChanges: async () => {},
    } as unknown as WriteTestApi;
    const result = await runSaveTest(plan, io, { replug: true, undo: true }, fakeG300().control());
    expect(writes).toEqual(changed ? [850, 800] : [850]);
    expect(result.checks).toMatchObject({ write_roundtrip: "failed", restored: "passed", undo_restored: "skipped" });
    expect(dpi).toBe(800);
    expect(notes).toEqual([]);
  });

  /** A G Pro X Superlight whose test starts on its cable, with its receiver plugged in too (#379): unplugged, it is back
   * at once through the receiver, where PeriHub undoes a save that is not kept. */
  function cableThenReceiver(keep: () => Promise<boolean>, startOnReceiver = false) {
    const wired = { ...mouse, model: "G Pro X Superlight", product_id: 0xc094 };
    const radio = { ...wired, experimental: true, receiver: true };
    let now: MouseInfo | null = startOnReceiver ? radio : wired;
    let keeps = 0;
    let dpi = 800;
    let backup: number | null = null;
    const calls: string[] = [];
    const io = {
      ...rust,
      readOnly: async () => false,
      status: async () => {
        const seen = status({ mouse: now });
        now ??= radio;
        return seen;
      },
      mouseState: async () => mouseState(dpi),
      saveProfile: async (_profile: number, settings: { dpi_levels: number[] }) => {
        if (now?.experimental) backup = dpi;
        dpi = settings.dpi_levels[1];
        calls.push("save " + dpi + (now?.experimental ? " through the receiver" : ""));
      },
      keepChanges: async () => {
        calls.push("keep");
        // Only the confirmation of the restoration fails, not the initial save.
        const kept = keeps++ === 0 ? true : await keep();
        if (kept) backup = null;
        return kept;
      },
    } as unknown as WriteTestApi;
    return {
      plan: planOf(probe({ mouse: startOnReceiver ? radio : wired }, { mouseState: mouseState(800) })),
      io,
      calls,
      control: fakeG300().control((w) => {
        if (w?.kind === "unplug") now = null;
      }),
      /** The core's 20 seconds run out, or the mouse is opened again: a save that was not kept is undone. */
      undoLeft: () => {
        if (backup !== null) dpi = backup;
        backup = null;
        return dpi;
      },
    };
  }

  it("keeps the old value it put back through the receiver after a test that started on the cable (#379)", async () => {
    const m = cableThenReceiver(async () => true);
    expect(m.plan.undo).toBe(false);
    const result = await runSaveTest(m.plan, m.io, { replug: true, undo: false }, m.control);
    expect(result.checks).toEqual({
      write_roundtrip: "passed", found_again: "passed", kept_after_replug: "passed", restored: "passed", undo_restored: "n/a",
    });
    expect(m.calls).toEqual(["save 850", "keep", "save 800 through the receiver", "keep"]);
    expect(m.undoLeft()).toBe(800);
    expect(notes).toEqual([]);
  });

  it.each([
    ["is refused", async (): Promise<boolean> => false, "PeriHub undid the save before it was kept"],
    ["does not reach the mouse", async (): Promise<boolean> => { throw new Error("the device did not respond in time"); }, "the device did not respond in time"],
  ] as const)("does not confirm restoration when keeping the old value %s (#379)", async (_why, keep, reason) => {
    for (const startOnReceiver of [false, true]) {
      const m = cableThenReceiver(keep, startOnReceiver);
      expect(m.plan.undo).toBe(startOnReceiver);
      const result = await runSaveTest(m.plan, m.io, { replug: true, undo: true }, m.control);
      expect(result.checks).toMatchObject({
        write_roundtrip: "passed", found_again: "passed", kept_after_replug: "passed",
        restored: "failed", undo_restored: startOnReceiver ? "skipped" : "n/a",
      });
      expect(result.lines).toContain("  restored: failed (read back 800 DPI; could not confirm the restore was kept: " + reason + ")");
      expect(m.control.last.find((step) => step.id === "restore")?.state).toBe("fail");
      // No new test write while restoration remains unconfirmed.
      expect(m.calls.filter((call) => call.startsWith("save"))).toHaveLength(2);
      expect(m.undoLeft()).toBe(850);
      // save_test.rs puts 800 back over 850 from this note.
      expect(notes).toMatchObject([{ from: 800, to: 850 }]);
      notes = [];
    }
  });

  /** A G502 X PLUS with memory format 10, its receiver plugged in too (#490): unplugged, it is back at once through the
   * receiver, where PeriHub only reads that format. `replugs`: the tester then connects the cable when asked for it. */
  function cableThenReadOnlyReceiver(replugs: boolean) {
    const wired = { ...mouse, model: "G502 X PLUS", product_id: 0xc095, experimental: true, verified: false };
    const radio = { ...wired, experimental: false, writable: false, receiver: true };
    let now: MouseInfo | null = wired;
    let dpi = 800;
    let backup: number | null = null;
    let undoIn: number | null = null;
    const calls: string[] = [];
    const io = {
      ...rust,
      readOnly: async () => false,
      status: async () => {
        const seen = status({ mouse: now });
        now ??= radio;
        return seen;
      },
      mouseState: async () => mouseState(dpi),
      saveProfile: async (_profile: number, settings: { dpi_levels: number[] }) => {
        if (!now?.writable) {
          calls.push("refused");
          throw new Error("saving is not supported on this mouse model yet");
        }
        backup = dpi;
        undoIn = 3;
        dpi = settings.dpi_levels[1];
        calls.push("save " + dpi);
      },
      keepChanges: async () => {
        backup = undoIn = null;
        calls.push("keep");
        return true;
      },
    } as unknown as WriteTestApi;
    const control = fakeG300().control((w) => {
      if (w?.kind === "unplug") now = null;
      if (w?.kind === "plug" && w.cable && replugs) now = wired;
    });
    control.sleep = async () => {
      if (undoIn !== null && --undoIn <= 0 && backup !== null) {
        dpi = backup;
        backup = undoIn = null;
      }
    };
    return { plan: planOf(probe({ mouse: wired }, { mouseState: mouseState(800) })), io, calls, control, dpi: () => dpi };
  }

  it("asks for the cable when the mouse is back through a receiver PeriHub only reads it on (#490)", async () => {
    const m = cableThenReadOnlyReceiver(true);
    const result = await runSaveTest(m.plan, m.io, { replug: true, undo: true }, m.control);
    expect(result.checks).toEqual({
      write_roundtrip: "passed", found_again: "passed", kept_after_replug: "passed", restored: "passed", undo_restored: "passed",
    });
    expect(m.control.seen).toContainEqual({ kind: "plug", cable: true });
    expect(m.calls).toEqual(["save 850", "keep", "save 800", "keep", "save 850"]);
    expect(m.dpi()).toBe(800);
    expect(result.waitsForCable).toBe(false);
    expect(notes).toEqual([]);
  });

  it.each([["never comes back", false], ["is skipped by the tester", true]])(
    "reports no failure when the cable %s, and leaves the note that puts the old value back (#490)",
    async (_why, skips) => {
      const m = cableThenReadOnlyReceiver(false);
      const progress = m.control.progress;
      m.control.progress = (steps, w) => {
        progress(steps, w);
        if (skips && w?.kind === "plug" && w.cable) m.control.skip = true;
      };
      const result = await runSaveTest(m.plan, m.io, { replug: true, undo: true }, m.control);
      expect(result.checks).toEqual({
        write_roundtrip: "passed", found_again: "skipped", kept_after_replug: "skipped", restored: "skipped", undo_restored: "skipped",
      });
      expect(m.calls).toEqual(["save 850", "keep"]);
      expect(result.waitsForCable).toBe(true);
      expect(result.lines.join("\n")).toContain("goes back when its USB cable is connected");
      // save_test.rs puts 800 back over 850 from this note, once the mouse can be saved to again.
      expect(m.dpi()).toBe(850);
      expect(notes).toMatchObject([{ from: 800, to: 850 }]);
    },
  );

  it("changes, reads back, waits for the unplugging, reads again, puts the value back and lets it undo itself", async () => {
    const g = fakeG300();
    const ctl = g.control(g.tester);
    const plan = planOf(probe({ g300 }));
    const result = await runSaveTest(plan, g.io, { replug: true, undo: true }, ctl);
    expect(result.checks).toEqual({
      write_roundtrip: "passed", found_again: "passed", kept_after_replug: "passed", restored: "passed", undo_restored: "passed",
    });
    expect(g.info.profiles[0].dpi_levels).toEqual([500, 1000]);
    // Kept before the unplugging (else the unplugging would undo it) and after the value went back.
    expect(g.calls).toEqual(["save 750", "keep", "save 500", "keep", "save 750"]);
    expect(ctl.seen.map((w) => w?.kind)).toEqual(expect.arrayContaining(["unplug", "plug", "undo"]));
    expect(ctl.last.map((s) => s.state)).toEqual(["ok", "ok", "ok", "ok"]);
    expect(result.lines[0]).toBe(
      "Save test (run by PeriHub after the tester agreed, g300): the DPI of level 1 of profile 1, 500 DPI -> 750 DPI, saved to the device's memory",
    );
    expect(result.lines).toContain("  kept_after_replug: passed (read back 750 DPI)");
  });

  it("says so when the change is lost after unplugging, and still puts the old value back", async () => {
    const g = fakeG300({ forgets: true });
    const result = await runSaveTest(planOf(probe({ g300 })), g.io, { replug: true, undo: false }, g.control(g.tester));
    expect(result.checks.found_again).toBe("passed");
    expect(result.checks.kept_after_replug).toBe("failed");
    expect(result.lines).toContain("  kept_after_replug: failed (read back 500 DPI)");
    expect(result.checks.restored).toBe("passed");
    expect(result.checks.undo_restored).toBe("skipped");
  });

  it("skips the unplugging when the tester skips it, and the rest still runs", async () => {
    const g = fakeG300();
    const ctl = g.control((w) => {
      if (w?.kind === "unplug") ctl.skip = true;
    });
    const result = await runSaveTest(planOf(probe({ g300 })), g.io, { replug: true, undo: false }, ctl);
    expect(result.checks).toMatchObject({ write_roundtrip: "passed", found_again: "skipped", kept_after_replug: "skipped", restored: "passed" });
    expect(g.info.profiles[0].dpi_levels).toEqual([500, 1000]);
  });

  it("fails the undo check when the 15 seconds do not undo it, and puts the backup back itself", async () => {
    const g = fakeG300({ undoAfter: null });
    const result = await runSaveTest(planOf(probe({ g300 })), g.io, { replug: false, undo: true }, g.control());
    expect(result.checks.undo_restored).toBe("failed");
    expect(result.lines).toContain("  undo_restored: failed (still changed after 40 s)");
    expect(g.calls.at(-1)).toBe("undo now");
    expect(g.info.profiles[0].dpi_levels).toEqual([500, 1000]);
  });

  it("writes nothing in read-only mode", async () => {
    const g = fakeG300();
    (g.io.readOnly as ReturnType<typeof vi.fn>).mockResolvedValue(true);
    const result = await runSaveTest(planOf(probe({ g300 })), g.io, { replug: true, undo: true }, g.control());
    expect(g.io.g300Save).not.toHaveBeenCalled();
    expect(result.checks.write_roundtrip).toBe("skipped");
    expect(result.lines).toContain("  write_roundtrip: skipped (read-only mode is on)");
  });

  it("asks the tester about a colour it cannot read back, and gives the lights back", async () => {
    let lighting: string | null = null;
    const io = {
      ...rust,
      readOnly: async () => false,
      status: async () => status({ corsair: [{ ...corsair, lighting }] }),
      corsairSetLighting: vi.fn(async (_id: number, colour: string) => {
        lighting = colour;
      }),
      corsairLightingOff: vi.fn(async () => {
        lighting = null;
      }),
    } as unknown as WriteTestApi;
    const asked: string[] = [];
    let ticks = 0;
    const ctl: TestControl = {
      skip: false,
      cancelled: false,
      progress: () => {},
      ask: async (q) => {
        asked.push(q);
        return "yes";
      },
      // The device gives its lighting back by itself after a while.
      sleep: async () => {
        if (++ticks === 3) lighting = null;
      },
    };
    const result = await runSaveTest(planOf(probe({ corsair: [corsair] })), io, { replug: true, undo: true }, ctl);
    expect(io.corsairSetLighting).toHaveBeenCalledWith(0x1b4f, "#0000ff");
    expect(asked).toEqual(["colour", "back", "back"]);
    expect(result.checks).toEqual({
      write_roundtrip: "passed", found_again: "n/a", kept_after_replug: "n/a", restored: "passed", undo_restored: "passed",
    });
  });

  it("does not count the way back of a colour that never came on (issue #508)", async () => {
    const refused = "unexpected response from the device: it refused to open its lighting (status 0x06). Experimental lighting was turned off.";
    const io = {
      ...rust,
      readOnly: async () => false,
      status: async () => status({ corsair: [corsair] }),
      corsairSetLighting: vi.fn(async () => {
        throw refused;
      }),
      corsairLightingOff: vi.fn(async () => {}),
    } as unknown as WriteTestApi;
    const run = async (back: Answer) => {
      const asked: string[] = [];
      const ask = async (q: string) => (asked.push(q), back);
      const ctl: TestControl = { skip: false, cancelled: false, progress: () => {}, ask, sleep: async () => {} };
      const result = await runSaveTest(planOf(probe({ corsair: [corsair] })), io, { replug: true, undo: true }, ctl);
      expect(asked).toEqual(["back"]);
      expect(result.lines).toContain("  write_roundtrip: failed (" + refused + ")");
      return result;
    };
    const fine = await run("yes");
    expect(fine.checks).toMatchObject({ write_roundtrip: "failed", restored: "skipped", undo_restored: "skipped" });
    expect(fine.lines).toContain(
      "  restored: skipped (the change failed, so its way back was not tested; the tester sees the lighting from before)",
    );
    // Lights that are not as before are still a problem.
    expect((await run("no")).checks.restored).toBe("failed");
  });

  it("gives a device through a receiver its own DPI back when PeriHub had set none", async () => {
    let dpi = 1000;
    const io = {
      ...rust,
      readOnly: async () => false,
      status: async () => status({ receivers: [bolt] }),
      logitechLive: async () => ({ dpi, saved_dpi: null }),
      logitechSetDpi: vi.fn(async (_r: number, _s: number, v: number) => {
        dpi = v;
      }),
      logitechResetDpi: vi.fn(async () => {
        dpi = 800;
      }),
    } as unknown as WriteTestApi;
    const plan = planOf(probe({ receivers: [bolt] }, { live: { dpi: 1000, saved_dpi: null } as LogitechLive }));
    const ctl: TestControl = { skip: false, cancelled: false, progress: () => {}, ask: async () => "yes", sleep: async () => {} };
    const result = await runSaveTest(plan, io, { replug: false, undo: false }, ctl);
    expect(io.logitechSetDpi).toHaveBeenCalledWith(0xc548, 1, 1050);
    expect(io.logitechResetDpi).toHaveBeenCalledWith(0xc548, 1);
    expect(result.checks.restored).toBe("passed");
    expect(result.lines).toContain("  restored: passed (the device's own DPI, 800 DPI; it showed 1000 DPI before the test)");
  });
});

describe("a save test that did not finish", () => {
  it("is noted before the first write and dropped once the old value is back and read back", async () => {
    const g = fakeG300();
    const seen: UnfinishedTest[][] = [];
    const save = g.io.g300Save as ReturnType<typeof vi.fn>;
    const write = save.getMockImplementation() as (...args: unknown[]) => Promise<void>;
    save.mockImplementation(async (...args: unknown[]) => {
      seen.push(notes);
      return write(...args);
    });
    const plan = planOf(probe({ g300 }));
    expect(plan.device).toBe("Logitech G300");
    await runSaveTest(plan, g.io, { replug: true, undo: false }, g.control(g.tester));
    // Already there when the test wrote 750, still there when it wrote 500 back (not read back yet).
    expect(seen[0]).toMatchObject([{ device: "Logitech G300", change: { family: "g300", profile: 1, level: 0 }, from: 500, to: 750 }]);
    expect(seen[1]).toHaveLength(1);
    expect(notes).toEqual([]);
    // PeriHub left the device to the test while it ran, and has it back.
    expect(rust.saveTestBegin).toHaveBeenCalledWith(plan.change);
    expect(rust.saveTestEnd).toHaveBeenCalledWith(plan.change);
    expect(running.size).toBe(0);
  });

  it("stays when the old value could not go back, and the next test on that device does not start", async () => {
    const g = fakeG300();
    // Unplugged and never plugged back in: the test gives up waiting.
    const ctl = g.control((w) => {
      if (w?.kind === "unplug") g.tester(w);
    });
    const result = await runSaveTest(planOf(probe({ g300 })), g.io, { replug: true, undo: false }, ctl);
    expect(result.checks.restored).toBe("failed");
    expect(notes).toMatchObject([{ from: 500, to: 750 }]);
    expect(g.info.profiles[0].dpi_levels).toEqual([750, 1000]);
    // The test is over: PeriHub puts the value back once the G300 is there.
    expect(running.size).toBe(0);
    const again = fakeG300();
    const second = await runSaveTest(planOf(probe({ g300 })), again.io, { replug: false, undo: false }, again.control());
    expect(again.io.g300Save).not.toHaveBeenCalled();
    expect(second.lines).toContain("  write_roundtrip: skipped (an earlier save test on this device has not put its old value back yet)");
    expect(rust.saveTestEnd).toHaveBeenCalledTimes(1);
  });

  it("writes nothing when the note cannot be kept", async () => {
    const g = fakeG300();
    noteFails = true;
    const result = await runSaveTest(planOf(probe({ g300 })), g.io, { replug: false, undo: false }, g.control());
    expect(g.io.g300Save).not.toHaveBeenCalled();
    expect(result.checks.write_roundtrip).toBe("failed");
    expect(result.lines).toContain("  write_roundtrip: failed (PeriHub could not note the value to put back, so it changed nothing)");
    expect(running.size).toBe(0);
  });

  it("notes nothing for lighting that lasts for the session only", async () => {
    const io = {
      ...rust,
      readOnly: async () => false,
      status: async () => status({ corsair: [corsair] }),
      corsairSetLighting: vi.fn(async () => {}),
      corsairLightingOff: vi.fn(async () => {}),
    } as unknown as WriteTestApi;
    const ctl: TestControl = { skip: false, cancelled: false, progress: () => {}, ask: async () => "yes", sleep: async () => {} };
    await runSaveTest(planOf(probe({ corsair: [corsair] })), io, { replug: false, undo: false }, ctl);
    expect(rust.saveTestNote).not.toHaveBeenCalled();
  });
});

/** A keyboard that cannot report its lighting, kept in memory: what PeriHub sent to it, as the core keeps it. */
function fakeKeyboard(start: PeripheralInfo, answers: Answer[] = ["yes", "yes"], undoAfter: number | null = 3) {
  let info = start;
  let plugged = true;
  let undoIn: number | null = null;
  const sends: string[] = [];
  const asked: string[] = [];
  const io = {
    ...rust,
    readOnly: async () => false,
    status: async () => status({ peripherals: plugged ? [info] : [] }),
    peripheralSetBlind: vi.fn(async (_key: string, id: string, value: BlindValue) => {
      sends.push(id + " " + String(value.value));
      const giveBack = info.takes_over && id === "control" && value.value === "The keyboard itself";
      if (giveBack) {
        undoIn = null;
        info = {
          ...info,
          taken_over: false,
          on_trial: false,
          blind: info.blind.map((b) => (b.id === id ? { ...b, last: value } : { ...b, last: null })),
          blind_order: [],
        };
        return info;
      }
      const order = (info.blind_order ?? []).filter((x) => x !== id);
      const takenOver = info.takes_over ? true : info.taken_over;
      if (info.takes_over && !info.taken_over) undoIn = undoAfter;
      info = {
        ...info,
        taken_over: takenOver,
        on_trial: info.takes_over ? undoIn !== null : false,
        blind: info.blind.map((b) => (b.id === id ? { ...b, last: value } : b)),
        blind_order: [...order, id],
      };
      return info;
    }),
    peripheralKeepChanges: vi.fn(async () => {
      undoIn = null;
      info = { ...info, on_trial: false };
      return !!info.taken_over;
    }),
    peripheralUndo: vi.fn(async () => {
      undoIn = null;
      sends.push("undo");
      info = { ...info, taken_over: false, on_trial: false, blind_order: [] };
      return info;
    }),
  } as unknown as WriteTestApi;
  const ctl: TestControl & { skipUnplug?: boolean } = {
    skip: false,
    cancelled: false,
    progress(_steps: TestStep[], w: Waiting) {
      if (w?.kind === "unplug") {
        if (ctl.skipUnplug) ctl.skip = true;
        else plugged = false;
      }
      if (w?.kind === "plug") {
        plugged = true;
        // A keyboard that was unplugged comes back with nothing sent (a new connection).
        info = { ...start, blind_order: [] };
      }
    },
    ask: async (q) => {
      asked.push(q);
      return answers[asked.length - 1] ?? "yes";
    },
    sleep: async () => {
      if (undoIn !== null && --undoIn <= 0) {
        undoIn = null;
        info = { ...info, taken_over: false, on_trial: false, blind_order: [] };
      }
    },
  };
  return { io, ctl, sends, asked };
}

describe("runSaveTest on a keyboard that cannot report its lighting", () => {
  it("shows blue, asks, then sends again what PeriHub had sent, from the last setting that lit the whole keyboard", async () => {
    const before = sentTo(g213, [["area-4", colour("#ffffff")], ["effect", choice("Colour cycle")], ["speed", { type: "number", value: 3000 }], ["area-4", colour("#00ff00")]]);
    const k = fakeKeyboard(before);
    const result = await runSaveTest(planOf(probe({ peripherals: [before] })), k.io, { replug: true, undo: true }, k.ctl);
    expect(k.sends).toEqual(["colour #0000ff", "effect Colour cycle", "speed 3000", "area-4 #00ff00"]);
    expect(k.asked).toEqual(["colour", "back"]);
    expect(result.checks).toEqual({
      write_roundtrip: "passed", found_again: "n/a", kept_after_replug: "n/a", restored: "passed", undo_restored: "n/a",
    });
    expect(result.lines[0]).toBe("Save test (run by PeriHub after the tester agreed, keyboard-lighting): the lighting,  -> Blue, for this session only");
    expect(result.lines).toContain("  write_roundtrip: passed (seen by the tester)");
    expect(result.lines).toContain(
      "  restored: passed (seen by the tester; PeriHub sent again the lighting it had sent last, as its page shows it: Effect = Colour cycle, Time of one cycle (ms), for the effect sent last = 3000, Arrows and home keys = #00ff00)",
    );
    expect(rust.saveTestNote).not.toHaveBeenCalled();
    expect(running.size).toBe(0);
  });

  it("with nothing to send back, asks for the keyboard to be unplugged and plugged back in, then asks again", async () => {
    const k = fakeKeyboard(g213);
    const result = await runSaveTest(planOf(probe({ peripherals: [g213] })), k.io, { replug: false, undo: false }, k.ctl);
    expect(k.sends).toEqual(["colour #0000ff"]);
    expect(result.checks).toMatchObject({ write_roundtrip: "passed", restored: "passed" });
    expect(result.lines.find((l) => l.startsWith("  restored:"))).toContain("seen by the tester; the tester unplugged the keyboard and plugged it back in");
  });

  it("says so when the keyboard is not unplugged, and does not ask whether its lighting is back", async () => {
    const k = fakeKeyboard(g213);
    k.ctl.skipUnplug = true;
    const result = await runSaveTest(planOf(probe({ peripherals: [g213] })), k.io, { replug: false, undo: false }, k.ctl);
    expect(k.asked).toEqual(["colour"]);
    expect(result.checks.restored).toBe("skipped");
    expect(result.lines).toContain("  restored: skipped (the keyboard was not unplugged and plugged back in: it may show the test's colour until it is)");
  });

  it("gives the K55 RGB its own lighting back, then sends again PeriHub's colours, and a No fails the check", async () => {
    const before = sentTo(k55, [["zone-1", colour("#ff0000")]]);
    const k = fakeKeyboard(before, ["yes", "no"]);
    const result = await runSaveTest(planOf(probe({ peripherals: [before] })), k.io, { replug: false, undo: false }, k.ctl);
    expect(k.sends).toEqual(["colour #0000ff", "control The keyboard itself", "zone-1 #ff0000"]);
    expect(k.io.peripheralKeepChanges).toHaveBeenCalledWith("1b1c:1b3d");
    expect(result.checks).toMatchObject({ write_roundtrip: "passed", restored: "failed" });
  });

  it("tests automatic give-back on a Corsair legacy keyboard that starts on its own lighting", async () => {
    const k = fakeKeyboard(k55, ["yes", "yes", "yes"], 2);
    const result = await runSaveTest(planOf(probe({ peripherals: [k55] })), k.io, { replug: false, undo: true }, k.ctl);
    expect(k.sends).toEqual(["colour #0000ff", "control The keyboard itself", "colour #0000ff"]);
    expect(k.asked).toEqual(["colour", "back", "back"]);
    expect(result.checks).toEqual({
      write_roundtrip: "passed", found_again: "n/a", kept_after_replug: "n/a", restored: "passed", undo_restored: "passed",
    });
  });
});

describe("what PeriHub did with an unfinished test", () => {
  const test: UnfinishedTest = {
    device: "G502 HERO", at: 1, change: { family: "logitech-memory", productId: 0xc08b, profile: 1, level: 1, experimental: false },
    from: 1600, to: 1650,
  };
  const g300Test: UnfinishedTest = { device: "Logitech G300", at: 1, change: { family: "g300", profile: 1, level: 0 }, from: 500, to: 750 };
  const text = (r: UnfinishedResult) => unfinishedText(r);

  it("says it in the words of the interface", () => {
    expect(text({ kind: "restored", test, value: 1600 })).toBe(
      "G502 HERO: a save test was interrupted. PeriHub put the DPI of level 2 of profile 1 back to 1600 DPI.",
    );
    expect(text({ kind: "changed", test, value: 2400 })).toBe(
      "G502 HERO: a save test was interrupted, but the DPI of level 2 of profile 1 was changed since and is 2400 DPI now, so PeriHub changed nothing. Before the test it was 1600 DPI.",
    );
    expect(text({ kind: "readOnly", test })).toBe(
      "G502 HERO: a save test was interrupted, and the DPI of level 2 of profile 1 is still 1650 DPI. Read-only mode is on: turn it off and PeriHub puts 1600 DPI back.",
    );
    expect(text({ kind: "already", test, value: 1600 })).toContain("was already back to 1600 DPI");
    const pollTest: UnfinishedTest = {
      device: "ASUS ROG Chakram X", at: 1,
      change: { family: "peripheral", key: "0b05:1a1a", setting: "polling", index: 0, save: true, light: "" },
      from: 1000, to: 500,
    };
    expect(text({ kind: "restored", test: pollTest, value: 1000 })).toBe(
      "ASUS ROG Chakram X: a save test was interrupted. PeriHub put the polling rate back to 1000 Hz.",
    );
  });

  it("runs a polling-rate save test round trip (write, replug, restore, undo) when DPI and brightness are read-only", async () => {
    let currentRate = 1000;
    let plugged = true;
    let undoIn: number | null = null;
    const makeInfo = (): PeripheralInfo => ({
      ...peripheral,
      key: "0b05:1a1a",
      model: "ROG Chakram X",
      settings: { dpi_levels: [400, 800, 1600, 3200], polling_hz: currentRate, options: {}, leds: [] },
      limits: { dpi: null, polling_hz: [125, 250, 500, 1000], options: [], leds: [] },
    });
    const io = {
      ...rust,
      readOnly: vi.fn(async () => false),
      status: vi.fn(async () => status({ peripherals: plugged ? [makeInfo()] : [] })),
      peripheralInfo: vi.fn(async () => makeInfo()),
      peripheralChange: vi.fn(async (_k: string, wanted: PeripheralInfo["settings"]) => {
        currentRate = wanted.polling_hz!;
        undoIn = 2;
        return makeInfo();
      }),
      peripheralKeepChanges: vi.fn(async () => { undoIn = null; return true; }),
      peripheralUndo: vi.fn(async () => { currentRate = 1000; undoIn = null; return makeInfo(); }),
    } as unknown as WriteTestApi;
    const ctl: TestControl = {
      skip: false,
      cancelled: false,
      progress(_steps, w) {
        if (w?.kind === "unplug") plugged = false;
        if (w?.kind === "plug") plugged = true;
      },
      ask: async () => "yes",
      sleep: async () => {
        if (undoIn !== null && --undoIn <= 0) {
          undoIn = null;
          currentRate = 1000;
        }
      },
    };
    const result = await runSaveTest(planOf(probe({ peripherals: [makeInfo()] })), io, { replug: true, undo: true }, ctl);
    expect(result.checks).toEqual({
      write_roundtrip: "passed", found_again: "passed", kept_after_replug: "passed", restored: "passed", undo_restored: "passed",
    });
    expect(result.lines[0]).toBe("Save test (run by PeriHub after the tester agreed, peripheral): the polling rate, 1000 Hz -> 500 Hz, saved to the device's memory");
    expect(result.lines).toContain("  write_roundtrip: passed (read back 500 Hz)");
    expect(result.lines).toContain("  kept_after_replug: passed (read back 500 Hz)");
    expect(result.lines).toContain("  restored: passed (read back 1000 Hz)");
    expect(result.lines).toContain("  undo_restored: passed (read back 1000 Hz)");
    expect(currentRate).toBe(1000);
    expect(notes).toEqual([]);
  });

  it("points to the backups on the mouse page only, and says why the value did not go back", () => {
    const device = text({ kind: "failed", test, error: { why: "device", message: "the mouse did not answer" } });
    expect(device).toContain(": the mouse did not answer.");
    expect(device).toContain("Backups… on the mouse page");
    const back = text({ kind: "failed", test: g300Test, error: { why: "readsBack", value: 1000 } });
    expect(back).toContain("it reads 1000 DPI after the write");
    expect(back).toContain("on the device's page");
    expect(text({ kind: "failed", test: g300Test, error: { why: "notRead" } })).toContain("the value could not be read");
  });

  it("hands the notes of an older PeriHub over once", async () => {
    const old = [{ ...test, family: "logitech-memory" }];
    localStorage.setItem(OLD_UNFINISHED_KEY, JSON.stringify(old));
    const io = { saveTestImport: vi.fn(async () => {}) };
    await handOverUnfinished(io);
    expect(io.saveTestImport).toHaveBeenCalledWith(old);
    expect(localStorage.getItem(OLD_UNFINISHED_KEY)).toBeNull();
    await handOverUnfinished(io);
    expect(io.saveTestImport).toHaveBeenCalledTimes(1);
  });

  it("keeps them for the next start when PeriHub does not take them", async () => {
    localStorage.setItem(OLD_UNFINISHED_KEY, JSON.stringify([test]));
    const io = { saveTestImport: vi.fn(async () => Promise.reject("no")) };
    await expect(handOverUnfinished(io)).rejects.toBe("no");
    expect(localStorage.getItem(OLD_UNFINISHED_KEY)).not.toBeNull();
  });
});
