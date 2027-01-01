import { describe, expect, it, vi } from "vitest";

vi.mock("./api", () => ({}));

import type { CorsairInfo, MouseInfo, ReceiverReport, UnopenedMouse } from "./api";
import { controlsLines, corsairTest, deviceTestFormUrl, ledZoneText, receiverTest, testFormUrl, testReport, unopenedTest } from "./testReport";

const cable: MouseInfo = {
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
  report_rates_ms: [1, 2, 4, 8],
  led_zones: [{ index: 0, location: 1, effects: [0, 1, 3], feature: 0x8070, slot: 0 }],
  features: [
    { id: 0x0001, kind: 0, version: 1 },
    { id: 0x8071, kind: 0x40, version: 4 },
  ],
  onboard: {
    memory_model: 1,
    profile_format: 2,
    macro_format: 1,
    profile_count: 5,
    rom_profile_count: 5,
    button_count: 11,
    sector_count: 16,
    sector_size: 256,
    has_gshift: true,
    has_dpi_shift: true,
  },
  writable: true,
  writable_format: true,
  switches_back: true,
  profile_list: "own",
};

const wireless: MouseInfo = {
  ...cable,
  product_id: 0x4093,
  model: "G502 X Lightspeed",
  verified: false,
  writable: false,
  receiver: true,
  link: { receiver_id: 0xc547, slot: 1, wireless_id: 0x4093 },
};

describe("testReport", () => {
  it("describes a mouse on its cable", () => {
    const report = testReport(cable, "0.5.2", "linux x86_64");
    expect(report).toContain("PeriHub 0.5.2 on linux x86_64");
    expect(report).toContain("USB ID: 046d:c08b");
    expect(report).toContain("Connection: USB cable");
    expect(report).toContain("Support: tested");
    expect(report).toContain("Firmware: U1 27.2.1");
    expect(report).toContain("Profiles: 5, buttons: 11");
    expect(report).toContain(
      "Memory: model 1, profile format 2, macro format 1, 16 sectors of 256 bytes, 5 factory profiles",
    );
    expect(report).toContain("Profile list: saved in the mouse");
    expect(report).toContain("DPI: 100-25600, step 50");
    expect(report).toContain("LEDs: zone 0 at 1, effects 0 1 3");
  });

  it("says when the mouse had no profile list of its own", () => {
    const report = testReport({ ...cable, profile_list: "factory" }, "0.6.3", "linux x86_64");
    expect(report).toContain("Profile list: none when connected (factory profiles in use)");
    const damaged = testReport({ ...cable, profile_list: "damaged" }, "0.6.3", "linux x86_64");
    expect(damaged).toContain("Profile list: damaged when connected (checksum does not match)");
  });

  it("gives the receiver, the slot and the wireless id of a mouse behind a receiver", () => {
    const report = testReport(wireless, "0.5.2", "windows x86_64");
    expect(report).toContain("USB ID: 046d:c547");
    expect(report).toContain("Connection: LIGHTSPEED receiver 046d:c547, slot 1, wireless id 4093");
    expect(report).toContain("Support: read-only on this connection");
  });

  it("names the Bluetooth id and the connection of a mouse over Bluetooth (issue #43)", () => {
    const g604: MouseInfo = {
      ...wireless,
      product_id: 0x4085,
      model: "G604",
      receiver: false,
      link: null,
      bluetooth: 0xb024,
      writable: false,
    };
    const report = testReport(g604, "0.9.7", "windows x86_64");
    expect(report).toContain("USB ID: 046d:b024");
    expect(report).toContain("Connection: Bluetooth");
    expect(report).toContain("Support: read-only over Bluetooth");
    // Issue #43: on a tested memory format, saves over Bluetooth are experimental.
    expect(testReport({ ...g604, experimental: true, writable: true }, "0.9.8", "windows x86_64")).toContain(
      "Support: experimental (saves over Bluetooth)",
    );
    // Confirmed by a tester over Bluetooth: the level says so, and saves are still experimental.
    expect(
      testReport({ ...g604, experimental: true, writable: true, bluetooth_confirmed: true }, "0.13.0", "windows x86_64"),
    ).toContain("Support: confirmed by a tester over Bluetooth (saves are still experimental");
    const fields = new URL(testFormUrl(g604, "0.9.7", "windows x86_64")).searchParams;
    expect(fields.get("report")).toContain("USB ID: 046d:b024");
  });

  it("says how far PeriHub goes with the mouse's memory format", () => {
    const support = (mouse: MouseInfo) => testReport(mouse, "0.6.7", "linux x86_64");
    expect(support({ ...cable, verified: false, experimental: true })).toContain(
      "Support: experimental (memory format not tested yet)",
    );
    expect(support({ ...cable, receiver: true, verified: true, experimental: true, writable: true })).toContain(
      "Support: experimental (saves through this receiver)",
    );
    // Memory format 10 on a model a tester saved to with its cable (issue #490).
    expect(support({ ...cable, verified: false, experimental: true, cable_confirmed: true })).toContain(
      "Support: confirmed by a tester with the USB cable",
    );
    // The same model through its receiver, where nobody has confirmed a save: not the cable's confirmation.
    const plusByRadio = { ...cable, receiver: true, verified: false, experimental: true, writable: true, cable_confirmed: true };
    expect(support(plusByRadio)).toContain("Support: experimental (saves through this receiver)");
    expect(support(plusByRadio)).not.toContain("USB cable (saves keep");
    // A model a tester saved to through its receiver: said as confirmed, not experimental.
    expect(support({ ...cable, receiver: true, verified: true, experimental: true, writable: true, receiver_confirmed: true })).toContain(
      "Support: confirmed by a tester through this receiver",
    );
    expect(support({ ...cable, receiver: true, writable: false })).toContain(
      "Support: tested, no saves on this connection",
    );
    expect(support({ ...cable, verified: false, writable: false, writable_format: false })).toContain(
      "Support: read-only (memory format PeriHub cannot write)",
    );
    expect(
      support({
        ...cable,
        model: "G502 X Wireless",
        product_id: 0xc098,
        verified: false,
        writable: false,
        writable_format: false,
        onboard: { ...cable.onboard, profile_format: 10 },
      }),
    ).toContain("Support: read-only (memory format PeriHub cannot write)");
  });

  it("lists fixed DPI values and says when a mouse reports no LEDs or polling rates", () => {
    const report = testReport(
      {
        ...cable,
        dpi: { min: 400, max: 1600, step: 0, list: [400, 800, 1600] },
        led_zones: [],
        report_rates_ms: [],
      },
      "0.5.2",
      "linux x86_64",
    );
    expect(report).toContain("DPI: 400, 800, 1600");
    expect(report).toContain("LEDs: none reported");
    expect(report).toContain("Polling (ms): none reported");
  });

  // Issue #115: the G903 HERO's lights come from 0x8071; the line says so, and which profile slot a zone is in.
  it("names the zones of 0x8071 and a profile slot that is not the zone's number", () => {
    const rgb = { index: 0, location: 1, effects: [0, 1, 3, 10], feature: 0x8071, slot: 0 };
    const report = testReport({ ...cable, led_zones: [rgb, { ...rgb, index: 1, location: 2, slot: 1 }] }, "0.9.8", "windows x86_64");
    expect(report).toContain("LEDs: zone 0 at 1 (8071), effects 0 1 3 10; zone 1 at 2 (8071), effects 0 1 3 10");
    expect(ledZoneText({ ...rgb, slot: 1 })).toBe("zone 0 at 1 (8071), effects 0 1 3 10, profile slot 1");
    expect(ledZoneText({ ...rgb, index: 2, slot: null })).toBe("zone 2 at 1 (8071), effects 0 1 3 10, no profile slot");
  });

  // Issue #159: a G502 Proteus Core has no coloured zone; its 0x1300 lights are listed on a line of their own.
  it("lists the lights without colour of 0x1300, and nothing when the mouse has none", () => {
    const leds = [
      { index: 0, kind: 2, count: 3, modes: 0x03, mode: 0x02 },
      { index: 2, kind: 4, count: 1, modes: 0x80, mode: null },
    ];
    const report = testReport({ ...cable, led_zones: [], sw_leds: leds }, "0.9.9", "linux x86_64");
    expect(report).toContain("LEDs: none reported");
    expect(report).toContain(
      "Lights without colour (0x1300): light 0, type 2 (DPI indicators), 3 LEDs, can show off, on, shows on; " +
        "light 2, type 4 (Logo), 1 LED, can show breathing, shows not read",
    );
    expect(testReport(cable, "0.9.9", "linux x86_64")).not.toContain("Lights without colour");
    expect(testReport({ ...cable, sw_leds: [] }, "0.9.9", "linux x86_64")).not.toContain("Lights without colour");
  });

  // Issue #22: "LEDs: none reported" on a G903 HERO; the feature list shows what it has instead.
  it("lists the mouse's HID++ features, or says they were not read", () => {
    expect(testReport(cable, "0.8.3", "linux x86_64")).toContain("Features: 0001 v1, 8071 v4 (flags 40)");
    expect(testReport({ ...cable, features: [] }, "0.8.3", "linux x86_64")).toContain("Features: not read");
  });
});

