import { describe, expect, it } from "vitest";
import type { ReportDevice } from "./api";
import { appFacts, machineReport, machineReportBlock, osName, splitMachineReport, splitVersion, type MachineReport } from "./machineReport";
import { deviceDetails, deviceRequestLink, deviceRequestUrl, requestBlock, SHORTENED } from "./testReport";

const parse = (text: string): MachineReport => {
  const m = /<!-- perihub:report\n(.+)\n-->/.exec(text);
  expect(m, "the block").not.toBeNull();
  return JSON.parse(m![1]);
};

const mouse: ReportDevice = {
  vendor_id: 0x046d, product_id: 0xc077, manufacturer: "Logitech", product: "USB Optical Mouse", bus: "USB",
  collections: [{ interface: 0, usage_page: 1, usage: 2 }], release: 0x7200, usb_interfaces: null,
  descriptors: [{ interface: 0, hex: "05010902a101c0", collections: [{ usage_page: 1, usage: 2, reports: [] }] }],
  feature_reports: null,
};
const audio: ReportDevice = {
  vendor_id: 0x1b80, product_id: 0xb50c, manufacturer: null, product: "GAMDIAS USB Audio Device", bus: "USB",
  collections: [{ interface: 3, usage_page: 0x0c, usage: 1 }], release: 0x0100, usb_interfaces: null, descriptors: [], feature_reports: null,
};

describe("the machine-readable block", () => {
  it("is one line of JSON between two comment marks, with what every report has", () => {
    const block = requestBlock(mouse, "0.12.0", "windows x86_64");
    expect(block.split("\n")).toHaveLength(3);
    expect(parse(block)).toEqual({
      v: 1, form: "request", usb: "046d:c077", receiver: null, slot: null, kind: "mouse", brand: "Logitech",
      name: "Logitech USB Optical Mouse", connection: "usb", version: "0.12.0", build: null, os: "Windows", answers: {},
      checks: { input_device: "passed", settings_channel: "failed" },
    });
  });

  it("says that the user named a program, which one, and the version of a test build apart from its branch", () => {
    const report = parse(requestBlock(mouse, "0.12.0 (test build test/x@abc1234)", "linux x86_64", "Logitech G HUB"));
    expect(report.version).toBe("0.12.0");
    expect(report.build).toBe("test/x@abc1234");
    expect(report.os).toBe("Linux");
    expect(report.answers).toEqual({ software_changes_settings: "yes" });
    expect(report.software).toBe("Logitech G HUB");
    expect(parse(requestBlock(mouse, "0.12.0", "linux x86_64"))).not.toHaveProperty("software");
  });

  it("records what the app checked before the request was offered", () => {
    expect(parse(requestBlock(audio, "0.12.0", "linux x86_64")).checks).toEqual({ input_device: "failed", settings_channel: "failed" });
    const vendor = { ...mouse, collections: [...mouse.collections, { interface: 1, usage_page: 0xff00, usage: 1 }] };
    expect(parse(requestBlock(vendor, "0.12.0", "linux x86_64")).checks).toEqual({ input_device: "passed", settings_channel: "passed" });
  });

  it("is the last lines of the details, and of the link when the details fit in it", () => {
    const details = deviceDetails(mouse, "0.12.0", "windows x86_64", true, null, true, requestBlock(mouse, "0.12.0", "windows x86_64"));
    expect(details.endsWith("\n-->")).toBe(true);
    const url = new URL(deviceRequestUrl(mouse, "0.12.0", "windows x86_64"));
    expect(parse(url.searchParams.get("details")!).usb).toBe("046d:c077");
  });

  it("stays in a shortened link, just before the note that stays the last line", () => {
    const recording = Array.from({ length: 400 }, (_, i) => "   +0." + String(i).padStart(3, "0") + " → SET_REPORT if1 11ff0c3a0001ff00").join("\n");
    const { url, shortened } = deviceRequestLink(mouse, "0.12.0", "windows x86_64", recording);
    expect(shortened).toBe(true);
    const details = new URL(url).searchParams.get("details")!;
    expect(details.endsWith("\n-->\n" + SHORTENED)).toBe(true);
    expect(parse(details).usb).toBe("046d:c077");
  });

  it("takes the program a user named into the form's last box and into the block", () => {
    const url = new URL(deviceRequestUrl(mouse, "0.12.0", "windows x86_64", null, "Logitech G HUB"));
    // The short form has no box of its own for it: GitHub would drop a field it does not have.
    expect(url.searchParams.has("software")).toBe(false);
    expect(url.searchParams.get("features")).toBe("Official software: Logitech G HUB");
    expect(parse(url.searchParams.get("details")!)).toMatchObject({ answers: { software_changes_settings: "yes" }, software: "Logitech G HUB" });
    expect(new URL(deviceRequestUrl(mouse, "0.12.0", "windows x86_64")).searchParams.has("features")).toBe(false);
  });

  it("uses an exact model name in title and model field while keeping the USB name in details and block", () => {
    const url = new URL(deviceRequestUrl(mouse, "0.12.0", "windows x86_64", null, "Custom App", "Acme Pro Mouse"));
    expect(url.searchParams.get("title")).toBe("Device request: Acme Pro Mouse");
    expect(url.searchParams.get("model")).toBe("Acme Pro Mouse");
    expect(url.searchParams.get("features")).toBe("Official software: Custom App");
    const details = url.searchParams.get("details")!;
    expect(details).toContain("Device: Logitech USB Optical Mouse");
    expect(parse(details)).toMatchObject({ name: "Logitech USB Optical Mouse", software: "Custom App" });
  });

  it("cannot be closed early by a name: <, > and & are escaped, and read back as they were", () => {
    const odd = { ...mouse, product: "Mouse --> <b>&</b>" };
    const block = requestBlock(odd, "0.12.0", "linux x86_64");
    expect(block.split("\n")[1]).not.toMatch(/[<>&]/);
    expect(parse(block).name).toBe("Logitech Mouse --> <b>&</b>");
    expect(machineReportBlock({ ...parse(block), name: "a-->b" })).not.toContain("a-->b");
  });
});

