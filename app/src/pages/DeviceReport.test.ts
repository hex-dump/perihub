import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  devicesForReport: vi.fn(),
  appSettings: vi.fn(),
  usbRecordInfo: vi.fn(),
  openTestForm: vi.fn(),
  saveReportFile: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.12.0" }));

import type { ReportDevice } from "../lib/api";
import DeviceReport from "./DeviceReport.svelte";

const device = (part: Partial<ReportDevice>): ReportDevice => ({
  vendor_id: 0x1234, product_id: 0x0001, manufacturer: null, product: "Device", bus: "USB", collections: [],
  release: null, usb_interfaces: null, descriptors: [], feature_reports: null, ...part,
});
/** Issue #260: a sound card, which has a volume-control collection. */
const audio = device({
  vendor_id: 0x1b80, product_id: 0xb50c, product: "GAMDIAS USB Audio Device", collections: [{ interface: 3, usage_page: 0x0c, usage: 1 }],
});
/** Issue #95: a plain mouse. */
const plain = device({
  vendor_id: 0x046d, product_id: 0xc077, manufacturer: "Logitech", product: "Logitech USB Optical Mouse",
  collections: [{ interface: 0, usage_page: 1, usage: 2 }],
});
/** Issue #175: a mouse with vendor collections. */
const vendor = device({
  vendor_id: 0x3837, product_id: 0x100b, product: "RealTek MCHOSE A7 V2 Ultra+",
  collections: [{ interface: 0, usage_page: 1, usage: 2 }, { interface: 2, usage_page: 0xff01, usage: 1 }],
});
const headset = device({ product_id: 0x0aaa, product: "Logitech PRO X", collections: [{ interface: 3, usage_page: 0x0b, usage: 5 }] });

const settle = () => new Promise((r) => setTimeout(r, 0));
const clipboard = { writeText: vi.fn().mockResolvedValue(undefined) };

beforeEach(() => {
  vi.clearAllMocks();
  Object.defineProperty(navigator, "clipboard", { value: clipboard, configurable: true });
  api.appSettings.mockResolvedValue({ system: "windows x86_64", build: null });
  api.usbRecordInfo.mockRejectedValue(new Error("no recorder"));
  api.openTestForm.mockResolvedValue(undefined);
});
afterEach(cleanup);

async function show(devices: ReportDevice[]) {
  api.devicesForReport.mockResolvedValue(devices);
  render(DeviceReport, { props: { alone: true, shown: [] } });
  await settle();
  await settle();
}
const requestButtons = () => screen.queryAllByRole("button", { name: "Request support" });

describe("Send a report, with the request filter", () => {
  it("turns away a sound card with the reason, and offers no request for it", async () => {
    await show([audio]);
    expect(screen.getByText("GAMDIAS USB Audio Device")).toBeTruthy();
    expect(document.body.textContent).toContain("PeriHub supports mice, keyboards and their receivers.");
    expect(requestButtons()).toHaveLength(0);
    // The empty request (for a device that is not listed) is not for the card: it stays as it was.
    expect(screen.getByRole("button", { name: "Open an empty request" })).toBeTruthy();
  });

  it("does not list a headset at all", async () => {
    await show([headset, vendor]);
    expect(screen.queryByText("Logitech PRO X")).toBeNull();
    expect(requestButtons()).toHaveLength(1);
  });

  it("offers the request as ever for a device with a vendor collection", async () => {
    await show([vendor]);
    expect(requestButtons()).toHaveLength(1);
    expect(document.body.textContent).not.toContain("no settings channel");
  });

  it("says a plain mouse has nothing to configure, and keeps the request behind a small link", async () => {
    await show([plain]);
    expect(document.body.textContent).toContain(
      "This device has no settings channel PeriHub can talk to: it works as a standard mouse or keyboard and has nothing to configure.",
    );
    expect(requestButtons()).toHaveLength(0);
    expect(screen.getByRole("button", { name: "I'm sure its software changes settings" })).toBeTruthy();
    expect(api.openTestForm).not.toHaveBeenCalled();
  });

  it("opens the request of a plain mouse once the user names the program, with it in the form", async () => {
    await show([plain]);
    await fireEvent.click(screen.getByRole("button", { name: "I'm sure its software changes settings" }));
    const allow = screen.getByRole("button", { name: "Allow the request" }) as HTMLButtonElement;
    // Nothing is asked for until a program is named.
    expect(allow.disabled).toBe(true);
    await fireEvent.input(screen.getByRole("textbox", { name: /Which program/ }), { target: { value: "  Logitech G HUB " } });
    expect(allow.disabled).toBe(false);
    await fireEvent.click(allow);
    expect(document.body.textContent).toContain("The request will say that Logitech G HUB changes its settings.");
    expect(requestButtons()).toHaveLength(1);
    await fireEvent.click(requestButtons()[0]);
    await settle();
    expect(api.openTestForm).toHaveBeenCalledTimes(1);
    const url = new URL(api.openTestForm.mock.calls[0][0]);
    expect(url.searchParams.get("template")).toBe("device_request.yml");
    expect(url.searchParams.get("usb-id")).toBe("046d:c077");
    expect(url.searchParams.get("software")).toBe("Logitech G HUB");
    const block = /<!-- perihub:report\n(.+)\n-->/.exec(url.searchParams.get("details")!);
    expect(JSON.parse(block![1])).toMatchObject({ form: "request", usb: "046d:c077", answers: { software_changes_settings: "yes" } });
  });
});