// Issues #32 and #33: PRO X 2 style mice report 0x2202 and 0x8061 instead of 0x2201 and 0x8060, and format 7.
describe("a mouse with the extended DPI and polling rate features", () => {
  const pro: MouseInfo = {
    ...wireless,
    model: "PRO X 2 DEX",
    name: "PRO X 2 DEX",
    verified: false,
    writable_format: false,
    link: { receiver_id: 0xc54d, slot: 1, wireless_id: 0x40b8 },
    firmware: [
      { kind: 0, name: "BL2", version: "38.01.0005" },
      { kind: 3, name: "MPM", version: "37.03.0007" },
    ],
    report_rates_ms: [],
    led_zones: [],
    // The feature list of the PRO X 2 DEX in issue #32, hidden features included.
    features: [0x0001, 0x0003, 0x0005, 0x1d4b, 0x0020, 0x1004, 0x2250, 0x2251, 0x2202, 0x8090, 0x80e0, 0x8061, 0x8100]
      .concat([0x8110, 0x1500, 0x1801, 0x1802, 0x1803, 0x1806, 0x1817, 0x1805, 0x1830, 0x1875, 0x1861, 0x1890])
      .concat([0x18a1, 0x1e00, 0x1e02, 0x1e22, 0x1602, 0x1eb0, 0x18b1])
      .map((id) => ({ id, kind: id >= 0x1800 && id < 0x1900 ? 0x70 : 0, version: 0 })),
    onboard: { ...wireless.onboard, profile_format: 7, profile_count: 5, button_count: 16, sector_size: 255 },
    extended: {
      dpi_y: { min: 100, max: 44000, step: 50, list: [] },
      dpi_now: { x: 1200, default_x: 800, y: 1200, default_y: 800, lod: 2 },
      rates_wired_hz: [125, 250, 500, 1000],
      rates_wireless_hz: [125, 250, 500, 1000, 2000, 4000, 8000],
      rate_now_hz: 2000,
      raw: ["rates cable: 00 0f", "rates receiver: 00 7f", "rate in use: index 4"],
      profiles: [1, 2, 3, 4, 5].map(
        (n) =>
          `Profile ${n} "Profile ${n}": DPI 400 800 1600 3200 6400 (level 2 default, 1 shift; lift-off 2 2 2 2 2), polling 2000 Hz wireless / 1000 Hz cable, BHOP 0, timeouts 120 / 900`,
      ),
      errors: [],
    },
    dpi: { min: 100, max: 44000, step: 50, list: [] },
  };

  it("shows the DPI, the polling rates and each profile, for the tester to compare with G HUB", () => {
    const lines = testReport(pro, "0.8.5", "windows x86_64").split("\n");
    expect(lines).toContain("DPI: 100-44000, step 50");
    expect(lines).toContain("DPI Y axis: 100-44000, step 50");
    expect(lines).toContain("DPI now: X 1200 (default 800), Y 1200 (default 800), lift-off distance 2");
    expect(lines).toContain("Polling (Hz): cable 125 250 500 1000; receiver 125 250 500 1000 2000 4000 8000; in use 2000");
    expect(lines).toContain("Polling answers: rates cable: 00 0f; rates receiver: 00 7f; rate in use: index 4");
    expect(lines.filter((l) => /^Profile \d/.test(l))).toHaveLength(5);
    expect(lines).toContain("Memory: model 1, profile format 7, macro format 1, 16 sectors of 255 bytes, 5 factory profiles");
    expect(lines.some((l) => l.startsWith("Polling (ms)"))).toBe(false);
    expect(lines).toContain("Support: read-only (memory format PeriHub cannot write)");
  });

  it("says what could not be read, and leaves the lines out of a mouse that has none", () => {
    const report = testReport({ ...pro, extended: { ...pro.extended!, errors: ["DPI now: HID++ error 2"] } }, "0.8.5", "linux x86_64");
    expect(report).toContain("Could not read: DPI now: HID++ error 2");
    expect(testReport({ ...pro, extended: null, report_rates_ms: [1, 2] }, "0.8.5", "linux x86_64")).toContain("Polling (ms): 1, 2");
    expect(testReport(cable, "0.8.5", "linux x86_64")).not.toContain("Polling (Hz)");
  });

  // GitHub refuses a very long link: the whole form link, with every character of the report
  // escaped, has to stay under about 8 kB.
  it("keeps the test form link short enough", () => {
    const url = testFormUrl(pro, "0.8.5", "windows x86_64");
    expect(url.length).toBeLessThan(5000);
    expect(new URL(url).searchParams.get("report")).toBe(testReport(pro, "0.8.5", "windows x86_64"));
  });
});

