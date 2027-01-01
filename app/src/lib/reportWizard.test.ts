import { describe, expect, it, vi } from "vitest";

vi.mock("./api", () => ({ errorText: (e: unknown) => (e instanceof Error ? e.message : String(e)) }));

import type {
  CorsairInfo, DeviceStatus, G300Info, MouseInfo, MouseState, PeripheralInfo, ReceiverReport, ReportDevice,
  UnopenedMouse, UnsupportedReceiverDevice,
} from "./api";
import {
  answerMap, answersText, candidates, formAddress, issueDraft, prepareForm,
  questions, readDevice, redactDetails, reportMeta, reportText, type Probed, type ReadOnlyApi,
} from "./reportWizard";
import { machineReportBlock } from "./machineReport";
import { saveTestOffers, saveTestPlan } from "./saveTest";
import { missingStep } from "./testHistory";
import { stateStatus } from "./status";
import { unconfirmedDevices } from "./confirmPrompt";

const mouse = {
  product_id: 0xc08b,
  model: "G502 HERO",
  name: "G502 HERO Gaming Mouse",
  verified: true,
  experimental: false,
  pending_undo: false,
  receiver: false,
  bluetooth: null,
  link: null,
  host_mode: false,
  firmware: [{ kind: 0, name: "U1", version: "27.2.1" }],
  dpi: { min: 100, max: 25600, step: 50, list: [] },
  report_rates_ms: [1, 2],
  led_zones: [],
  features: [],
  onboard: {
    memory_model: 1, profile_format: 2, macro_format: 1, profile_count: 5, rom_profile_count: 5, button_count: 11,
    sector_count: 16, sector_size: 256, has_gshift: true, has_dpi_shift: true,
  },
  writable: true,
  writable_format: true,
  switches_back: true,
  profile_list: "own",
} as MouseInfo;

const g300 = {
  product_id: 0xc246, model: "G300", active_profile: 1, active_level: 1, active_raw: "f0 02 00 00", editable: true,
  pending_undo: false, profiles: [],
} as G300Info;

const corsair = {
  product_id: 0x1b4f, model: "M65", kind: "mouse", tested: false, receiver: null, leds: 3, firmware: "1.0", mode: 1,
  polling_hz: 1000, dpi: 800, read_errors: [], lighting: null,
} as CorsairInfo;

const peripheral = {
  key: "0b05:195c", vendor_id: 0x0b05, product_id: 0x195c, brand: "ASUS", model: "ROG Keris", kind: "mouse",
  source: "libratbag (MIT)", tested: false, profiles: 3, firmware: "1.02.03", battery: null, active_profile: 1, active_dpi: 1,
  readable: true,
  settings: { dpi_levels: [800], polling_hz: 1000, options: {}, leds: [] },
  limits: { dpi: { min: 100, max: 16000, step: 100 }, polling_hz: [1000], options: [], leds: [] },
  buttons: [], details: [], blind: [], editable: true, can_save: true, changes_stay: false, problem: null,
  pending_undo: false, raw: ["12 04 00 00 → 12 04 00 00 03 00"],
} as unknown as PeripheralInfo;

const device = {
  slot: 1, name: "MX Master 3S", kind: 3, protocol: "4.5", wireless_id: null, device_info: "02 xx xx xx xx 00",
  firmware: ["RBM 12.01"], features: [], dpi: { min: 200, max: 8000, step: 50, list: [] }, report_rates_ms: [],
  onboard: null, lighting: null, led_zones: [], battery: null, battery_reply: null, read_only: false, read_errors: [],
} as UnsupportedReceiverDevice;

const receiver = (unsupported: UnsupportedReceiverDevice[], extra: Partial<ReceiverReport> = {}) =>
  ({
    product_id: 0xc548, name: "Logi Bolt receiver", collections: [], bolt: true, unifying: false, reachable: true,
    denied: false, open_slots: [1], slots: [], unsupported, ...extra,
  }) as ReceiverReport;

const unknown: ReportDevice = {
  vendor_id: 0x1234, product_id: 0xabcd, manufacturer: "Acme", product: "Zap Mouse", bus: "USB",
  collections: [{ interface: 0, usage_page: 1, usage: 2 }],
  release: null, usb_interfaces: null, descriptors: [], feature_reports: null,
};

const status = (part: Partial<DeviceStatus>): DeviceStatus =>
  ({ mouse: null, g300: null, corsair: [], peripherals: [], receivers: [], qmk: [], ...part }) as DeviceStatus;

