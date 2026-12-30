import { cleanup, fireEvent, render, screen, within } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

/** Every command of the app: the wizard may call the readings, and nothing else. */
const readings = vi.hoisted(() => ({
  devicesForReport: vi.fn(),
  appSettings: vi.fn(),
  status: vi.fn(),
  mouseLive: vi.fn(),
  g300Info: vi.fn(),
  peripheralInfo: vi.fn(),
  logitechLive: vi.fn(),
  readOnly: vi.fn(),
  writeLog: vi.fn(),
  openTestForm: vi.fn(),
  saveReportFile: vi.fn(),
  usbRecordInfo: vi.fn(),
  usbRecordStart: vi.fn(),
  usbRecordStop: vi.fn(),
  usbRecordCancel: vi.fn(),
  onUsbRecord: vi.fn(),
  corsairOtherPrograms: vi.fn(),
}));
const writes = vi.hoisted(() => ({
  peripheralChange: vi.fn(),
  peripheralSetBlind: vi.fn(),
  peripheralKeepChanges: vi.fn(),
  peripheralUndo: vi.fn(),
  saveProfile: vi.fn(),
  keepChanges: vi.fn(),
  undoLastWrite: vi.fn(),
  g300KeepChanges: vi.fn(),
  g300UndoLastWrite: vi.fn(),
  logitechSetDpi: vi.fn(),
  logitechResetDpi: vi.fn(),
  corsairLightingOff: vi.fn(),
  g300Save: vi.fn(),
  saveMouseProfile: vi.fn(),
  setLighting: vi.fn(),
  corsairSetLighting: vi.fn(),
  setLogitechDpi: vi.fn(),
  previewDpi: vi.fn(),
  applyKeymap: vi.fn(),
}));
/** Sending the report to GitHub from the app: not a device command. */
const github = vi.hoisted(() => ({
  githubStatus: vi.fn(),
  githubSignInStart: vi.fn(),
  githubSignInWait: vi.fn(),
  githubSignInCancel: vi.fn(),
  githubSubmitReport: vi.fn(),
  githubOpen: vi.fn(),
  githubOpenIssue: vi.fn(),
}));
/** PeriHub's note of a save test (save_test.rs): kept in a file, not sent to a device. */
const notes = vi.hoisted(() => ({
  saveTestBegin: vi.fn(async () => true),
  saveTestEnd: vi.fn(async () => {}),
  saveTestNote: vi.fn(async () => {}),
  saveTestDrop: vi.fn(async () => {}),
}));
const api = vi.hoisted(() => ({}) as Record<string, unknown>);
Object.assign(api, readings, writes, github, notes);

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.9.0" }));

import type { DeviceStatus, PeripheralInfo } from "../lib/api";
import { t } from "../lib/i18n/index.svelte";
import { resetGithubSendForTest } from "../components/GithubSend.svelte";
import TestWizard from "./TestWizard.svelte";

const peripheral = {
  key: "0b05:195c", vendor_id: 0x0b05, product_id: 0x195c, brand: "ASUS", model: "ROG Keris", kind: "mouse",
  source: "libratbag (MIT)", profiles: 3, firmware: "1.02.03", battery: null, active_profile: 1, active_dpi: 1,
  readable: true,
  settings: { dpi_levels: [800], polling_hz: 1000, options: {}, leds: [] },
  limits: { dpi: { min: 100, max: 16000, step: 100 }, polling_hz: [1000], options: [], leds: [] },
  buttons: [], details: [["Saved in", "/home/ann/.config/perihub"]], blind: [], editable: true, can_save: true,
  changes_stay: false, problem: null, pending_undo: false, raw: ["12 04 00 00 → 12 04 00 00 03 00"],
} as unknown as PeripheralInfo;

const status = (part: Partial<DeviceStatus> = {}) =>
  ({ mouse: null, g300: null, corsair: [], peripherals: [peripheral], receivers: [], qmk: [], scanned: true, ...part }) as DeviceStatus;

const clipboard = { writeText: vi.fn().mockResolvedValue(undefined) };

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  resetGithubSendForTest();
  Object.defineProperty(navigator, "clipboard", { value: clipboard, configurable: true });
  readings.devicesForReport.mockResolvedValue([]);
  readings.appSettings.mockResolvedValue({
    system: "linux x86_64", config_dir: "/home/ann/.config/perihub", log_dir: "/home/ann/.local/state/perihub",
  });
  readings.status.mockResolvedValue(status());
  readings.writeLog.mockResolvedValue([]);
  readings.peripheralInfo.mockResolvedValue(peripheral);
  readings.openTestForm.mockResolvedValue(undefined);
  readings.saveReportFile.mockResolvedValue("/tmp/perihub-report.txt");
  readings.usbRecordInfo.mockResolvedValue({ available: true, reason: null, tool: "usbmon", windows: false, leftover: false });
  readings.usbRecordStart.mockResolvedValue(undefined);
  readings.usbRecordStop.mockResolvedValue(undefined);
  readings.usbRecordCancel.mockResolvedValue(undefined);
  readings.onUsbRecord.mockResolvedValue(() => {});
  readings.readOnly.mockResolvedValue(false);
  readings.corsairOtherPrograms.mockResolvedValue([]);
  github.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
  github.githubSubmitReport.mockResolvedValue({ number: 77, url: "https://github.com/hex-dump/perihub/issues/77", commented: false });
  github.githubOpen.mockResolvedValue(undefined);
  github.githubOpenIssue.mockResolvedValue(undefined);
  github.githubSignInCancel.mockResolvedValue(undefined);
});
afterEach(cleanup);