describe("a mouse that could not be opened (issue #379)", () => {
  const failed: UnopenedMouse = {
    product_id: 0xc094, model: "G Pro X Superlight", bluetooth: null, link: null,
    error: "the device rejected the command: Logitech internal error (0x05)", step: "reading the profile list",
    request: "0x8100 function 5", transcript: '{\n  "format": "perihub-transcript"\n}\n', message: "",
  };

  it("says where the opening stopped, with the transcript up to there", () => {
    const fields = unopenedTest(failed, "0.17.0", "windows x86_64");
    expect(fields.model).toBe("Logitech G Pro X Superlight");
    expect(fields.report.split("\n")).toEqual([
      "PeriHub 0.17.0 on windows x86_64",
      "Mouse: G Pro X Superlight (not opened)",
      "USB ID: 046d:c094",
      "Connection: USB cable",
      "Not opened: the device rejected the command: Logitech internal error (0x05)",
      "Stopped while: reading the profile list",
      "Request: HID++ 0x8100 function 5",
      "Why: not known",
      "Transcript (every request and answer, for a replay test):",
      "{",
      '  "format": "perihub-transcript"',
      "}",
    ]);
  });

  it("names the receiver and the slot, and says when nothing was recorded", () => {
    const link = { receiver_id: 0xc547, slot: 1, wireless_id: 0x4093 };
    const { report } = unopenedTest({ ...failed, link, request: null, transcript: "" }, "0.17.0", "windows x86_64");
    expect(report).toContain("USB ID: 046d:c547\nConnection: LIGHTSPEED receiver 046d:c547, slot 1, wireless id 4093\n");
    expect(report).toContain("Request: not known\n");
    expect(report).toContain("Transcript: nothing was recorded before it stopped");
  });

  it("lists what a mouse that did open refused to say", () => {
    const read_errors = ["name (HID++ 0x0005 function 0): Logitech internal error (0x05)"];
    const report = testReport({ ...cable, name: "", firmware: [], read_errors }, "0.17.0", "windows x86_64");
    expect(report).toContain("Mouse: G502 HERO (name not read)");
    expect(report).toContain("Firmware: not read");
    expect(report).toContain("Could not read: name (HID++ 0x0005 function 0): Logitech internal error (0x05)");
    expect(testReport(cable, "0.17.0", "windows x86_64")).not.toContain("Could not read");
  });
});

describe("testFormUrl", () => {
  const fields = (url: string) => new URL(url).searchParams;

  it("opens the test report form with the fields filled in", () => {
    const url = testFormUrl(wireless, "0.5.2", "windows x86_64");
    expect(url.startsWith("https://github.com/hex-dump/perihub/issues/new?template=01_test_report.yml&")).toBe(true);
    const query = fields(url);
    // GitHub wants a title before the report can be sent.
    expect(query.get("title")).toBe("G502 X Lightspeed test report");
    expect(query.get("device-type")).toBe("Mouse");
    // The short form has no other boxes: the report holds the model, USB id, connection, version and system.
    expect([...query.keys()]).toEqual(["template", "title", "device-type", "report"]);
    expect(query.get("report")).toBe(testReport(wireless, "0.5.2", "windows x86_64"));
  });

  it("names the cable and Linux in the report", () => {
    const report = fields(testFormUrl(cable, "0.5.2", "linux x86_64")).get("report")!;
    expect(report).toContain("USB cable");
    expect(report).toContain("linux x86_64");
  });

  it("keeps a name with symbols inside its own field", () => {
    const query = fields(testFormUrl({ ...cable, name: 'a&model=b "c"' }, "0.5.2", "linux x86_64"));
    expect(query.get("title")).toBe("G502 HERO test report");
    expect(query.get("report")).toContain('reports itself as "a&model=b "c""');
  });
});