describe("candidates", () => {
  it("lists every connected device with its state", () => {
    const list = candidates(
      status({ mouse, g300, corsair: [corsair], peripherals: [peripheral], receivers: [receiver([device])] }),
      [unknown],
    );
    expect(list.map((c) => [c.name, c.state, c.kind])).toEqual([
      ["Logitech G502 HERO", "Supported", "mouse"],
      ["Logitech G300", "Supported", "mouse"],
      ["Corsair M65", "Experimental", "mouse"],
      ["ASUS ROG Keris", "Experimental", "mouse"],
      ["Logitech MX Master 3S", "Experimental", "mouse"],
      ["Acme Zap Mouse", "Not supported yet", "other"],
    ]);
    expect(new Set(list.map((c) => c.id)).size).toBe(list.length);
  });

  it("calls a mouse confirmed with its cable supported there, and experimental through its receiver (issue #490)", () => {
    const plus = { ...mouse, model: "G502 X PLUS", product_id: 0xc095, verified: false, experimental: true, cable_confirmed: true };
    const state = (m: MouseInfo) => candidates(status({ mouse: m }), []).map((c) => c.state);
    expect(state(plus)).toEqual(["Supported"]);
    expect(state({ ...plus, receiver: true })).toEqual(["Experimental"]);
    expect(state({ ...plus, receiver: true, receiver_confirmed: true })).toEqual(["Supported"]);
  });

  it("offers a receiver with nothing paired that answers, but not a Unifying receiver Linux keeps closed", () => {
    expect(candidates(status({ receivers: [receiver([])] }), []).map((c) => c.name)).toEqual(["Logi Bolt receiver"]);
    expect(candidates(status({ receivers: [receiver([], { unifying: true, denied: true })] }), [])).toEqual([]);
  });

  it("leaves out the QMK keyboards, which have a page of their own, and headsets", () => {
    const qmk = [{ key: "1234:abcd" }] as DeviceStatus["qmk"];
    const telephonyHeadset: ReportDevice = {
      ...unknown,
      product_id: 0x0aaa,
      product: "PRO X",
      collections: [{ interface: 3, usage_page: 0x0b, usage: 5 }],
    };
    const namedHeadset: ReportDevice = {
      ...unknown,
      product_id: 0x0a87,
      product: "Logitech Headset",
      collections: [{ interface: 3, usage_page: 0x0c, usage: 1 }],
    };
    expect(candidates(status({ qmk }), [unknown])).toEqual([]);
    expect(candidates(status({}), [telephonyHeadset, namedHeadset])).toEqual([]);
    expect(candidates(status({}), [])).toEqual([]);
  });
});

// Issue #379: recognized by cable and through the receiver, and never in the list of Test my device.
describe("a mouse that could not be opened", () => {
  const failed: UnopenedMouse = {
    product_id: 0xc094, model: "G Pro X Superlight", bluetooth: null, link: null, error: "refused (0x05)",
    step: "reading the profile list", request: "0x8100 function 5", transcript: "{}", message: "",
  };
  const link = { receiver_id: 0xc547, slot: 1, wireless_id: 0x4093 };
  const lightspeed = receiver([], { product_id: 0xc547, name: "LIGHTSPEED receiver", bolt: false });

  it.each([
    ["by cable", null, "unopened:046d:c094", "usb", null],
    ["through its receiver", link, "unopened:046d:c547-1", "receiver", 1],
  ])("is listed %s as not opened, with a report and nothing to save", async (_, link, id, connection, slot) => {
    const now = status({ mouse_unopened: [{ ...failed, link }], receivers: link ? [lightspeed] : [] });
    const list = candidates(now, []);
    // The receiver is not listed too: the mouse's own report says more.
    expect(list.map((c) => [c.id, c.name, c.state, c.kind])).toEqual([[id, "Logitech G Pro X Superlight", "Not opened", "mouse"]]);
    expect(stateStatus(list[0].state)).toBe("warn");

    // Only the status is asked for: nothing is sent to the mouse.
    const io = { status: vi.fn().mockResolvedValue(now) } as unknown as ReadOnlyApi;
    const probed = await readDevice(list[0], io);
    expect(probed.readings.map((r) => r.state)).toEqual(["ok"]);
    expect(questions(probed).map((q) => q.id)).toEqual(["name"]);
    expect(saveTestPlan(probed)).toEqual({ none: "settings.wizard.save.why.notOpened" });
    expect(saveTestOffers(list[0].target)).toEqual({ save: false, replug: false, undo: false });

    const address = new URLSearchParams(formAddress(list[0], null, "0.17.0", "windows x86_64").split("?")[1]);
    expect(address.get("title")).toBe("Logitech G Pro X Superlight test report");
    expect(address.get("device-type")).toBe("Mouse");
    expect(address.get("report")).toContain("Mouse: G Pro X Superlight (not opened)");
    const meta = reportMeta(list[0], { version: "0.17.0", build: null, system: "windows x86_64" }, {}, {});
    expect(JSON.stringify(meta)).toContain('"connection":"' + connection + '"');
    expect(JSON.stringify(meta)).toContain('"slot":' + slot);
    expect(missingStep(list[0], null)).toBe("all");
    // Nobody is asked to confirm a mouse that did not open.
    expect(unconfirmedDevices(now)).toEqual([]);
  });

  it("keeps the receiver in the list when it is another one", () => {
    const list = candidates(status({ mouse_unopened: [failed], receivers: [lightspeed] }), []);
    expect(list.map((c) => c.id)).toEqual(["unopened:046d:c094", "receiver:c547"]);
  });
});

