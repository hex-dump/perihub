import { describe, expect, it, vi } from "vitest";

vi.mock("./api", () => ({ errorText: (e: unknown) => (e instanceof Error ? e.message : String(e)) }));

import type {
  CorsairInfo, DeviceStatus, G300Info, LogitechLive, MouseInfo, MouseState, PeripheralInfo, ReceiverReport,
  UnsupportedReceiverDevice,
} from "./api";
import { candidates, type Answer, type Probed } from "./reportWizard";
import {
  initialChecks, protectionText, runSaveTest, saveTestOffers, saveTestPlan, type SaveTestPlan, type TestControl,
  type TestStep, type Waiting, type WriteTestApi,
} from "./saveTest";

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
    expect(whyNot(probe({ receivers: [{ ...bolt, open_slots: [] }] }, { live: { dpi: 1000, saved_dpi: null } as LogitechLive }))).toBe(
      "settings.wizard.save.why.asleep",
    );
  });

  it("the G300, another brand, a device through a receiver and a Corsair", () => {
    const g = planOf(probe({ g300 }));
    expect([g.from, g.to, g.undo]).toEqual([500, 750, true]);
    expect(g.protections).toEqual(["sameSave", "putsBack", "backupG300", "readBackG300", "validG300", "autoUndoG300"]);
    const p = planOf(probe({ peripherals: [peripheral] }));
    expect([p.from, p.to, p.persists]).toEqual([800, 900, "device"]);
    expect(planOf(probe({ peripherals: [{ ...peripheral, can_save: false }] })).persists).toBe(null);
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
    expect(saveTestOffers(c({ mouse: { ...mouse, bluetooth: 0xb024 } })).save).toBe(false);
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

  it("gives a device through a receiver its own DPI back when PeriHub had set none", async () => {
    let dpi = 1000;
    const io = {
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