describe("receiverTest", () => {
  const bolt: ReceiverReport = {
    product_id: 0xc548,
    name: "Logi Bolt receiver",
    collections: ["interface 2, usage page ff00, usage 0001", "interface 2, usage page ff00, usage 0002"],
    bolt: true,
    unifying: false,
    direct: false,
    reachable: true,
    denied: false,
    open_slots: [1],
    slots: ["slot 1: HID++ 4.5", "slot 2: HID++ 1.0 error 0x08"],
    unsupported: [
      {
        slot: 1,
        name: "MX Master 3S",
        kind: 3,
        protocol: "4.5",
        wireless_id: null,
        device_info: "02 xx xx xx xx 00 02 12 34 00 00 00 00 00 00 00",
        firmware: ["RBM 12.01.0008"],
        features: [
          { id: 0x0001, kind: 0, version: 1 },
          { id: 0x2201, kind: 0x40, version: 2 },
        ],
        dpi: { min: 200, max: 8000, step: 50, list: [] },
        report_rates_ms: [],
        onboard: null,
        lighting: null,
        led_zones: [],
        battery: null,
        battery_reply: null,
        read_only: false,
        read_errors: [],
      },
    ],
  };

  it("describes the receiver and the device paired with it", () => {
    const fields = receiverTest(bolt, bolt.unsupported[0], "0.6.6", "windows x86_64");
    expect(fields.model).toBe("Logitech MX Master 3S");
    expect(fields.usbId).toBe("046d:c548");
    expect(fields.connection).toBe("Logi Bolt receiver");
    expect(fields.report.split("\n")).toEqual([
      "PeriHub 0.6.6 on windows x86_64",
      "Receiver: Logi Bolt receiver, USB ID 046d:c548",
      "HID collections: interface 2, usage page ff00, usage 0001; interface 2, usage page ff00, usage 0002",
      "PeriHub reaches its paired devices: yes",
      "Slots: slot 1: HID++ 4.5; slot 2: HID++ 1.0 error 0x08",
      "Slot 1: MX Master 3S, HID++ 4.5",
      "Kind: Mouse (3)",
      "Device info (0x0003): 02 xx xx xx xx 00 02 12 34 00 00 00 00 00 00 00",
      "Firmware: RBM 12.01.0008",
      "Features: 0001 v1, 2201 v2 (flags 40)",
      "DPI: 200-8000, step 50",
      "Polling (ms): none reported",
      "Onboard memory: none",
      "Battery: not read",
      "LED zones (0x8070): none",
      "Could not read: nothing",
    ]);
    const query = new URL(deviceTestFormUrl(fields, "0.6.6", "windows x86_64")).searchParams;
    expect(query.get("title")).toBe("Logitech MX Master 3S test report");
  });

  // Issue #40: a keyboard on its own cable, with HID++ in usage page ff43, read-only.
  const proKda: ReceiverReport = {
    ...bolt,
    product_id: 0xc339,
    name: "USB cable",
    collections: [
      "interface 0, usage page 0001, usage 0006",
      "interface 1, usage page 0001, usage 0006",
      "interface 1, usage page 000c, usage 0001",
      "interface 1, usage page ff43, usage 0602",
      "interface 1, usage page ff43, usage 0604",
    ],
    bolt: false,
    slots: ["usage page ff43, usage 0604, index ff: HID++ 4.2"],
    open_slots: [0xff],
    direct: true,
    unsupported: [
      {
        ...bolt.unsupported[0],
        slot: 0xff,
        name: "PRO K/DA",
        kind: 0,
        protocol: "4.2",
        device_info: "02 xx xx xx xx 00 08 c3 39 00 00 00 00 00 00 00",
        firmware: ["KBD 01.02.0015"],
        features: [
          { id: 0x0001, kind: 0, version: 1 },
          { id: 0x8070, kind: 0, version: 4 },
        ],
        dpi: null,
        led_zones: [{ index: 0, location: 1, effects: [0, 1, 3], feature: 0x8070, slot: 0 }],
        read_only: true,
      },
    ],
  };

  it("describes a device on its own USB connection, with what its HID++ collections answered", () => {
    const fields = receiverTest(proKda, proKda.unsupported[0], "0.9.0", "windows x86_64");
    expect(fields.model).toBe("Logitech PRO K/DA");
    expect(fields.usbId).toBe("046d:c339");
    expect(fields.connection).toBe("USB cable");
    const report = fields.report.split("\n");
    expect(report.slice(0, 7)).toEqual([
      "PeriHub 0.9.0 on windows x86_64",
      "Device: USB ID 046d:c339, on its USB cable (no receiver), read-only",
      "HID collections: interface 0, usage page 0001, usage 0006; interface 1, usage page 0001, usage 0006; interface 1, usage page 000c, usage 0001; interface 1, usage page ff43, usage 0602; interface 1, usage page ff43, usage 0604",
      "PeriHub opens its HID++ collection: yes",
      "HID++ answers: usage page ff43, usage 0604, index ff: HID++ 4.2",
      "Open now: yes",
      "Device index ff: PRO K/DA, HID++ 4.2",
    ]);
    expect(report).toContain("Kind: Keyboard (0)");
    expect(report).toContain("Features: 0001 v1, 8070 v4");
    expect(report).toContain("LED zones (0x8070): zone 0 at 1, effects 0 1 3");
    expect(report).not.toContain("Receiver: USB cable, USB ID 046d:c339");
  });

  // Issue #633: 0x0005 on the G610 already starts with "Logitech ".
  it("does not repeat Logitech when 0x0005 already includes the brand prefix", () => {
    const g610 = {
      ...proKda,
      product_id: 0xc338,
      unsupported: [{ ...proKda.unsupported[0], name: "Logitech Gaming Keyboard G610" }],
    };
    const fields = receiverTest(g610, g610.unsupported[0], "0.20.0", "windows x86_64");
    expect(fields.model).toBe("Logitech Gaming Keyboard G610");
    expect(fields.report).toContain("Device index ff: Logitech Gaming Keyboard G610, HID++ 4.2");
  });

  // Issue #212: on Linux the interface is left closed, and its descriptors come from sysfs.
  it("shows the report descriptors of a device's interfaces and says experimental for a driven one", () => {
    const g815 = {
      ...proKda,
      product_id: 0xc33f,
      descriptors: ["interface 1: 0001/0006 (keyboard), 000c/0001, ff43/0602; hex 05010906a101c0"],
    };
    const driven = { ...proKda.unsupported[0], name: "G815", read_only: false };
    const report = receiverTest(g815, driven, "0.10.0", "linux x86_64").report.split("\n");
    expect(report[1]).toBe("Device: USB ID 046d:c33f, on its USB cable (no receiver), experimental");
    expect(report.slice(3, 5)).toEqual([
      "Report descriptors (read from the system, without opening the device):",
      "  interface 1: 0001/0006 (keyboard), 000c/0001, ff43/0602; hex 05010906a101c0",
    ]);
    // Nothing about descriptors when there are none (Windows).
    expect(receiverTest(proKda, proKda.unsupported[0], "0.9.0", "windows x86_64").report).not.toContain("Report descriptors");
  });

  // Issue #181: a keyboard over Bluetooth, with the backlight and Easy-Switch it reports.
  it("gives the backlight and the hosts a keyboard reports, with the raw mode and level", () => {
    const mini = {
      ...proKda,
      product_id: 0xb369,
      name: "Bluetooth connection",
      slots: ["usage page ff43, usage 0202, index ff: HID++ 4.5"],
    };
    const device = {
      ...proKda.unsupported[0],
      name: "MX Keys Mini",
      protocol: "4.5",
      easy_switch: { hosts: 3, current: 1 },
      backlight: {
        enabled: true, automatic: true, temporary: true, permanent: true,
        mode: 3, level: 2, levels: 7, hands_out_s: 10, hands_in_s: 10, powered_s: 30,
      },
    };
    const report = receiverTest(mini, device, "0.9.9", "windows x86_64").report.split("\n");
    expect(report[1]).toBe("Device: USB ID 046d:b369, on its Bluetooth connection (no receiver), read-only");
    expect(report).toContain("Easy-Switch (0x1814): 3 hosts, connected to host 2");
    expect(report).toContain(
      "Backlight (0x1982): on, mode 3, level 2 of 7, modes offered: automatic, temporary, permanent, delays 10/10/30 s",
    );
  });

  it("says what a device on its own USB connection answered when it could not be read", () => {
    const why = "no HID++ answer yet";
    const placeholder = { ...proKda.unsupported[0], protocol: "not read", features: [], led_zones: [], read_errors: [why] };
    const silent = { ...proKda, open_slots: [], slots: ["usage page ff43, usage 0604, index ff: the device did not respond in time"] };
    const report = receiverTest(silent, placeholder, "0.9.0", "windows x86_64").report;
    expect(report).toContain("HID++ answers: usage page ff43, usage 0604, index ff: the device did not respond in time");
    expect(report).toContain("Open now: no");
    expect(report).toContain(`Could not read: ${why}`);
  });

  it("names the extended DPI and polling rate features of a device that PeriHub does not support yet", () => {
    const device = { ...bolt.unsupported[0], dpi: null, dpi_extended: { min: 100, max: 25600, step: 50, list: [] }, report_rates_hz: [125, 8000] };
    const report = receiverTest(bolt, device, "0.8.5", "linux x86_64").report.split("\n");
    expect(report).toContain("DPI: 100-25600, step 50 (0x2202)");
    expect(report).toContain("Polling (Hz, 0x8061): 125 8000");
    expect(report.indexOf("Polling (Hz, 0x8061): 125 8000")).toBe(report.indexOf("Onboard memory: none") - 1);
  });

  it("still describes a receiver PeriHub cannot reach", () => {
    const fields = receiverTest(
      { ...bolt, collections: [], reachable: false, slots: [], unsupported: [] },
      null,
      "0.6.6",
      "linux x86_64",
    );
    expect(fields.model).toBe("Logi Bolt receiver");
    expect(fields.report).toContain("HID collections: none");
    expect(fields.report).toContain("PeriHub reaches its paired devices: no");
    expect(fields.report).toContain("Slots: not asked");
    expect(fields.report).toContain("Paired device: none answered");
  });

  // Issue #379: slot 1 answered HID++ 4.2 and the report said that none did.
  it("does not say that none answered when a slot did", () => {
    const line = (receiver: Partial<ReceiverReport>) =>
      receiverTest({ ...bolt, unsupported: [], ...receiver }, null, "0.17.0", "windows x86_64").report.split("\n").at(-1);
    const slots = ["slot 1: HID++ 4.2", "slot 2: no answer"];
    expect(line({ slots })).toBe("Paired device: slot 1 answered (not described in this report)");
    expect(line({ slots, unopened: ["slot 1: G Pro X Superlight: it stopped"] })).toBe(
      "Paired device: answered and not opened: slot 1: G Pro X Superlight: it stopped",
    );
    expect(line({ slots: ["slot 1: no answer"], unopened: [] })).toBe("Paired device: none answered");
  });

  it("adds the DPI now and the DPI PeriHub sets, for a device that is open", () => {
    const live = { battery: null, dpi: 1600, saved_dpi: 1600, lighting: null, host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };
    const report = receiverTest(bolt, bolt.unsupported[0], "0.6.7", "linux x86_64", live).report;
    expect(report).toContain("Battery now: not read");
    expect(report).toContain("DPI now: 1600");
    expect(report).toContain("DPI set by PeriHub at every connection: 1600");
    expect(receiverTest(bolt, bolt.unsupported[0], "0.6.7", "linux x86_64").report).not.toContain("DPI now");
  });

  it("adds a keyboard's lighting, with every reply as it came, and stays short enough for the form", () => {
    const lighting = {
      brightness: { min: 0, max: 100, steps: 5, on_off: true },
      effects: {
        zones: [
          {
            index: 0,
            location: 1,
            effects: [
              { index: 0, id: 0, caps: 0, period_ms: 0 },
              { index: 1, id: 1, caps: 1, period_ms: 0 },
              { index: 2, id: 0x15, caps: 4, period_ms: 10000 },
            ],
          },
        ],
        startup: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
        shutdown: null,
        idle_s: 60,
        sleep_s: 300,
      },
      keys: [4, 5, 6, 7],
      layout: 1,
      raw: ["8071 0 (ff ff 00): ff ff 01 00 00 00 01", "8040 0: 00 64 05 04"],
      errors: ["8071 function 3 (00 00 40): HID++ error 0x02"],
    };
    const keyboard = { ...bolt.unsupported[0], name: "G915 X LS", kind: 0, dpi: null, lighting };
    const live = { battery: null, dpi: null, saved_dpi: null, lighting: { brightness: 50, on: true, control: 0 }, host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };
    const report = receiverTest(bolt, keyboard, "0.8.5", "windows x86_64", live).report.split("\n");
    expect(report).toContain("Brightness: 0-100, 5 levels, can be turned off");
    expect(report).toContain(
      "Lighting zones: Keys (location 1): Off, Fixed colour, Colour cycle",
    );
    expect(report).toContain("Startup and shutdown: startup on (#ff0081 #80aaff), shutdown not read");
    expect(report).toContain("Lights dim after: 60 s, off 300 s later");
    expect(report).toContain("Per-key lighting: 4 keys (4-7)");
    expect(report).toContain("Layout (0x4540): 1");
    expect(report).toContain("Lighting replies: 8071 0 (ff ff 00): ff ff 01 00 00 00 01 | 8040 0: 00 64 05 04");
    expect(report).toContain("Lighting now: brightness 50, on, driven by the device (0)");
    expect(report).toContain("Could not read: 8071 function 3 (00 00 40): HID++ error 0x02");

    // A full-size keyboard: 2 zones of 16 effects, 110 keys and every reply. The form's address stays
    // well under the 8000 characters browsers and GitHub take.
    const zone = (index: number) => ({
      index,
      location: index + 1,
      effects: Array.from({ length: 16 }, (_, i) => ({ index: i, id: i, caps: 0x8005, period_ms: 5000 })),
    });
    const raw = Array.from({ length: 40 }, (_, i) => `8071 0 (00 ${i.toString(16).padStart(2, "0")} 00): 00 01 00 0a 80 05 13 88`);
    const big = { ...lighting, effects: { ...lighting.effects, zones: [zone(0), zone(1)] }, keys: Array.from({ length: 110 }, (_, i) => i + 1), raw };
    // The G915 X LS of issue #30: its 34 features, firmware and device info.
    const g915 = {
      ...keyboard,
      device_info: "05 xx xx xx xx 00 0e b3 8a 40 b5 c3 56 00 01 00",
      firmware: ["BL1 84.00.0012", " 00.00.0123", "MPK 26.00.0012"],
      features: [
        { id: 0x0001, kind: 0x0, version: 2 },
        { id: 0x0003, kind: 0x0, version: 6 },
        { id: 0x0005, kind: 0x0, version: 5 },
        { id: 0x1d4b, kind: 0x0, version: 0 },
        { id: 0x0020, kind: 0x0, version: 0 },
        { id: 0x0007, kind: 0x0, version: 0 },
        { id: 0x0011, kind: 0x0, version: 0 },
        { id: 0x1004, kind: 0x0, version: 5 },
        { id: 0x8071, kind: 0x0, version: 4 },
        { id: 0x8081, kind: 0x0, version: 0 },
        { id: 0x1b10, kind: 0x0, version: 0 },
        { id: 0x4523, kind: 0x0, version: 1 },
        { id: 0x4540, kind: 0x0, version: 1 },
        { id: 0x8040, kind: 0x0, version: 0 },
        { id: 0x8101, kind: 0x0, version: 0 },
        { id: 0x1b05, kind: 0x0, version: 1 },
        { id: 0x8051, kind: 0x0, version: 0 },
        { id: 0x00d0, kind: 0x0, version: 3 },
        { id: 0x1802, kind: 0x70, version: 0 },
        { id: 0x1803, kind: 0x70, version: 0 },
        { id: 0x1807, kind: 0x70, version: 3 },
        { id: 0x1817, kind: 0x70, version: 0 },
        { id: 0x1805, kind: 0x60, version: 0 },
        { id: 0x1830, kind: 0x70, version: 0 },
        { id: 0x1890, kind: 0x68, version: 9 },
        { id: 0x1891, kind: 0x68, version: 9 },
        { id: 0x18a1, kind: 0x70, version: 0 },
        { id: 0x1e00, kind: 0x40, version: 0 },
        { id: 0x1e02, kind: 0x60, version: 0 },
        { id: 0x1602, kind: 0x0, version: 0 },
        { id: 0x1eb0, kind: 0x70, version: 0 },
        { id: 0x1861, kind: 0x70, version: 1 },
        { id: 0x18b0, kind: 0x70, version: 1 },
        { id: 0x1801, kind: 0x70, version: 0 },
      ],
      lighting: big,
    };
    const fields = receiverTest(bolt, g915, "0.8.5", "windows x86_64", live);
    expect(deviceTestFormUrl(fields, "0.8.5", "windows x86_64").length).toBeLessThan(7000);
  });

  it("tells how host mode went and what PeriHub shows, within the form's address", () => {
    const keyboard = { ...bolt.unsupported[0], name: "G915 X LS", kind: 0, dpi: null };
    const keys = Array.from({ length: 126 }, (_, i) => [i + 1, i < 26 ? "#0000ff" : "#ff0000"] as [number, string]);
    const look = {
      zones: [
        { zone: 0, effect: 1, color: "#ff0000", period_ms: null, direction: null },
        { zone: 1, effect: 0x16, color: null, period_ms: 2976, direction: 6 },
      ],
      keys,
    };
    const host = { look, power: "dimmed" as const, idle_events: 2, active_events: 1, retaken: 0, shown: 3, resets: 1 };
    const host_log = {
      taken: 3,
      on_connect: 1,
      given_back: 2,
      last_reason: "asked",
      timeouts: 4,
      idle_events: 5,
      active_events: 4,
      retaken: 0,
      shown: 9,
      resets: 1,
    };
    const live = { battery: null, dpi: null, saved_dpi: null, lighting: null, host, gave_back: null, saved_look: look, host_log, drive_at_start: true, waiting: null };
    const fields = receiverTest(bolt, keyboard, "0.8.5", "windows x86_64", live);
    const report = fields.report.split("\n");
    expect(report).toContain("Lights driven by PeriHub: dimmed");
    expect(report).toContain("PeriHub drives the lights at every start");
    expect(report).toContain(
      "Host mode this session: taken 3 (1 on reconnection), given back 2 (last: asked), timeouts 4, idle notices 5, in-use notices 4, taken again 0, looks shown 9, wave resets 1",
    );
    expect(report).toContain(
      "PeriHub shows: zone 0 effect 0x01 #ff0000; zone 1 effect 0x16 2976 ms direction 6; 126 keys in 2 colours",
    );
    expect(deviceTestFormUrl(fields, "0.8.5", "windows x86_64").length).toBeLessThan(7000);

    const back = { ...live, host: null, gave_back: "Logitech G HUB started" };
    const backReport = receiverTest(bolt, keyboard, "0.8.5", "windows x86_64", back).report;
    expect(backReport).toContain("PeriHub gave the lights back: Logitech G HUB started");
    const waiting = { ...back, waiting: "quit Logitech G HUB first" };
    expect(receiverTest(bolt, keyboard, "0.8.5", "windows x86_64", waiting).report).toContain(
      "PeriHub drives the lights at every start; not now: quit Logitech G HUB first",
    );
    expect(backReport).toContain("Last look PeriHub showed: zone 0 effect 0x01 #ff0000;");

    // Host mode (3) is PeriHub's while it drives the lights, another program's otherwise (issue #30).
    const hostMode = { brightness: 50, on: true, control: 3 };
    expect(receiverTest(bolt, keyboard, "0.8.5", "windows x86_64", { ...live, lighting: hostMode }).report).toContain(
      "Lighting now: brightness 50, on, driven by PeriHub (3)",
    );
    expect(receiverTest(bolt, keyboard, "0.8.5", "windows x86_64", { ...back, lighting: hostMode }).report).toContain(
      "Lighting now: brightness 50, on, driven by a program (3)",
    );
  });

  it("reports updated light memory separately from connect-time replies (#575)", () => {
    const lighting = {
      brightness: null,
      effects: {
        zones: [{ index: 0, location: 1, effects: [{ index: 0, id: 1, caps: 1, period_ms: 0 }] }],
        startup: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
        shutdown: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
        idle_s: 65535,
        sleep_s: 65535,
      },
      keys: [],
      layout: 4,
      raw: ["8071 7 (00): 00 00 00 ff ff ff ff"],
      errors: [],
    };
    const keyboard = { ...bolt.unsupported[0], name: "G515 TKL", kind: 0, dpi: null, lighting };
    const baseLive = { battery: null, dpi: null, saved_dpi: null, lighting: null, host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };

    const same = {
      ...baseLive,
      light_memory: {
        current: {
          startup: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
          shutdown: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
          idle_s: 65535,
          sleep_s: 65535,
        },
        pending_undo: false,
      },
    };
    expect(receiverTest(bolt, keyboard, "0.20.0", "windows x86_64", same).report).not.toContain("Light memory now:");

    const updated = {
      ...baseLive,
      light_memory: {
        current: {
          startup: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
          shutdown: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
          idle_s: 30,
          sleep_s: 30,
        },
        pending_undo: false,
      },
    };
    const updatedReport = receiverTest(bolt, keyboard, "0.20.0", "windows x86_64", updated).report.split("\n");
    expect(updatedReport).toContain("Lights dim after: 65535 s, off 65535 s later");
    expect(updatedReport).toContain("Lighting replies: 8071 7 (00): 00 00 00 ff ff ff ff");
    expect(updatedReport).toContain(
      "Light memory now: startup on (#ff0081 #80aaff), shutdown on (#ff0081 #80aaff), dim after 30 s, off 30 s later",
    );

    const pending = { ...updated, light_memory: { ...updated.light_memory, pending_undo: true } };
    expect(receiverTest(bolt, keyboard, "0.20.0", "windows x86_64", pending).report.split("\n")).toContain(
      "Light memory now: startup on (#ff0081 #80aaff), shutdown on (#ff0081 #80aaff), dim after 30 s, off 30 s later (not kept yet)",
    );

    const onlyIdle = {
      ...baseLive,
      light_memory: { current: { idle_s: 30 }, pending_undo: false },
    };
    expect(receiverTest(bolt, keyboard, "0.20.0", "windows x86_64", onlyIdle).report.split("\n")).toContain(
      "Light memory now: dim after 30 s",
    );
  });

  it("says when the system refused to open a Unifying receiver", () => {
    const unifying = { ...bolt, product_id: 0xc52b, name: "Unifying receiver", bolt: false, unifying: true };
    const fields = receiverTest({ ...unifying, denied: true, unsupported: [] }, null, "0.6.7", "linux x86_64");
    expect(fields.usbId).toBe("046d:c52b");
    expect(fields.report).toContain("PeriHub reaches its paired devices: no (the system refused to open it)");
  });
});