describe("candidates the request filter turns away or holds back", () => {
  const audio: ReportDevice = {
    ...unknown, vendor_id: 0x1b80, product_id: 0xb50c, product: "GAMDIAS USB Audio Device",
    collections: [{ interface: 3, usage_page: 0x0c, usage: 1 }],
  };
  const gamepad: ReportDevice = { ...unknown, product_id: 0x0001, product: "Acme Pad", collections: [{ interface: 0, usage_page: 1, usage: 5 }] };
  const vendor: ReportDevice = {
    ...unknown, product_id: 0x0002, product: "Acme Vendor Mouse",
    collections: [{ interface: 0, usage_page: 1, usage: 2 }, { interface: 1, usage_page: 0xff00, usage: 1 }],
  };

  it("does not list an audio card or a gamepad: there is nothing to request", () => {
    expect(candidates(status({}), [audio, gamepad])).toEqual([]);
  });

  it("lists a plain mouse as one with no settings channel, and a device with a vendor collection as one to ask for", () => {
    const list = candidates(status({}), [unknown, vendor]);
    expect(list.map((c) => [c.name, c.request?.kind])).toEqual([
      ["Acme Zap Mouse", "no-channel"],
      ["Acme Vendor Mouse", "ask"],
    ]);
  });

  it("opens the form of a device the user said has software for it with the program named, and without it otherwise", () => {
    const [u] = candidates(status({}), [unknown]);
    const named = new URL(formAddress(u, null, "0.12.0", "linux x86_64", null, "Acme Studio"));
    expect(named.searchParams.get("features")).toBe("Official software: Acme Studio");
    expect(named.searchParams.get("details")).toContain('"software_changes_settings":"yes"');
    expect(new URL(formAddress(u, null, "0.12.0", "linux x86_64")).searchParams.has("features")).toBe(false);
    // The block stays whole through the hiding of private details, taken out of the details and put last.
    const form = prepareForm(formAddress(u, null, "0.12.0", "linux x86_64", null, "Acme Studio"), "", []);
    expect(form.block).toContain('<!-- perihub:report\n{"v":1,"form":"request","usb":"1234:abcd"');
    expect(form.fields.find(([name]) => name === "details")?.[1]).not.toContain("perihub:report");
    expect(reportText(form).endsWith("not read\n" + form.block)).toBe(true);
    expect(form.fields.find(([name]) => name === "features")?.[1]).toBe("Official software: Acme Studio");
  });

  it("uses the exact model for title and model field while keeping the original USB name in details and redacting software", () => {
    const generic: ReportDevice = {
      ...unknown,
      vendor_id: 0x0c45,
      product_id: 0x8006,
      manufacturer: "SONiX",
      product: "USB Keyboard",
      collections: [{ interface: 0, usage_page: 1, usage: 6 }, { interface: 1, usage_page: 0xff00, usage: 1 }],
    };
    const [u] = candidates(status({}), [generic]);
    const address = formAddress(u, null, "0.18.0", "linux x86_64", null, "/home/ann/App", "Redragon K708 Pro");
    const form = prepareForm(address, "", ["ann"]);
    const draft = issueDraft(form);
    expect(draft.title).toBe("Device request: Redragon K708 Pro");
    expect(draft.body).toContain("### Device model\n\nRedragon K708 Pro");
    expect(draft.body).toContain("Device: SONiX USB Keyboard");
    expect(draft.body).toContain("Official software: /home/[user]/App");
    expect(draft.body).not.toContain("/home/ann");
    expect(form.block).toContain('"software":"/home/[user]/App"');
    expect(form.block).not.toContain("/home/ann");
  });
});

/** An api where anything that is not a reading fails the test. */
function readingApi(part: Partial<ReadOnlyApi> = {}): ReadOnlyApi {
  return {
    status: vi.fn().mockResolvedValue(status({})),
    devicesForReport: vi.fn().mockResolvedValue([]),
    mouseLive: vi.fn(),
    mouseState: vi.fn().mockRejectedValue("not asked"),
    g300Info: vi.fn(),
    peripheralInfo: vi.fn(),
    logitechLive: vi.fn(),
    ...part,
  } as ReadOnlyApi;
}

