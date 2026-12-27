import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  devicesForReport: vi.fn(),
  appSettings: vi.fn(),
  usbRecordInfo: vi.fn(),
  openTestForm: vi.fn(),
  saveReportFile: vi.fn(),
  githubStatus: vi.fn(),
  githubCreateIssue: vi.fn(),
  githubCreateComment: vi.fn(),
  githubSignInStart: vi.fn(),
  githubSignInWait: vi.fn(),
  githubSignInCancel: vi.fn(),
  githubOpen: vi.fn(),
  githubOpenIssue: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.12.0" }));

import type { ReportDevice } from "../lib/api";
import { resetGithubSendForTest } from "../components/GithubSend.svelte";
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
  localStorage.clear();
  vi.clearAllMocks();
  resetGithubSendForTest();
  Object.defineProperty(navigator, "clipboard", { value: clipboard, configurable: true });
  api.appSettings.mockResolvedValue({ system: "windows x86_64", build: null });
  api.usbRecordInfo.mockRejectedValue(new Error("no recorder"));
  api.openTestForm.mockResolvedValue(undefined);
  // A build without the GitHub App: only the form, as before.
  api.githubStatus.mockResolvedValue({ configured: false, signed_in: false, remembered: false });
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
    expect(url.searchParams.get("features")).toBe("Official software: Logitech G HUB");
    const block = /<!-- perihub:report\n(.+)\n-->/.exec(url.searchParams.get("details")!);
    expect(JSON.parse(block![1])).toMatchObject({
      form: "request", usb: "046d:c077", answers: { software_changes_settings: "yes" }, software: "Logitech G HUB",
    });
  });
});

const keyboard: ReportDevice = {
  vendor_id: 0x0c45,
  product_id: 0x8006,
  manufacturer: "SONiX",
  product: "USB Keyboard",
  bus: "USB",
  collections: [{ interface: 0, usage_page: 1, usage: 6 }],
  release: 0x0105,
  usb_interfaces: 2,
  descriptors: [{ interface: 0, hex: "05010906a101", collections: null }],
  feature_reports: [],
} as unknown as ReportDevice;

function sendable() {
  api.devicesForReport.mockResolvedValue([keyboard]);
  api.usbRecordInfo.mockRejectedValue("no recorder");
  api.appSettings.mockResolvedValue({ system: "linux x86_64", build: null, config_dir: "/home/ann/.config/perihub", log_dir: "/home/ann/.local/state/perihub" });
  api.openTestForm.mockResolvedValue(undefined);
  api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
  api.githubCreateIssue.mockResolvedValue({ number: 400, url: "https://github.com/hex-dump/perihub/issues/400" });
  api.githubSignInCancel.mockResolvedValue(undefined);
  api.githubOpenIssue.mockResolvedValue(undefined);
}

const request = () => screen.getByRole("button", { name: "Request support" });