// docs/replay.md: HID++ and Corsair test reports end with the transcript of the reading, as the
// reports of the other brands do, when the core gives one.
describe("the transcript at the end of a test report", () => {
  const transcript = '{\n  "format": "perihub-transcript",\n  "version": 1,\n  "events": [\n    {"op":"write","data":"11 01 00 1b"}\n  ]\n}\n';
  const heading = "Transcript (every request and answer, for a replay test):";

  it("ends a mouse report, and stays out when an older core gives none", () => {
    const lines = testReport({ ...cable, transcript }, "0.9.3", "linux x86_64").split("\n");
    expect(lines.slice(-8, -6)).toEqual([heading, "{"]);
    expect(lines.at(-1)).toBe("}");
    expect(testReport(cable, "0.9.3", "linux x86_64")).not.toContain(heading);
  });

  it("ends the report of a device behind a receiver and of a Corsair device", () => {
    const bolt: ReceiverReport = {
      product_id: 0xc548,
      name: "Logi Bolt receiver",
      collections: [],
      bolt: true,
      unifying: false,
      reachable: true,
      denied: false,
      direct: false,
      open_slots: [1],
      slots: [],
      unsupported: [],
    };
    const device = {
      slot: 1,
      name: "MX Master 3S",
      kind: 3,
      protocol: "4.5",
      wireless_id: null,
      device_info: null,
      firmware: [],
      features: [],
      dpi: null,
      report_rates_ms: [],
      lighting: null,
      onboard: null,
      led_zones: [],
      battery: null,
      battery_reply: null,
      read_only: false,
      read_errors: [],
      transcript,
    };
    expect(receiverTest(bolt, device, "0.9.3", "linux x86_64").report).toContain(`${heading}\n{\n  "format"`);
    expect(receiverTest(bolt, { ...device, transcript: undefined }, "0.9.3", "linux x86_64").report).not.toContain(heading);
    const katar: CorsairInfo = {
      product_id: 0x1b93,
      model: "KATAR PRO",
      kind: "mouse",
      tested: false,
      receiver: null,
      leds: 1,
      firmware: "5.2.65",
      mode: 1,
      polling_hz: 1000,
      dpi: 800,
      read_errors: [],
      lighting: null,
      transcript,
    };
    const report = corsairTest(katar, "0.9.3", "linux x86_64").report;
    expect(report.endsWith(`Experimental lighting: off\n${heading}\n${transcript.trimEnd()}`)).toBe(true);
  });
});