describe("one builder for every block", () => {
  it("writes a test report's block the same way, with its save test's family", () => {
    const device = { usb: "0b05:195c", receiver: null, slot: null, kind: "mouse", brand: "ASUS", name: "ASUS ROG Keris", connection: "usb" } as const;
    const report = machineReport("test", device, appFacts("0.12.0", "linux x86_64"), { dpi: "yes" }, { restored: "passed" }, { family: "peripheral" });
    expect(report).toEqual({
      v: 1, form: "test", ...device, version: "0.12.0", build: null, os: "Linux", answers: { dpi: "yes" }, checks: { restored: "passed" },
      family: "peripheral",
    });
    expect(parse(machineReportBlock(report))).toEqual(report);
  });

  it("is read back out of a text, which keeps the lines around it", () => {
    const block = requestBlock(mouse, "0.12.0", "linux x86_64");
    expect(splitMachineReport("details\n" + block + "\n" + SHORTENED)).toEqual({ text: "details\n" + SHORTENED, block });
    expect(splitMachineReport("report\n\n" + block)).toEqual({ text: "report", block });
    expect(splitMachineReport("no block")).toEqual({ text: "no block", block: "" });
  });
});

describe("splitVersion and osName", () => {
  it("take the version apart from its test build, and name the system", () => {
    expect(splitVersion("0.9.5")).toEqual({ version: "0.9.5", build: null });
    expect(splitVersion("0.9.5 (test build test/x@abc1234)")).toEqual({ version: "0.9.5", build: "test/x@abc1234" });
    expect(osName("windows x86_64")).toBe("Windows");
    expect(osName("Windows 11 x86_64")).toBe("Windows");
    expect(osName("linux x86_64")).toBe("Linux");
    expect(osName("unknown system")).toBe("Other");
  });
});