describe("readDevice", () => {
  it("reads a mouse's status and live values, and nothing else", async () => {
    const [c] = candidates(status({ mouse }), []);
    const io = readingApi({
      status: vi.fn().mockResolvedValue(status({ mouse: { ...mouse, model: "G502 HERO 2" } })),
      mouseLive: vi.fn().mockResolvedValue({ active_profile: 2, current_dpi: 1600, battery: { percent: 80 } }),
    });
    const seen: string[][] = [];
    const result = await readDevice({ ...c, id: c.id }, io, (r) => seen.push(r.map((x) => x.state)));
    expect(result.readings.map((r) => r.state)).toEqual(["ok", "ok"]);
    expect(result.readings[1].detail).toBe("profile 2, DPI 1600, battery 80 %");
    // The old reading of the status is not kept: ids stay the same, the info is the new one.
    expect(result.candidate.target.type === "mouse" && result.candidate.target.mouse.model).toBe("G502 HERO 2");
    expect(seen[0]).toEqual(["run", "wait"]);
    expect(seen.at(-1)).toEqual(["ok", "ok"]);
  });

  it("takes the new reading of a device of another brand, with the answers it gave", async () => {
    const [c] = candidates(status({ peripherals: [peripheral] }), []);
    const fresh = { ...peripheral, raw: ["a", "b"] };
    const io = readingApi({
      status: vi.fn().mockResolvedValue(status({ peripherals: [peripheral] })),
      peripheralInfo: vi.fn().mockResolvedValue(fresh),
    });
    const result = await readDevice(c, io);
    expect(io.peripheralInfo).toHaveBeenCalledWith("0b05:195c");
    expect(result.candidate.target.type === "peripheral" && result.candidate.target.info.raw).toEqual(["a", "b"]);
  });

  it("keeps going when one reading fails, and says why", async () => {
    const [c] = candidates(status({ g300 }), []);
    const io = readingApi({
      status: vi.fn().mockResolvedValue(status({ g300 })),
      g300Info: vi.fn().mockRejectedValue("no answer from the mouse"),
    });
    const result = await readDevice(c, io);
    expect(result.readings.map((r) => r.state)).toEqual(["ok", "fail"]);
    expect(result.readings[1].detail).toBe("no answer from the mouse");
    expect(result.candidate.target.type).toBe("g300");
  });

  it("stops when the device is gone", async () => {
    const [c] = candidates(status({ mouse }), []);
    const io = readingApi();
    const result = await readDevice(c, io);
    expect(result.readings.map((r) => r.state)).toEqual(["fail", "skip"]);
    expect(io.mouseLive).not.toHaveBeenCalled();
  });

  it("does not ask a Logitech device that is asleep", async () => {
    const asleep = receiver([device], { open_slots: [] });
    const [c] = candidates(status({ receivers: [asleep] }), []);
    const io = readingApi({ status: vi.fn().mockResolvedValue(status({ receivers: [asleep] })) });
    const result = await readDevice(c, io);
    expect(io.logitechLive).not.toHaveBeenCalled();
    expect(result.readings[1].state).toBe("skip");
    expect(result.live).toBeNull();
  });

  it("reads a Logitech device's DPI, and a Corsair device and an unknown one nothing more", async () => {
    const open = receiver([device]);
    const [l] = candidates(status({ receivers: [open] }), []);
    const live = { battery: null, dpi: 1200, saved_dpi: null };
    const io = readingApi({
      status: vi.fn().mockResolvedValue(status({ receivers: [open] })),
      logitechLive: vi.fn().mockResolvedValue(live),
    });
    expect((await readDevice(l, io)).live).toEqual(live);
    expect(io.logitechLive).toHaveBeenCalledWith(0xc548, 1);

    const [k] = candidates(status({ corsair: [corsair] }), []);
    const corsairIo = readingApi({ status: vi.fn().mockResolvedValue(status({ corsair: [corsair] })) });
    expect((await readDevice(k, corsairIo)).readings).toHaveLength(1);

    const [u] = candidates(status({}), [unknown]);
    const unknownIo = readingApi({ devicesForReport: vi.fn().mockResolvedValue([unknown]) });
    expect((await readDevice(u, unknownIo)).readings.map((r) => r.state)).toEqual(["ok"]);
  });
});