describe("controlsLines (issue #179)", () => {
  it("reports wheel and button settings, app-only diversion and replies without naming private apps", () => {
    const lines = controlsLines(
      {
        smartshift: { free_spin: false, threshold: 10, default_threshold: 10 },
        hires_wheel: { multiplier: 15, has_invert: true, has_ratchet_switch: true, high_resolution: false, inverted: true, diverted: false, ratchet: true },
        thumbwheel: { diverted: true, inverted: false },
        controls: [
          { cid: 0x50, task: 0x38, flags: 0x01, position: 0, group: 0, group_mask: 0, mapped_to: 0x50, reporting: 0, targets: [] },
          { cid: 0x53, task: 0x3c, flags: 0x31, position: 0, group: 3, group_mask: 4, mapped_to: 0x56, reporting: 0, targets: [0x53, 0x56] },
          { cid: 0xc3, task: 0xa9, flags: 0x31, position: 0, group: 4, group_mask: 4, mapped_to: 0xc3, reporting: 1, targets: [0xc3, 0x56] },
        ],
        replies: ["2110 function 0: 02 0a 0a"],
        read_errors: [],
      },
      { smartshift: { free_spin: false, threshold: 255 }, high_resolution: null, wheel_inverted: true, thumb_inverted: null, remaps: [{ control: 0x53, to: 0x56 }], actions: [{control: 0xc3, gesture: "up", app: "private-app", action: {type: "nothing"}}] },
    );
    expect(lines).toEqual([
      "Wheel (0x2110): ratchet, free spin past 10 (default threshold 10)",
      "Wheel (0x2121): high resolution off, inverted, 15 steps per notch, ratchet switch ratcheted",
      "Thumb wheel (0x2150): not inverted, diverted to a program",
      "Buttons (0x1b04): Left click (0050), fixed; Back (0053) does Forward (0056); Gesture button (00c3), diverted to a program",
      "Wheels and buttons set by PeriHub at every connection: wheel ratchet, always, wheel inverted, 1 software button rule (1 gesture, 1 app-specific, 0 thumb wheel), Back (0053) does Forward (0056)",
      "Software buttons: taken while PeriHub runs; one with actions for given apps only is taken while one of them is in focus, and keeps its own action elsewhere.",
      "Wheel and button replies: 2110 function 0: 02 0a 0a",
    ]);
  });

  it("reports the backlight PeriHub can change and what it was", () => {
    const nothing = { smartshift: null, hires_wheel: null, thumbwheel: null, controls: [], read_errors: [], replies: [] };
    const wanted = { smartshift: null, high_resolution: null, wheel_inverted: null, thumb_inverted: null, remaps: [] };
    expect(controlsLines({ ...nothing, backlight: { on: true, level: 6, levels: 8 } }, { ...wanted, backlight_original: { on: false, level: 0 } }))
      .toContain("Backlight now (0x1982): on, level 6 of 8; before PeriHub changed it: off, level 0");
    expect(controlsLines({ ...nothing, backlight: { on: false, level: 0, levels: 8 } })).toContain("Backlight now (0x1982): off, level 0 of 8");
  });

  it("reports the older scrolling switch, the Fn keys and what PeriHub changed of them", () => {
    const nothing = { smartshift: null, hires_wheel: null, thumbwheel: null, controls: [], read_errors: [] };
    const wanted = { smartshift: null, high_resolution: null, wheel_inverted: null, thumb_inverted: null, remaps: [] };
    expect(controlsLines(
      { ...nothing, fn_swap: { media_first: false, feature: 0x40a3, host: 1 }, replies: ["40a3 function 0 (01): 01 00 01 01"], read_errors: ["buttons (0x1b04): 41 controls"] },
      { ...wanted, fn_original: true },
    )).toEqual([
      "F1-F12 (0x40a3, for computer 2): standard F keys first; before PeriHub changed it: media actions first",
      "Wheels and buttons set by PeriHub at every connection: none",
      "Wheels, buttons and F keys not read: buttons (0x1b04): 41 controls",
      "Wheel and button replies: 40a3 function 0 (01): 01 00 01 01",
    ]);
    expect(controlsLines(
      { ...nothing, hires_scrolling: true, fn_swap: { media_first: true, feature: 0x40a2, host: null }, replies: [] },
      { ...wanted, hires_scrolling: true, fn_media_first: true },
    )).toEqual([
      "High-resolution scrolling (0x2120): on",
      "F1-F12 (0x40a2): media actions first",
      "Wheels and buttons set by PeriHub at every connection: high-resolution scrolling on, F1-F12 media actions first",
    ]);
  });
});