describe("Send a report for your device", () => {
  beforeEach(sendable);

  it("shows the whole request, then sends it to GitHub, the form staying as the second choice", async () => {
    render(DeviceReport, { props: { alone: false, shown: [] } });
    await fireEvent.input(await screen.findByRole("textbox", { name: "Exact brand and model" }), { target: { value: "Ajazz AK820" } });
    await waitFor(() => expect((request() as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(request());
    await waitFor(() => expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy());
    const shown = document.querySelector("pre")!.textContent!;
    expect(shown).toContain("### What PeriHub saw");
    expect(shown).toContain("Raw descriptors (hex):");
    // The short form's headings, and the block last, outside the code block.
    expect(shown).toContain("### USB ID (vendor:product)\n\n0c45:8006");
    expect(shown).not.toContain("### Operating system");
    expect(shown).toMatch(/\n\n<!-- perihub:report\n\{"v":1,"form":"request","usb":"0c45:8006".*\n-->$/);
    expect(shown.split("perihub:report")).toHaveLength(2);
    await fireEvent.click(screen.getByRole("button", { name: "Send to GitHub" }));
    await waitFor(() => expect(api.githubCreateIssue).toHaveBeenCalled());
    const [title, body] = api.githubCreateIssue.mock.calls[0] as [string, string];
    expect(title).toBe("Device request: Ajazz AK820");
    expect(body).toBe(shown);
    expect(api.openTestForm).not.toHaveBeenCalled();
    await waitFor(() => expect(document.body.textContent).toContain("issue #400 is on GitHub"));
    await fireEvent.click(request());
    await fireEvent.click(request());
    const open = await screen.findByRole("button", { name: "Open issue #400" });
    expect(open.classList.contains("primary")).toBe(true);
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    await fireEvent.click(open);
    expect(api.githubOpenIssue).toHaveBeenCalledWith(400);
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(1);
  });

  it("opens the form instead when asked for a different device", async () => {
    api.devicesForReport.mockResolvedValue([{ ...keyboard, product_id: 0x8007 }]);
    render(DeviceReport, { props: { alone: false, shown: [] } });
    await fireEvent.input(await screen.findByRole("textbox", { name: "Exact brand and model" }), { target: { value: "Ajazz AK820" } });
    await waitFor(() => expect((request() as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(request());
    await waitFor(() => expect(screen.getByRole("button", { name: "Open the form instead" })).toBeTruthy());
    await fireEvent.click(screen.getByRole("button", { name: "Open the form instead" }));
    await waitFor(() => expect(api.openTestForm).toHaveBeenCalled());
    expect(api.openTestForm.mock.calls[0][0]).toContain("template=device_request.yml");
    expect(api.githubCreateIssue).not.toHaveBeenCalled();
  });

  it("shows exact model and official software fields for generic USB names and puts them in the request", async () => {
    render(DeviceReport, { props: { alone: false, shown: [] } });
    const model = await screen.findByRole("textbox", { name: "Exact brand and model" });
    for (const value of ["", "  ", "USB Keyboard", "SONiX USB Keyboard"]) {
      await fireEvent.input(model, { target: { value } });
      expect((request() as HTMLButtonElement).disabled).toBe(true);
    }
    expect(document.body.textContent).toContain("This USB name is generic");
    await fireEvent.input(screen.getByRole("textbox", { name: "Exact brand and model" }), { target: { value: "Ajazz AK820" } });
    await fireEvent.input(screen.getByRole("textbox", { name: "Official software" }), { target: { value: "Ajazz Driver" } });
    await fireEvent.click(request());
    await waitFor(() => expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy());
    const shown = document.querySelector("pre")!.textContent!;
    expect(shown).toContain("### Device model\n\nAjazz AK820");
    expect(shown).toContain("Device: SONiX USB Keyboard");
    expect(shown).toContain("Official software: Ajazz Driver");
    expect(shown).toContain('"software":"Ajazz Driver"');
    await fireEvent.click(screen.getByRole("button", { name: "Send to GitHub" }));
    await waitFor(() => expect(api.githubCreateIssue).toHaveBeenCalled());
    const [title] = api.githubCreateIssue.mock.calls[0] as [string, string];
    expect(title).toBe("Device request: Ajazz AK820");
  });

  it("opens the form at once in a build without the GitHub App, as before", async () => {
    api.githubStatus.mockResolvedValue({ configured: false, signed_in: false, remembered: false });
    render(DeviceReport, { props: { alone: false, shown: [] } });
    await fireEvent.input(await screen.findByRole("textbox", { name: "Exact brand and model" }), { target: { value: "Ajazz AK820" } });
    await waitFor(() => expect((request() as HTMLButtonElement).disabled).toBe(false));
    await new Promise((r) => setTimeout(r, 0));
    await fireEvent.click(request());
    await waitFor(() => expect(api.openTestForm).toHaveBeenCalled());
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });
});

const extraMouseA = device({
  vendor_id: 0x3837, product_id: 0x100c, product: "Extra Mouse A",
  collections: vendor.collections,
});
const extraMouseB = device({
  vendor_id: 0x3837, product_id: 0x100d, product: "Extra Mouse B",
  collections: vendor.collections,
});

const recentCards = () => Array.from(document.querySelectorAll('[data-recent="true"]'));

describe("Recently connected requestable device", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("does not mark any device as recent on the initial list or first successful scan after an error", async () => {
    api.devicesForReport
      .mockRejectedValueOnce(new Error("temporary failure"))
      .mockResolvedValueOnce([vendor, plain]);

    render(DeviceReport, { props: { alone: true, shown: [] } });
    await vi.advanceTimersByTimeAsync(0);
    expect(recentCards()).toHaveLength(0);

    await vi.advanceTimersByTimeAsync(2000);
    expect(screen.getByText("RealTek MCHOSE A7 V2 Ultra+")).toBeTruthy();
    expect(recentCards()).toHaveLength(0);
  });

  it("marks a single reconnected requestable device, persists on reorder, clears on disconnect, and never sends or selects", async () => {
    api.devicesForReport
      .mockResolvedValueOnce([vendor, keyboard])
      .mockResolvedValueOnce([vendor])
      .mockResolvedValueOnce([vendor, keyboard])
      .mockResolvedValueOnce([keyboard, vendor])
      .mockResolvedValueOnce([vendor]);

    render(DeviceReport, { props: { alone: false, shown: [] } });
    await vi.advanceTimersByTimeAsync(0);
    expect(recentCards()).toHaveLength(0);

    // Keyboard disconnects.
    await vi.advanceTimersByTimeAsync(2000);
    expect(recentCards()).toHaveLength(0);

    // Keyboard reconnects as a single newly connected requestable device.
    await vi.advanceTimersByTimeAsync(2000);
    expect(recentCards()).toHaveLength(1);
    expect(recentCards()[0].textContent).toContain("0c45:8006");
    expect(api.openTestForm).not.toHaveBeenCalled();
    expect(api.githubCreateIssue).not.toHaveBeenCalled();
    expect(document.querySelector(".send-panel")).toBeNull();

    // Same devices reordered: recent highlight persists.
    await vi.advanceTimersByTimeAsync(2000);
    expect(recentCards()).toHaveLength(1);
    expect(recentCards()[0].textContent).toContain("0c45:8006");

    // Highlighted device disconnects: cleared.
    await vi.advanceTimersByTimeAsync(2000);
    expect(recentCards()).toHaveLength(0);
  });

  it("ignores non-requestable or shown devices and clears recent on ambiguous multi-add", async () => {
    api.devicesForReport
      .mockResolvedValueOnce([vendor])
      .mockResolvedValueOnce([vendor, audio, headset, keyboard])
      .mockResolvedValueOnce([vendor, plain, audio, headset, keyboard])
      .mockResolvedValueOnce([vendor, plain, extraMouseA, extraMouseB]);

    render(DeviceReport, { props: { alone: false, shown: ["0c45:8006"] } });
    await vi.advanceTimersByTimeAsync(0);
    expect(recentCards()).toHaveLength(0);

    // Ignored (audio, headset) and shown (keyboard) devices do not set recentId.
    await vi.advanceTimersByTimeAsync(2000);
    expect(recentCards()).toHaveLength(0);

    // Single newly connected requestable device sets recentId.
    await vi.advanceTimersByTimeAsync(2000);
    expect(recentCards()).toHaveLength(1);
    expect(recentCards()[0].textContent).toContain("046d:c077");

    // Multiple newly connected requestable devices clear recentId.
    await vi.advanceTimersByTimeAsync(2000);
    expect(recentCards()).toHaveLength(0);
  });

  it("prevents overlapping polls while a scan is still in flight", async () => {
    let resolveFirst!: (devices: ReportDevice[]) => void;
    api.devicesForReport
      .mockImplementationOnce(() => new Promise<ReportDevice[]>((resolve) => (resolveFirst = resolve)))
      .mockResolvedValue([vendor, keyboard]);

    render(DeviceReport, { props: { alone: false, shown: [] } });
    await vi.advanceTimersByTimeAsync(0);
    expect(api.devicesForReport).toHaveBeenCalledTimes(1);

    await vi.advanceTimersByTimeAsync(4000);
    expect(api.devicesForReport).toHaveBeenCalledTimes(1);

    resolveFirst([vendor]);
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(2000);
    expect(api.devicesForReport).toHaveBeenCalledTimes(2);
    expect(recentCards()).toHaveLength(1);
    expect(recentCards()[0].textContent).toContain("0c45:8006");
  });
});