describe("the form", () => {
  const targets = (): [string, ReturnType<typeof candidates>[number]][] =>
    candidates(
      status({ mouse, g300, corsair: [corsair], peripherals: [peripheral], receivers: [receiver([device]), receiver([], { product_id: 0xc52b, unifying: true })] }),
      [unknown],
    ).map((c) => [c.name, c]);

  it.each(targets())("builds the form of %s from the existing builders", (_name, c) => {
    const address = formAddress(c, null, "0.9.0", "linux x86_64");
    expect(address.startsWith("https://github.com/hex-dump/perihub/issues/new?template=")).toBe(true);
    const form = prepareForm(address, "", []);
    expect(form.base.endsWith("&")).toBe(true);
    expect(address.startsWith(form.base)).toBe(true);
    expect(reportText(form)).toContain("PeriHub 0.9.0 on linux x86_64");
    const draft = issueDraft(form);
    expect(draft.title.length).toBeGreaterThan(0);
    expect(draft.body).toContain("PeriHub 0.9.0 on linux x86_64");
  });

  it("uses the device request for a device PeriHub does not know, and keeps its text in details", () => {
    const [u] = candidates(status({}), [unknown]);
    const form = prepareForm(formAddress(u, null, "0.9.0", "linux x86_64"), "", []);
    expect(form.base).toContain("template=device_request.yml");
    expect(form.textField).toBe("details");
    expect(reportText(form)).toContain("USB ID: 1234:abcd (USB)");
  });

  it("hides private details in every field and adds the checklist to the report", () => {
    const [c] = candidates(status({ peripherals: [{ ...peripheral, firmware: "1.0 serial: AB12CD34EF", details: [["Log", "/home/ann/x"]] } as PeripheralInfo] }), []);
    const form = prepareForm(formAddress(c, null, "0.9.0", "linux x86_64"), "What I tried:\n  worked: DPI", ["ann"]);
    const text = reportText(form);
    expect(text).toContain("serial: [id hidden]");
    expect(text).toContain("Log: /home/[user]/x");
    expect(text).not.toContain("ann");
    expect(text.endsWith("What I tried:\n  worked: DPI")).toBe(true);
    expect(form.hidden.map((h) => h.what).sort()).toEqual(["serial number or unit id", "user name in a path"]);
    // The issue draft holds what the preview shows.
    const draft = issueDraft(form);
    expect(draft.body).toContain("serial: [id hidden]");
    expect(draft.body).toContain("Log: /home/[user]/x");
    expect(draft.body).not.toContain("ann");
    expect(draft.body).toContain("What I tried:\n  worked: DPI");
  });

  it("adds the write log lines after the report and before the checklist, hidden like the rest", () => {
    const [c] = candidates(status({ peripherals: [peripheral] }), []);
    const writes = ["Writes this session: 1 sent, 0 refused:", "  10:00:00 ROG Keris: save, 4 bytes, failed in /home/ann/x"];
    const form = prepareForm(formAddress(c, null, "0.9.0", "linux x86_64"), "What I tried:", ["ann"], writes);
    const text = reportText(form);
    expect(text).toContain("\nWrites this session: 1 sent, 0 refused:\n  10:00:00 ROG Keris: save, 4 bytes, failed in /home/[user]/x\n\nWhat I tried:");
    expect(text).not.toContain("ann");
  });

  it("keeps the bytes of a device request: raw descriptors, feature reports and the recording (issue #93)", () => {
    const [u] = candidates(status({}), [{ ...unknown, descriptors: [{ interface: 1, hex: "0643ff0a0206a1018511", collections: null }] }]);
    const recording = "   +0.000 → SET_REPORT if1 11ff0c3a0001ff000000000000000000";
    const form = prepareForm(formAddress(u, null, "0.9.0", "linux x86_64", recording), "", ["ann"]);
    const text = reportText(form);
    expect(text).toContain("interface 1: 0643ff0a0206a1018511");
    expect(text).toContain("11ff0c3a0001ff000000000000000000");
    expect(text).not.toContain("[id hidden]");
  });

  it("still hides an id above the byte sections", () => {
    const { text, hidden } = redactDetails("Device: serial: AB12CD34EF\nRaw descriptors (hex):\n  interface 0: 0501090605070c0d0e0f", []);
    expect(text).toBe("Device: serial: [id hidden]\nRaw descriptors (hex):\n  interface 0: 0501090605070c0d0e0f");
    expect(hidden).toEqual([{ what: "serial number or unit id", count: 1 }]);
  });

  it("leaves the write log out of a device request", () => {
    const [u] = candidates(status({}), [unknown]);
    const form = prepareForm(formAddress(u, null, "0.9.0", "linux x86_64"), "", [], ["Writes this session: 0 sent, 0 refused"]);
    expect(reportText(form)).not.toContain("Writes this session");
  });

  it("keeps a long unknown-device recording complete to its end marker without link truncation", () => {
    const [u] = candidates(status({}), [unknown]);
    const lines = Array.from({ length: 400 }, (_, i) => `   +${i}.000 → SET_REPORT if1 11ff0c3a0001ff000000000000000000`);
    const endMarker = "   +999.999 → SET_REPORT if1 deadbeefcafebabe0000000000000000 # END_MARKER";
    const recording = [...lines, endMarker].join("\n");
    const address = formAddress(u, null, "0.18.0", "linux x86_64", recording, "Acme Studio", "Acme Zap Pro");
    const form = prepareForm(address, "", ["ann"]);
    const text = reportText(form);
    const draft = issueDraft(form);
    expect(text).toContain(endMarker);
    expect(text).not.toContain("left out of the link");
    expect(draft.title).toBe("Device request: Acme Zap Pro");
    expect(draft.body).toContain("### Device model\n\nAcme Zap Pro");
    expect(draft.body).toContain(endMarker);
    expect(draft.body).toMatch(/\n\n<!-- perihub:report\n\{"v":1,"form":"request","usb":"1234:abcd".*\n-->$/);
    expect(draft.body.split("perihub:report")).toHaveLength(2);
  });
});

describe("questions", () => {
  const first = (s: Partial<DeviceStatus>, u: ReportDevice[] = []) => candidates(status(s), u)[0];
  const probed = (c: ReturnType<typeof first>, more: Partial<Probed> = {}): Probed => ({
    candidate: c, live: null, mouseLive: null, mouseState: null, readings: [], ...more,
  });
  const ids = (p: Probed) => questions(p).map((q) => q.id);
  const state = {
    active_profile: 2, active_dpi_index: 1, current_dpi: 1600, macro_space: 100, profile_list: "own",
    profiles: [1, 2, 3].map((number) => ({
      number, enabled: true,
      settings: { report_rate_ms: 1, dpi_levels: [800, 1600, 3200], default_dpi_index: 1, shift_dpi_index: 0, buttons: [], gshift_buttons: [], leds: [] },
    })),
  } as MouseState;

  it("asks about every value PeriHub read, with the value in the question", () => {
    const p = probed(first({ mouse }), { mouseState: state, mouseLive: { active_profile: 2, active_dpi_index: 1, current_dpi: 1600, battery: null } });
    expect(ids(p)).toEqual(["name", "firmware", "profile", "dpi", "polling"]);
    const texts = questions(p).map((q) => q.text());
    expect(texts[0]).toBe("PeriHub shows it as Logitech G502 HERO. Is that the right model?");
    expect(texts[1]).toContain("U1 27.2.1");
    expect(texts[2]).toBe("PeriHub reads profile 2 of 3 as the one in use. Is that right?");
    expect(texts[3]).toBe("PeriHub reads 1600 DPI in use, with the levels 800 / 1600 / 3200. Is that what your Logitech G502 HERO uses?");
    expect(texts[4]).toContain("1000 Hz");
  });

  it("uses the connection rate ahead of the stored profile rate on the G502 X PLUS (#358)", () => {
    const polling = (rate_now_hz: number | null) => {
      const plus: MouseInfo = {
        ...mouse, model: "G502 X PLUS", receiver: true,
        link: { receiver_id: 0xc547, slot: 1, wireless_id: 0x4099 },
        extended: {
          dpi_y: null, dpi_now: null, rates_wired_hz: [], rates_wireless_hz: [125, 250, 500, 1000],
          rate_now_hz, raw: [], profiles: [], errors: [],
        },
      };
      const p = probed(first({ mouse: plus }), { mouseState: state });
      return questions(p).filter((q) => q.id === "polling").map((q) => q.text());
    };
    expect(polling(500)).toEqual([expect.stringContaining("500 Hz")]);
    expect(polling(null)).toEqual([expect.stringContaining("1000 Hz")]);
  });

  it("asks only about what it really has", () => {
    // Without the profiles, only the DPI in use and the battery.
    const live = { active_profile: 1, active_dpi_index: 0, current_dpi: 800, battery: { percent: 55, estimated: false, state: "discharging" } } as const;
    expect(ids(probed(first({ mouse }), { mouseLive: live }))).toEqual(["name", "firmware", "dpi", "battery"]);
    expect(ids(probed(first({ receivers: [receiver([])] })))).toEqual(["name"]);
    expect(ids(probed(first({}, [unknown])))).toEqual([]);
    expect(ids(probed(first({ corsair: [corsair] })))).toEqual(["name", "firmware", "polling", "dpi"]);
    expect(ids(probed(first({ corsair: [{ ...corsair, kind: "keyboard" }] })))).toEqual(["name", "firmware", "polling"]);
    expect(ids(probed(first({ peripherals: [peripheral] })))).toEqual(["name", "firmware", "profile", "dpi", "polling"]);
  });

  it("says the DPI of a SCIMITAR RGB are the mouse's own memory, which iCUE may not show (issue #318)", () => {
    const scimitar = {
      ...peripheral, key: "1b1c:1b1e", vendor_id: 0x1b1c, product_id: 0x1b1e, brand: "Corsair", model: "SCIMITAR RGB",
      profiles: 1, active_profile: null, active_dpi: 1,
      settings: { dpi_levels: [100, 800, 100, 3000, 100], polling_hz: 1000, options: {}, leds: [] },
    } as unknown as PeripheralInfo;
    const list = questions(probed(first({ peripherals: [scimitar] })));
    const text = list.find((q) => q.id === "dpi")!.text();
    expect(text).toContain("PeriHub reads 100 DPI in use, with the levels 100 / 800 / 100 / 3000 / 100, from the mouse's own memory.");
    expect(text).toContain("The official software can keep other DPI on the computer");
    const harpoon = { ...scimitar, key: "1b1c:1b3c", product_id: 0x1b3c, model: "HARPOON RGB" } as unknown as PeripheralInfo;
    expect(questions(probed(first({ peripherals: [harpoon] }))).find((q) => q.id === "dpi")!.text()).toContain("own memory");
    // Every other mouse keeps the plain question.
    const plain = questions(probed(first({ peripherals: [peripheral] }))).find((q) => q.id === "dpi")!.text();
    expect(plain).not.toContain("own memory");
  });

  it("writes the answers in English, and only what was answered", () => {
    const list = questions(probed(first({ corsair: [corsair] })));
    expect(answersText(list, {})).toBe("");
    expect(answersText(list, { name: "yes", polling: "no", dpi: "unsure", firmware: "skipped" })).toBe(
      [
        "Checked by the tester (what PeriHub read, and the answer):",
        "  [yes] PeriHub shows it as Corsair M65. Is that the right model?",
        "  [no] PeriHub reads a polling rate of 1000 Hz. Is that what your Corsair M65 uses?",
        "  [not sure] PeriHub reads 800 DPI in use. Is that what your Corsair M65 uses?",
      ].join("\n"),
    );
    expect(answerMap(list, { name: "yes" })).toEqual({ name: "yes", firmware: "skipped", polling: "skipped", dpi: "skipped" });
  });
});

describe("the block", () => {
  const first = (s: Partial<DeviceStatus>, u: ReportDevice[] = []) => candidates(status(s), u)[0];
  const app = { version: "0.12.0", build: null, system: "windows x86_64" };

  it("holds what the triage reads, the same for every kind of device", () => {
    const meta = reportMeta(first({ mouse }), app, { name: "yes" }, { write_roundtrip: "passed" }, "logitech-memory");
    expect(meta).toEqual({
      v: 1, form: "test", usb: "046d:c08b", receiver: null, slot: null, kind: "mouse", brand: "Logitech", name: "Logitech G502 HERO",
      connection: "usb", version: "0.12.0", build: null, os: "Windows", answers: { name: "yes" }, checks: { write_roundtrip: "passed" },
      family: "logitech-memory",
    });
    const request = reportMeta(first({}, [unknown]), { ...app, system: "linux x86_64" }, {}, {});
    expect(request.form).toBe("request");
    expect(request.os).toBe("Linux");
    expect(request.usb).toBe("1234:abcd");
    expect(reportMeta(first({ peripherals: [peripheral] }), app, {}, {}).brand).toBe("ASUS");
  });

  // Issue #633: 0x0005 on the G610 already starts with "Logitech ".
  it("does not repeat Logitech in candidate names or report metadata", () => {
    const g610 = receiver([{ ...device, slot: 0xff, name: "Logitech Gaming Keyboard G610", kind: 0 }], {
      product_id: 0xc338,
      name: "USB cable",
      direct: true,
      bolt: false,
      open_slots: [0xff],
      slots: ["usage page ff43, usage 0602, index ff: HID++ 4.2"],
    });
    const c = first({ receivers: [g610] });
    expect(c.name).toBe("Logitech Gaming Keyboard G610");
    expect(reportMeta(c, app, { name: "yes" }, {}).name).toBe("Logitech Gaming Keyboard G610");
  });

  it("is an HTML comment that nothing in a name can end", () => {
    const c = first({ corsair: [{ ...corsair, model: "M65 --> <b>" }] });
    const block = machineReportBlock(reportMeta(c, app, {}, {}));
    expect(block.startsWith("<!-- perihub:report\n")).toBe(true);
    expect(block.endsWith("\n-->")).toBe(true);
    const inner = block.slice("<!-- perihub:report\n".length, -"\n-->".length);
    expect(inner).not.toMatch(/[<>]/);
    expect(JSON.parse(inner).name).toBe("Corsair M65 --> <b>");
  });

  it("goes after the report in the form's box, and after the whole issue when it is made directly", () => {
    const c = first({ peripherals: [peripheral] });
    const block = machineReportBlock(reportMeta(c, app, { name: "yes" }, {}));
    const form = prepareForm(formAddress(c, null, "0.12.0", "windows x86_64"), "Checked by the tester:", [], [], block);
    expect(reportText(form).endsWith("Checked by the tester:\n\n" + block)).toBe(true);
    // The form wants a device type: the test form of the wizard always has one.
    expect(form.fields.find(([name]) => name === "device-type")?.[1]).toBe("Mouse");
    const draft = issueDraft(form, "The DPI button does nothing");
    expect(draft.form).toBe("test");
    expect(draft.title).toBe("ASUS ROG Keris test report");
    expect(draft.body).toContain("### Device type\n\nMouse");
    expect(draft.body).toContain("### Test report\n\n" + "\x60".repeat(3) + "text\n");
    expect(draft.body).toContain("### What is wrong or missing\n\nThe DPI button does nothing");
    expect(draft.body.endsWith("\n\n" + block)).toBe(true);
    // Once only: not also inside the code block.
    expect(draft.body.split("perihub:report").length).toBe(2);
    const request = issueDraft(prepareForm(formAddress(first({}, [unknown]), null, "0.12.0", "linux x86_64"), "", []));
    expect(request.form).toBe("request");
    expect(request.body).toContain("### USB ID (vendor:product)\n\n1234:abcd");
    expect(request.body).toContain("### What PeriHub saw");
  });

  it("handles dynamically discovered read-only direct USB and Bluetooth Logitech devices without duplicating them", () => {
    const dynamicMouse: UnsupportedReceiverDevice = {
      ...device,
      slot: 0xff,
      name: "MX Anywhere 4",
      kind: 3,
      wireless_id: 0x40ff,
      read_only: true,
      features: [{ id: 0x0001, kind: 0, version: 1 }, { id: 0x2201, kind: 0, version: 2 }],
    };
    const btReceiver = receiver([dynamicMouse], {
      product_id: 0xb099,
      name: "Bluetooth connection",
      collections: ["interface -1, usage page 0001, usage 0002", "interface -1, usage page ff43, usage 0202"],
      bolt: false,
      direct: true,
      open_slots: [0xff],
      slots: ["usage page ff43, usage 0202, index ff: HID++ 4.5"],
    });
    const usbReceiver = receiver([{ ...dynamicMouse, name: "G999", kind: 0, dpi: null }], {
      product_id: 0xc399,
      name: "USB cable",
      collections: ["interface 2, usage page ff00, usage 0002"],
      bolt: false,
      direct: true,
      open_slots: [0xff],
      slots: ["usage page ff00, usage 0002, index ff: HID++ 4.2"],
    });
    const dupUnknown: ReportDevice = {
      ...unknown,
      vendor_id: 0x046d,
      product_id: 0xb099,
      manufacturer: "Logitech",
      product: "MX Anywhere 4",
      bus: "Bluetooth",
    };

    const list = candidates(status({ receivers: [btReceiver, usbReceiver] }), [dupUnknown, unknown]);
    // Dynamic direct device is deduplicated from `unknown` and labelled Read-only (even when it reports DPI).
    expect(list.map((c) => [c.id, c.state, c.kind])).toEqual([
      ["logitech:b099-255", "Read-only", "mouse"],
      ["logitech:c399-255", "Read-only", "keyboard"],
      ["unknown:1234:abcd", "Not supported yet", "other"],
    ]);

    // Real PID (046d:b099, not wireless_id 40ff) and Bluetooth connection in both machine block and test report.
    const btMeta = reportMeta(list[0], app, { name: "yes" }, {});
    expect(btMeta.usb).toBe("046d:b099");
    expect(btMeta.receiver).toBeNull();
    expect(btMeta.slot).toBeNull();
    expect(btMeta.connection).toBe("bluetooth");

    const usbMeta = reportMeta(list[1], app, { name: "yes" }, {});
    expect(usbMeta.usb).toBe("046d:c399");
    expect(usbMeta.connection).toBe("usb");

    const btForm = new URL(formAddress(list[0], null, "0.18.1", "windows x86_64")).searchParams.get("report")!;
    expect(btForm).toContain("Device: USB ID 046d:b099, on its Bluetooth connection (no receiver), read-only");
    expect(btForm).toContain("HID collections: interface -1, usage page 0001, usage 0002; interface -1, usage page ff43, usage 0202");
    expect(btForm).toContain("Features: 0001 v1, 2201 v2");

    // Read-only dynamic device never offers a save test.
    expect(saveTestOffers(list[0].target)).toEqual({ save: false, replug: false, undo: false });
    expect(saveTestPlan({ candidate: list[0], live: null, mouseLive: null, mouseState: null, readings: [] })).toEqual({
      none: "settings.wizard.save.why.readOnly",
    });
  });
});