const click = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));
const settle = () => new Promise((r) => setTimeout(r, 0));

/** Picks the device and reads it: stays on collection with optional actions. */
async function toRead() {
  render(TestWizard, { props: { status: status() } });
  await settle();
  await fireEvent.click(screen.getByRole("radio", { name: /ASUS ROG Keris/ }));
  await click("Next");
  await settle();
}

async function answerRemaining() {
  for (const group of screen.getAllByRole("group")) {
    if (!group.querySelector('[aria-pressed="true"]')) {
      await fireEvent.click(within(group).getByRole("button", { name: "Not sure" }));
    }
  }
}

/** Picks the device, reads it, and goes directly to the combined review/send screen. */
async function toReview() {
  await toRead();
  await click("Next");
  await settle();
}

const draftText = () => document.querySelector("pre.body")?.textContent ?? "";

const answer = (question: RegExp, a: string) => fireEvent.click(within(screen.getByRole("group", { name: question })).getByRole("button", { name: a }));

describe("the test wizard", () => {
  it("lists the connected devices and waits for a pick", async () => {
    render(TestWizard, { props: { status: status() } });
    await settle();
    expect(screen.getByText("ASUS ROG Keris")).toBeTruthy();
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(screen.getByRole("radio", { name: /ASUS ROG Keris/ }));
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("starts with the device it was asked for, already read, and goes back to the list from there", async () => {
    render(TestWizard, { props: { status: status(), start: "peripheral:0b05:195c" } });
    await settle();
    expect(readings.peripheralInfo).toHaveBeenCalledWith("0b05:195c");
    expect(document.body.textContent).toContain("PeriHub only reads ASUS ROG Keris here");
    await click("Back");
    expect(screen.getByRole("radio", { name: /ASUS ROG Keris/ })).toBeTruthy();
  });

  it("starts at the list when the device it was asked for is not there", async () => {
    render(TestWizard, { props: { status: status(), start: "peripheral:1532:0099" } });
    await settle();
    expect(readings.peripheralInfo).not.toHaveBeenCalled();
    expect(screen.getByRole("radio", { name: /ASUS ROG Keris/ })).toBeTruthy();
  });

  it("lists a device once when it is listed twice (each_key_duplicate)", async () => {
    const twin = { product_id: 0xc339, name: "USB cable", collections: [], bolt: false, unifying: false, reachable: false, denied: false, slots: [], open_slots: [], direct: true,
    unsupported: [{ slot: 255, name: "PRO K/DA", kind: 0, protocol: "4.2", wireless_id: null, device_info: null, firmware: [], features: [], dpi: null, report_rates_ms: [], onboard: null, lighting: null, led_zones: [], battery: null }] } as unknown as DeviceStatus["receivers"][number];
    render(TestWizard, { props: { status: status({ peripherals: [], receivers: [twin, { ...twin }] }) } });
    await settle();
    expect(screen.getAllByRole("radio", { name: /PRO K\/DA/ })).toHaveLength(1);
  });

  it("says so when no device is found", async () => {
    render(TestWizard, { props: { status: status({ peripherals: [] }) } });
    await settle();
    expect(document.body.textContent).toContain("PeriHub found no device");
  });

  it("shows the 3-stage progress line and advances pick -> collect -> review with ticks", async () => {
    render(TestWizard, { props: { status: status() } });
    await settle();
    const items = () => Array.from(document.querySelectorAll("ol.steps > li"));
    expect(items()).toHaveLength(3);
    expect(items().map((li) => li.textContent?.replace(/\s+/g, " ").trim())).toEqual([
      `1 ${t("settings.wizard.phase.pick")}`,
      `2 ${t("settings.wizard.phase.collect")}`,
      `3 ${t("settings.wizard.phase.review")}`,
    ]);
    expect(items()[0].classList.contains("current")).toBe(true);
    await fireEvent.click(screen.getByRole("radio", { name: /ASUS ROG Keris/ }));
    await click("Next");
    await settle();
    expect(items()[0].classList.contains("done")).toBe(true);
    expect(items()[0].textContent).toContain("✓");
    expect(items()[1].classList.contains("current")).toBe(true);
    await click("Next");
    await settle();
    expect(items()[0].classList.contains("done")).toBe(true);
    expect(items()[1].classList.contains("done")).toBe(true);
    expect(items()[2].classList.contains("current")).toBe(true);
    expect(document.body.textContent).toContain(t("settings.wizard.reviewHint"));
    expect(document.querySelector("details.issue")?.hasAttribute("open")).toBe(false);
    expect(document.body.textContent).toContain("ASUS ROG Keris");
    expect(document.body.textContent).toContain("0b05:195c");
  });

  it("reads the device, keeps the answer counter by heading, allows explicit skip at 0/N, and serializes skipped answers with private details hidden", async () => {
    await toRead();
    expect(readings.peripheralInfo).toHaveBeenCalledWith("0b05:195c");
    await click(/Check what PeriHub read/);
    expect(document.body.textContent).toContain("0/5");
    // Explicit skip works even at 0/5 and returns to review.
    await click(t("settings.wizard.skipQuestions"));
    await settle();
    expect(document.querySelector("details.issue")).toBeTruthy();
    await click("Back");
    await click(/Check what PeriHub read/);
    await answer(/800 DPI in use/, "Yes");
    await answer(/1000 Hz/, "No");
    await answer(/firmware 1.02.03/, "Not sure");
    // A second click takes the answer back; counter updates and Next stays enabled.
    await answer(/firmware 1.02.03/, "Not sure");
    expect(document.body.textContent).toContain("2/5");
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(false);
    await click("Next");
    await settle();
    const text = draftText();
    expect(text).toContain("Saved in: /home/[user]/.config/perihub");
    expect(text).not.toContain("/home/ann");
    expect(document.body.textContent).toContain("Hidden before sharing: 1 user name in a path");
    expect(text).toContain("Checked by the tester (what PeriHub read, and the answer):");
    expect(text).toContain("[yes] PeriHub reads 800 DPI in use, with the levels 800. Is that what your ASUS ROG Keris uses?");
    expect(text).toContain("[no] PeriHub reads a polling rate of 1000 Hz.");
    expect(text).not.toContain("firmware 1.02.03. Does");
    // The block at the end, with skipped answers serialized and the checks the test did not run.
    const block = JSON.parse(text.slice(text.indexOf("<!-- perihub:report\n") + 20, text.lastIndexOf("\n-->")));
    expect(block).toMatchObject({
      v: 1, form: "test", usb: "0b05:195c", kind: "mouse", brand: "ASUS", connection: "usb", version: "0.9.0", os: "Linux",
      answers: { name: "skipped", firmware: "skipped", profile: "skipped", dpi: "yes", polling: "no" },
      checks: { write_roundtrip: "skipped", restored: "skipped", undo_restored: "skipped" },
      family: "peripheral",
    });
  });

  it("copies and saves the complete redacted draft locally on the review/send screen with no browser form fallback", async () => {
    await toReview();
    expect(document.querySelector("details.issue")?.hasAttribute("open")).toBe(false);
    expect(screen.queryByRole("button", { name: "Open the form" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Copy report and open the form" })).toBeNull();
    await click("Copy report");
    const copied = clipboard.writeText.mock.calls[0][0] as string;
    expect(copied).toContain("### Test report");
    expect(copied).toContain("PeriHub 0.9.0 on linux x86_64");
    expect(copied).toContain("/home/[user]/.config/perihub");
    expect(copied).not.toContain("/home/ann");
    expect(copied).toContain("<!-- perihub:report");
    await click("Save to file");
    await settle();
    expect(readings.saveReportFile).toHaveBeenCalledWith(copied, "perihub-report-0b05-195c");
    expect(document.body.textContent).toContain("Saved: /tmp/perihub-report.txt");
    expect(readings.openTestForm).not.toHaveBeenCalled();
  });

  it("keeps a long unknown-device recording complete to its end marker in review, copy, save, and GitHub draft", async () => {
    let listener: (p: unknown) => void = () => { throw new Error("Missing recorder listener"); };
    readings.onUsbRecord.mockImplementation(async (cb: (p: unknown) => void) => {
      listener = cb;
      return () => {};
    });
    const zap = {
      vendor_id: 0x048d, product_id: 0x5702, manufacturer: "ITE Tech. Inc.", product: "ITE Device", bus: "USB",
      collections: [{ interface: 0, usage_page: 0xff89, usage: 0xcc }], release: null, usb_interfaces: null,
      descriptors: [{ interface: 0, hex: "0689ff09cca1018507150026ff00", collections: null }], feature_reports: null,
    };
    const endMarker = "   +999.999 → SET_REPORT if0 deadbeefcafebabe # LONG_RECORDING_END_MARKER";
    const longRecording = [
      ...Array.from({ length: 200 }, (_, i) => `   +${i}.000 → SET_REPORT if0 11ff0c3a0001ff000000000000000000`),
      endMarker,
    ].join("\n");
    readings.devicesForReport.mockResolvedValue([zap]);
    readings.status.mockResolvedValue(status({ peripherals: [] }));
    render(TestWizard, { props: { status: status({ peripherals: [] }) } });
    await settle();
    await fireEvent.click(screen.getByRole("radio", { name: /ITE Device/ }));
    await click("Next");
    await settle();
    await fireEvent.input(screen.getByRole("textbox", { name: "Exact brand and model" }), { target: { value: "ASUS TUF K3" } });
    await click(/Record its software/);
    await click("Record the official software");
    await settle();
    await fireEvent.click(screen.getByRole("checkbox", { name: "DPI" }));
    await fireEvent.click(screen.getByRole("checkbox", { name: "I understand what is recorded." }));
    await click("Start recording");
    await settle();
    listener({ state: "done", summary: { quality: "captured", found: true, steps: [], useful_in_steps: 1, useful_ok_transfers: 1, useful_transfers: 1, transfers: 1 }, text: longRecording });
    await settle();
    await click("Next");
    await settle();
    expect(draftText()).toContain(endMarker);
    await click("Copy report");
    await click("Save to file");
    await click("Send to GitHub");
    await settle();
    const copied = clipboard.writeText.mock.calls[0][0] as string;
    const savedBody = readings.saveReportFile.mock.calls[0][0] as string;
    const [, submittedBody] = github.githubSubmitReport.mock.calls[0] as [string, string];
    expect(copied).toContain(endMarker);
    expect(savedBody).toBe(copied);
    expect(submittedBody).toBe(copied);
    expect(submittedBody).toMatch(/\n\n<!-- perihub:report\n\{"v":1,"form":"request","usb":"048d:5702".*\n-->$/);
    expect(readings.openTestForm).not.toHaveBeenCalled();
  });

  it("shows ManualCopy when local diagnostic copy fails, with no browser form fallback", async () => {
    clipboard.writeText.mockRejectedValueOnce("denied");
    const raw = Array.from({ length: 400 }, () => "12 04 00 00 → 12 04 00 00 03 00 8f 91 aa bb cc dd ee ff");
    const long = { ...peripheral, raw };
    readings.status.mockResolvedValue(status({ peripherals: [long] }));
    readings.peripheralInfo.mockResolvedValue(long);
    await toReview();
    await click("Copy report");
    await settle();
    expect(readings.openTestForm).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain("denied");
    // The report is there to select and copy by hand.
    const box = screen.getByRole("textbox", { name: "Report text, to copy by hand" }) as HTMLTextAreaElement;
    expect(box.readOnly).toBe(true);
    expect(box.value).toContain("12 04 00 00");
  });

  it("stays on the reading when the device is gone", async () => {
    render(TestWizard, { props: { status: status() } });
    await settle();
    await fireEvent.click(screen.getByRole("radio", { name: /ASUS ROG Keris/ }));
    readings.status.mockResolvedValue(status({ peripherals: [] }));
    await click("Next");
    await settle();
    expect(document.body.textContent).toContain("not there any more");
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("only reads: nothing that writes to a device is ever called", async () => {
    await toReview();
    await click("Copy report");
    await settle();
    for (const [name, fn] of Object.entries(writes)) expect(fn, name).not.toHaveBeenCalled();
    // And only the readings of the list were used.
    const used = Object.entries(readings).filter(([, fn]) => fn.mock.calls.length > 0).map(([name]) => name);
    expect(used.sort()).toEqual(["appSettings", "devicesForReport", "peripheralInfo", "status", "usbRecordInfo", "writeLog"]);
  });

  it("sends the report to GitHub from the app with no browser form fallback", async () => {
    github.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    github.githubSubmitReport.mockResolvedValue({ number: 77, url: "https://github.com/hex-dump/perihub/issues/77", commented: false });
    await toReview();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form" })).toBeNull();
    await click("Send to GitHub");
    await settle();
    const [title, body] = github.githubSubmitReport.mock.calls[0] as [string, string];
    expect(title).toContain("ASUS ROG Keris");
    expect(body).toContain("### Device type\n\nMouse\n\n### Test report");
    expect(body).toContain("### What is wrong or missing");
    // The block once, after the whole issue, with the answers.
    expect(body).toMatch(/\n\n<!-- perihub:report\n\{"v":1,"form":"test","usb":"0b05:195c".*\n-->$/);
    expect(body.split("perihub:report")).toHaveLength(2);
    expect(body).toContain("/home/[user]/.config/perihub");
    expect(body).not.toContain("/home/ann");
    // Exactly what was sent was on screen.
    expect(document.body.textContent).toContain(body.split("\n")[0]);
    expect(document.body.textContent).toContain("issue #77 is on GitHub");
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    expect(screen.getByRole("button", { name: "Open issue #77" }).classList.contains("primary")).toBe(true);
    for (const [name, fn] of Object.entries(writes)) expect(fn, name).not.toHaveBeenCalled();
    expect(readings.openTestForm).not.toHaveBeenCalled();
    await click("Open issue #77");
    expect(github.githubOpenIssue).toHaveBeenCalledWith(77);
  });

  it("adds the writes of this session to the report, private details hidden", async () => {
    readings.writeLog.mockResolvedValue([
      { time: 0, device: "ROG Keris", kind: "dpi", data: "01", bytes: 1, result: "ok" },
      { time: 0, device: "ROG Keris", kind: "save", data: "02", bytes: 1, result: "refused (read-only mode)" },
      { time: 0, device: "ROG Keris", kind: "backup", data: "03", bytes: 1, result: "cannot write /home/ann/x" },
    ]);
    await toReview();
    const text = draftText();
    expect(text).toContain("Writes this session: 2 sent, 1 refused:");
    expect(text).toContain("ROG Keris: save, 1 bytes, refused (read-only mode)");
    expect(text).toContain("cannot write /home/[user]/x");
    expect(text).not.toContain("/home/ann");
  });

  it("holds back a plain mouse and an audio card, and picks the mouse once the user names its program", async () => {
    const base = {
      manufacturer: null, bus: "USB", release: null, usb_interfaces: null, descriptors: [], feature_reports: null,
    };
    const plain = { ...base, vendor_id: 0x046d, product_id: 0xc077, product: "Logitech USB Optical Mouse", collections: [{ interface: 0, usage_page: 1, usage: 2 }] };
    const audio = { ...base, vendor_id: 0x1b80, product_id: 0xb50c, product: "GAMDIAS USB Audio Device", collections: [{ interface: 3, usage_page: 0x0c, usage: 1 }] };
    readings.devicesForReport.mockResolvedValue([plain, audio]);
    readings.status.mockResolvedValue(status({ peripherals: [] }));
    render(TestWizard, { props: { status: status({ peripherals: [] }) } });
    await settle();
    // Not in the list to pick from: the audio card is not listed at all, the mouse has the way to go on.
    expect(screen.queryByRole("radio")).toBeNull();
    expect(screen.queryByText("GAMDIAS USB Audio Device")).toBeNull();
    expect(document.body.textContent).toContain("This device has no settings channel PeriHub can talk to");
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(true);
    await click("I'm sure its software changes settings");
    await fireEvent.input(screen.getByRole("textbox", { name: /Which program/ }), { target: { value: "Logitech G HUB" } });
    await click("Allow the request");
    await settle();
    expect(screen.getByRole("radio", { name: /Logitech USB Optical Mouse/ }).getAttribute("aria-checked")).toBe("true");
    await click("Next");
    await settle();
    // Goes directly from collection to review/send without forcing the optional recording step.
    await click("Next");
    await settle();
    const text = draftText();
    expect(text).toContain("Logitech G HUB");
    expect(text).toContain('"software_changes_settings":"yes"');
  });

  it("offers a recording of the official software as an optional action on collection for an unknown USB device", async () => {
    const zap = {
      vendor_id: 0x048d, product_id: 0x5702, manufacturer: "ITE Tech. Inc.", product: "ITE Device", bus: "USB",
      collections: [{ interface: 0, usage_page: 0xff89, usage: 0xcc }], release: null, usb_interfaces: null,
      descriptors: [{ interface: 0, hex: "0689ff09cca1018507150026ff00", collections: null }], feature_reports: null,
    };
    readings.devicesForReport.mockResolvedValue([zap]);
    readings.status.mockResolvedValue(status({ peripherals: [] }));
    render(TestWizard, { props: { status: status({ peripherals: [] }) } });
    await settle();
    await fireEvent.click(screen.getByRole("radio", { name: /ITE Device/ }));
    await click("Next");
    await settle();
    await fireEvent.input(screen.getByRole("textbox", { name: "Exact brand and model" }), { target: { value: "ASUS TUF K3" } });
    // Only record is offered as optional (no questions or save test for unknown devices).
    expect(screen.getByRole("button", { name: /Record its software/ })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /Check what PeriHub read/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /Try a save/ })).toBeNull();
    await click(/Record its software/);
    expect(document.body.textContent).toContain("is what lets it be added");
    await click("Record the official software");
    await settle();
    expect(screen.getByRole("region", { name: "Record the official software" })).toBeTruthy();
    // Not recording yet (and later, once done): Next stays usable.
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(false);
    await click("Close");
    // Skipped: the request goes on without a recording, and its raw descriptor is not taken for an id.
    await click("Next");
    await settle();
    const text = draftText();
    expect(text).toContain("interface 0: 0689ff09cca1018507150026ff00");
    expect(text).not.toContain("[id hidden]");
  });

  it("requires exact model and asks for official software on collection when an unknown device has a generic USB name", async () => {
    const generic = {
      vendor_id: 0x258a, product_id: 0x002f, manufacturer: "Sino Wealth", product: "USB Keyboard", bus: "USB",
      collections: [{ interface: 0, usage_page: 1, usage: 6 }, { interface: 1, usage_page: 0xff00, usage: 1 }],
      release: null, usb_interfaces: null, descriptors: [], feature_reports: null,
    };
    readings.devicesForReport.mockResolvedValue([generic]);
    readings.status.mockResolvedValue(status({ peripherals: [] }));
    render(TestWizard, { props: { status: status({ peripherals: [] }) } });
    await settle();
    await fireEvent.click(screen.getByRole("radio", { name: /Sino Wealth USB Keyboard/ }));
    await click("Next");
    await settle();
    // Generic model prompt is shown directly on collection and gates Next.
    expect(document.body.textContent).toContain("This USB name is generic");
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(true);
    // Opening optional record subview and pressing Next returns to collection while model is still required.
    await click(/Record its software/);
    await click("Next");
    expect(document.body.textContent).toContain("This USB name is generic");
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.input(screen.getByRole("textbox", { name: "Exact brand and model" }), { target: { value: "Royal Kludge RK61" } });
    await fireEvent.input(screen.getByRole("textbox", { name: "Official software" }), { target: { value: "RK Gaming" } });
    await settle();
    expect((screen.getByRole("button", { name: "Next" }) as HTMLButtonElement).disabled).toBe(false);
    await click("Next");
    await settle();
    expect(document.body.textContent).toContain("Royal Kludge RK61");
    expect(document.body.textContent).toContain("258a:002f");
    const report = draftText();
    expect(report).toContain("Official software: RK Gaming");
    expect(report).toContain("Device: Sino Wealth USB Keyboard");
    expect(report).toContain('"software":"RK Gaming"');
  });

  it("explains how the device is kept safe before the save test, and writes nothing until its button", async () => {
    await toRead();
    await click(/Try a save/);
    const panel = screen.getByRole("region", { name: "How PeriHub looks after your ASUS ROG Keris" });
    const items = within(panel).getAllByRole("listitem").map((li) => li.textContent);
    expect(items).toEqual([
      "It uses the same save as the device's own page, with the same checks: no new or special command.",
      "It changes one value by one step, puts the old value back by itself at the end, and reads it to make sure.",
      "Before every change it saves the settings the device had in a backup on this computer.",
      "It checks every value against what the device accepts before sending it.",
      "It reads the settings back after the change; if they differ, the old ones go back at once.",
      "A change you do not keep goes back after 15 seconds, and the next time the device is connected if PeriHub closed before that.",
      "It never puts the settings of one profile onto another.",
      "It sends only the commands in its list for this device, never anything that touches the firmware.",
    ]);
    expect(document.body.textContent).toContain("It changes the DPI of level 1 from 800 DPI to 900 DPI, reads it back, and puts 800 DPI back by itself at the end.");
    // No warranty box here: the tester decides with the button.
    expect(document.body.textContent).not.toMatch(/warranty/i);
    await click("Skip the test");
    for (const [name, fn] of Object.entries(writes)) expect(fn, name).not.toHaveBeenCalled();
  });

  it("runs the save test after its button, and the report and the block say how it went", async () => {
    let saved = { ...peripheral.settings, dpi_levels: [800] };
    readings.peripheralInfo.mockImplementation(async () => ({ ...peripheral, settings: structuredClone(saved) }));
    writes.peripheralChange.mockImplementation(async (_key: string, wanted: PeripheralInfo["settings"]) => {
      saved = structuredClone(wanted);
    });
    writes.peripheralKeepChanges.mockResolvedValue(undefined);
    await toRead();
    await click(/Check what PeriHub read/);
    await answerRemaining();
    await click("Back");
    await click(/Try a save/);
    // Only the change and the old value back: no unplugging, no 20-second wait.
    await fireEvent.click(screen.getByRole("checkbox", { name: /stays after you unplug it/ }));
    await fireEvent.click(screen.getByRole("checkbox", { name: /puts the old value back by itself/ }));
    await click("Start the save test");
    await vi.waitFor(() => expect(document.body.textContent).toContain("Done: ASUS ROG Keris has its old value back."));
    expect(writes.peripheralChange).toHaveBeenCalledTimes(2);
    expect(writes.peripheralChange.mock.calls[0][1].dpi_levels).toEqual([900]);
    expect(writes.peripheralChange.mock.calls[1][1].dpi_levels).toEqual([800]);
    expect(saved.dpi_levels).toEqual([800]);
    // Noted before the write, dropped once 800 DPI was read back, and the device given back to PeriHub.
    expect(notes.saveTestNote).toHaveBeenCalledWith(expect.objectContaining({ device: "ASUS ROG Keris", from: 800, to: 900 }));
    expect(notes.saveTestDrop).toHaveBeenCalledTimes(1);
    expect(notes.saveTestEnd).toHaveBeenCalledTimes(1);
    await click("Next");
    await settle();
    const text = draftText();
    expect(text).toContain("Save test (run by PeriHub after the tester agreed, peripheral): the DPI of level 1, 800 DPI -> 900 DPI, saved to the device's memory");
    expect(text).toContain("  write_roundtrip: passed (read back 900 DPI)");
    expect(text).toContain("  found_again: skipped\n");
    expect(text).toContain("  restored: passed (read back 800 DPI)");
    expect(text).toContain('"checks":{"write_roundtrip":"passed","found_again":"skipped","kept_after_replug":"skipped","restored":"passed","undo_restored":"skipped"}');
    // Sent: the next prompt for this device asks only for what is still missing.
    await click("Send to GitHub");
    await settle();
    const history = JSON.parse(localStorage.getItem("perihub.testHistory") ?? "{}");
    expect(Object.values(history)[0]).toMatchObject({ checks: { write_roundtrip: "passed", kept_after_replug: "skipped" } });
  });

  it("opens on the step the prompt asked for, with the earlier answers filled in", async () => {
    localStorage.setItem(
      "perihub.testHistory",
      JSON.stringify({
        "0b05:195c": {
          at: 1,
          answers: { dpi: "yes" },
          checks: { write_roundtrip: "passed", restored: "passed" },
          texts: { dpi: "PeriHub reads 800 DPI in use, with the levels 800. Is that what your ASUS ROG Keris uses?" },
        },
      }),
    );
    render(TestWizard, { props: { status: status(), start: "peripheral:0b05:195c", startAt: "replug" } });
    await settle();
    await settle();
    expect(screen.getByRole("region", { name: "How PeriHub looks after your ASUS ROG Keris" })).toBeTruthy();
    expect((screen.getByRole("checkbox", { name: /stays after you unplug it/ }) as HTMLInputElement).checked).toBe(true);
    expect((screen.getByRole("checkbox", { name: /puts the old value back by itself/ }) as HTMLInputElement).checked).toBe(false);
    // Back returns to collection without re-reading, where prefilled answers are shown and questions can be opened.
    await click("Back");
    expect(readings.peripheralInfo).toHaveBeenCalledTimes(1);
    expect(document.body.textContent).toContain("Answers you gave last time for the same values are already filled in.");
    await click(/Check what PeriHub read/);
    const yes = within(screen.getByRole("group", { name: /800 DPI in use/ })).getByRole("button", { name: "Yes" });
    expect(yes.getAttribute("aria-pressed")).toBe("true");
  });

  it("asks to quit iCUE before the save test of a Corsair, instead of a failed test (issue #501)", async () => {
    let lighting: string | null = null;
    const keyboard = () => ({
      product_id: 0x1bc0, model: "K70 MAX", kind: "keyboard", tested: false, receiver: null, leds: 142, firmware: "1.17.96", mode: 2,
      polling_hz: 1000, dpi: null, read_errors: [], lighting,
    });
    const now = () => status({ peripherals: [], corsair: [keyboard()] } as unknown as Partial<DeviceStatus>);
    readings.status.mockImplementation(async () => now());
    readings.corsairOtherPrograms.mockResolvedValue(["Corsair iCUE"]);
    writes.corsairSetLighting.mockImplementation(async (_id: number, colour: string) => void (lighting = colour));
    writes.corsairLightingOff.mockImplementation(async () => void (lighting = null));
    render(TestWizard, { props: { status: now() } });
    await settle();
    await fireEvent.click(screen.getByRole("radio", { name: /Corsair K70 MAX/ }));
    await click("Next");
    await settle();
    await click(/Try a save/);
    expect(screen.queryByText(/Still running/)).toBeNull();
    await click("Start the save test");
    await vi.waitFor(() => expect(screen.getByRole("alert").textContent).toContain("Still running: Corsair iCUE. The save test did not start"));
    expect(writes.corsairSetLighting).not.toHaveBeenCalled();
    expect(notes.saveTestBegin).not.toHaveBeenCalled();
    // Quit: the same button starts the test, and the message goes.
    readings.corsairOtherPrograms.mockResolvedValue([]);
    await fireEvent.click(screen.getByRole("checkbox", { name: /puts the old value back by itself/ }));
    await click("Start the save test");
    await vi.waitFor(() => expect(writes.corsairSetLighting).toHaveBeenCalledWith(0x1bc0, "#0000ff"));
    expect(screen.queryByText(/Still running/)).toBeNull();
    await vi.waitFor(() => screen.getByRole("button", { name: "Yes" }));
    await click("Yes");
    await vi.waitFor(() => expect(writes.corsairLightingOff).toHaveBeenCalled());
    await vi.waitFor(() => screen.getByRole("button", { name: "Yes" }));
    await click("Yes");
    await vi.waitFor(() => screen.getByRole("button", { name: "Run it again" }));
  });

  it("does not start the save test in read-only mode, and says so", async () => {
    const { readOnly } = await import("../lib/readOnly.svelte");
    const was = readOnly.on;
    readOnly.on = true;
    try {
      await toRead();
      await click(/Try a save/);
      expect(document.body.textContent).toContain("Read-only mode is on, so the save test does not start.");
      expect((screen.getByRole("button", { name: "Start the save test" }) as HTMLButtonElement).disabled).toBe(true);
    } finally {
      readOnly.on = was;
    }
  });
});

describe("TestWizard network failure and manual retry", () => {
  const flush = () => vi.advanceTimersByTimeAsync(0);

  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });

  it("retains answers and draft on temporary network failure, allows editing, and manually retries identical send without double-submitting", async () => {
    github.githubSubmitReport
      .mockRejectedValueOnce({ code: "network", detail: "timeout" })
      .mockResolvedValueOnce({ number: 78, url: "https://github.com/hex-dump/perihub/issues/78", commented: false });

    render(TestWizard, { props: { status: status() } });
    await flush();
    await fireEvent.click(screen.getByRole("radio", { name: /ASUS ROG Keris/ }));
    await click("Next");
    await flush();
    await click(/Check what PeriHub read/);
    await answer(/800 DPI in use/, "Yes");
    await answer(/1000 Hz/, "No");
    await click("Next");
    await flush();

    const initialDraft = draftText();
    expect(initialDraft).toContain('"dpi":"yes"');
    expect(initialDraft).toContain('"polling":"no"');

    await click("Send to GitHub");
    await flush();

    expect(github.githubSubmitReport).toHaveBeenCalledTimes(1);
    const [firstTitle, firstBody] = github.githubSubmitReport.mock.calls[0] as [string, string];
    expect(firstBody).toBe(initialDraft);
    expect(screen.getByRole("alert").textContent).toContain("may already have received");
    expect(localStorage.getItem("perihub.testHistory")).toBeNull();
    expect(draftText()).toBe(initialDraft);

    // No automatic retry while waiting for resend delay.
    await vi.advanceTimersByTimeAsync(2000);
    expect(github.githubSubmitReport).toHaveBeenCalledTimes(1);

    // Manual retry with rapid double-click sends the identical payload once and records history only on success.
    const retryBtn = screen.getByRole("button", { name: "Send again" }) as HTMLButtonElement;
    expect(retryBtn.disabled).toBe(false);
    retryBtn.click();
    retryBtn.click();
    await flush();

    expect(github.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(github.githubSubmitReport).toHaveBeenLastCalledWith(firstTitle, firstBody);
    expect(screen.getByRole("button", { name: "Open issue #78" })).toBeTruthy();
    expect(localStorage.getItem("perihub.testHistory")).not.toBeNull();
  });

  it("lets the user go back and edit answers after a temporary network failure before sending again", async () => {
    github.githubSubmitReport
      .mockRejectedValueOnce({ code: "network", detail: "connection reset" })
      .mockResolvedValueOnce({ number: 79, url: "https://github.com/hex-dump/perihub/issues/79", commented: false });

    render(TestWizard, { props: { status: status() } });
    await flush();
    await fireEvent.click(screen.getByRole("radio", { name: /ASUS ROG Keris/ }));
    await click("Next");
    await flush();
    await click(/Check what PeriHub read/);
    await answer(/800 DPI in use/, "Yes");
    await click("Next");
    await flush();

    await click("Send to GitHub");
    await flush();
    await vi.advanceTimersByTimeAsync(2000);
    expect(github.githubSubmitReport).toHaveBeenCalledTimes(1);

    // Go back, confirm the previous answer is preserved, edit another answer, and return to review.
    await click("Back");
    await click(/Check what PeriHub read/);
    const dpiYes = within(screen.getByRole("group", { name: /800 DPI in use/ })).getByRole("button", { name: "Yes" });
    expect(dpiYes.getAttribute("aria-pressed")).toBe("true");
    await answer(/1000 Hz/, "Yes");
    await click("Next");
    await flush();

    const updatedDraft = draftText();
    expect(updatedDraft).toContain('"dpi":"yes"');
    expect(updatedDraft).toContain('"polling":"yes"');
    expect(github.githubSubmitReport).toHaveBeenCalledTimes(1);

    await click("Send to GitHub");
    await flush();
    expect(github.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(github.githubSubmitReport.mock.calls[1][1]).toBe(updatedDraft);
    expect(screen.getByRole("button", { name: "Open issue #79" })).toBeTruthy();
  });
});
