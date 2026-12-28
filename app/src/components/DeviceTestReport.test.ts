import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { WriteEntry } from "../lib/api";
import type { IssueDraft } from "../lib/githubSend";
import type { DeviceTestFields } from "../lib/testReport";

const api = vi.hoisted(() => ({
  appSettings: vi.fn(),
  writeLog: vi.fn(),
  openTestForm: vi.fn(),
}));
const copyText = vi.hoisted(() => vi.fn());
const githubSendProps = vi.hoisted(() => [] as Array<Record<string, unknown>>);

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("../lib/clipboard", () => ({ copyText }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.14.0" }));
vi.mock("./GithubSend.svelte", () => ({
  default: (anchor: Comment, props: Record<string, unknown>) => {
    githubSendProps.push({
      draft: props.draft,
      previewOpen: props.previewOpen,
      hasFallback: "fallback" in props && props.fallback !== undefined,
    });
    const el = document.createElement("div");
    el.dataset.testid = "github-send";
    const draft = props.draft as IssueDraft | null;
    el.textContent = draft ? `${draft.title}\n${draft.body}` : "";
    anchor.parentNode?.insertBefore(el, anchor);
  },
}));

import { splitMachineReport } from "../lib/machineReport";
import { readOnly } from "../lib/readOnly.svelte";
import DeviceTestReport from "./DeviceTestReport.svelte";
import { buildDeviceReportDraft, inferDeviceType } from "./testReportDraft";

const writes: WriteEntry[] = [
  { time: Date.UTC(2026, 0, 1, 12, 0, 0), device: "Corsair K70", kind: "led", data: "", bytes: 64, result: "ok" },
];

const corsairFields = (version: string, system: string, extra = ""): DeviceTestFields => ({
  model: "Corsair K70 RGB",
  usbId: "1b1c:1b13",
  connection: "USB cable",
  report: [
    `PeriHub ${version} on ${system}`,
    "Device: Corsair K70 RGB (keyboard), USB ID 1b1c:1b13",
    "Connection: USB cable",
    "Firmware: 3.08",
    ...(extra ? [extra] : []),
  ].join("\n"),
});

beforeEach(() => {
  vi.clearAllMocks();
  githubSendProps.length = 0;
  readOnly.on = false;
  api.appSettings.mockResolvedValue({
    system: "windows x86_64",
    build: null,
    config_dir: "C:\\Users\\Bob\\AppData\\Roaming\\perihub",
    log_dir: "C:\\Users\\Bob\\AppData\\Local\\perihub",
  });
  api.writeLog.mockResolvedValue(writes);
  api.openTestForm.mockResolvedValue(undefined);
  copyText.mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
});

describe("inferDeviceType", () => {
  it("infers Mouse, Keyboard, and Receiver from PeriHub reports", () => {
    expect(inferDeviceType("PeriHub 0.14.0\nMouse: Logitech G300, USB ID 046d:c246")).toBe("Mouse");
    expect(inferDeviceType("PeriHub 0.14.0\nDevice: Corsair K70 RGB (keyboard), USB ID 1b1c:1b13")).toBe("Keyboard");
    expect(inferDeviceType("PeriHub 0.14.0\nDevice: ASUS ROG Keris (mouse), USB ID 0b05:195c")).toBe("Mouse");
    expect(inferDeviceType("PeriHub 0.14.0\nReceiver: Logi Bolt receiver, USB ID 046d:c548\nKind: Trackball (5)")).toBe("Mouse");
    expect(inferDeviceType("PeriHub 0.14.0\nReceiver: Logi Bolt receiver, USB ID 046d:c548\nPaired device: none answered")).toBe("Receiver");
    expect(inferDeviceType("PeriHub 0.14.0\nDevice: Something (other)")).toBeNull();
  });
});

describe("buildDeviceReportDraft", () => {
  it("builds a full untruncated, redacted draft with Device model, USB ID and test headings", () => {
    const longTranscript = Array.from({ length: 400 }, (_, i) => `reply ${i}: 00 11 22 33 44 55`).join("\n");
    const fields = corsairFields("0.14.0", "windows x86_64", `Log path: C:\\Users\\Bob\\log.txt\n${longTranscript}`);
    const prepared = buildDeviceReportDraft(fields, "0.14.0", "windows x86_64", writes, false, ["Bob"]);

    expect(prepared.draft.form).toBe("test");
    expect(prepared.draft.title).toBe("Corsair K70 RGB test report");
    expect(prepared.draft.body).toContain("### Device model\n\nCorsair K70 RGB");
    expect(prepared.draft.body).toContain("### USB ID (vendor:product)\n\n1b1c:1b13");
    expect(prepared.draft.body).toContain("### Device type\n\nKeyboard");
    expect(prepared.draft.body).toContain("### Test report\n\n```text\n");
    expect(prepared.draft.body).toContain("### What is wrong or missing\n\n_No response_");
    expect(prepared.draft.body).toContain("reply 399: 00 11 22 33 44 55");
    expect(prepared.draft.body).toContain("Writes this session: 1 sent, 0 refused:");
    expect(prepared.draft.body).not.toContain("C:\\Users\\Bob\\");
    expect(prepared.draft.body).toContain("C:\\Users\\[user]\\log.txt");
    expect(prepared.copyText).not.toContain("C:\\Users\\Bob\\");

    const parsedDraft = splitMachineReport(prepared.draft.body);
    const parsedCopy = splitMachineReport(prepared.copyText);
    expect(parsedDraft.block).toBeTruthy();
    expect(parsedCopy.block).toBe(parsedDraft.block);
    expect(prepared.draft.body.endsWith(`\n\n${parsedDraft.block}`)).toBe(true);
    expect(prepared.draft.body.split("perihub:report").length).toBe(2);
    expect(JSON.parse(parsedDraft.block.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "1b1c:1b13",
      receiver: null,
      slot: null,
      kind: "keyboard",
      brand: "Corsair",
      name: "Corsair K70 RGB",
      connection: "usb",
      version: "0.14.0",
      build: null,
      os: "Windows",
      answers: {},
      checks: {},
    });
  });

  it("emits accurate transport, receiver, slot, and redacted fields across legacy device reports", () => {
    const corsairWireless: DeviceTestFields = {
      model: "Bob's Corsair DARK CORE serial: SN11223344",
      usbId: "1b1c:1b80",
      connection: "wireless receiver",
      report: [
        "PeriHub 0.14.0 (test build test/corsair@def5678) on linux x86_64",
        "Device: Corsair DARK CORE (mouse), USB ID 1b1c:1b80",
        "Connection: wireless receiver 1b1c:1ba6",
        "Firmware: 5.0",
      ].join("\n"),
    };
    const cw = buildDeviceReportDraft(
      corsairWireless,
      "0.14.0 (test build test/corsair@def5678)",
      "linux x86_64",
      writes,
      false,
      ["Bob"],
    );
    const cwBlock = splitMachineReport(cw.draft.body).block;
    expect(cwBlock).not.toContain("Bob");
    expect(cwBlock).not.toContain("SN11223344");
    expect(JSON.parse(cwBlock.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "1b1c:1b80",
      receiver: "1b1c:1ba6",
      slot: null,
      kind: "mouse",
      brand: "Corsair",
      name: "[user]'s Corsair DARK CORE serial: [id hidden]",
      connection: "receiver",
      version: "0.14.0",
      build: "test/corsair@def5678",
      os: "Linux",
      answers: {},
      checks: {},
    });

    const unopenedWireless: DeviceTestFields = {
      model: "Logitech G903 HERO",
      usbId: "046d:c539",
      connection: "LIGHTSPEED receiver 046d:c539, slot 2, wireless id 4087",
      report: [
        "PeriHub 0.14.0 on windows x86_64",
        "Mouse: G903 HERO (not opened)",
        "USB ID: 046d:c539",
        "Connection: LIGHTSPEED receiver 046d:c539, slot 2, wireless id 4087",
      ].join("\n"),
    };
    const uw = buildDeviceReportDraft(unopenedWireless, "0.14.0", "windows x86_64", writes, false, []);
    expect(JSON.parse(splitMachineReport(uw.draft.body).block.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "046d:4087",
      receiver: "046d:c539",
      slot: 2,
      kind: "mouse",
      brand: "Logitech",
      name: "Logitech G903 HERO",
      connection: "receiver",
      version: "0.14.0",
      build: null,
      os: "Windows",
      answers: {},
      checks: {},
    });

    const receiverPaired: DeviceTestFields = {
      model: "Logitech MX Master 3S",
      usbId: "046d:c548",
      connection: "Logi Bolt receiver",
      report: [
        "PeriHub 0.14.0 on linux x86_64",
        "Receiver: Logi Bolt receiver, USB ID 046d:c548",
        "Slot 1: MX Master 3S, HID++ 4.5",
        "Kind: Mouse (3)",
      ].join("\n"),
    };
    const rp = buildDeviceReportDraft(receiverPaired, "0.14.0", "linux x86_64", writes, false, []);
    expect(JSON.parse(splitMachineReport(rp.draft.body).block.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "046d:c548",
      receiver: "046d:c548",
      slot: 1,
      kind: "mouse",
      brand: "Logitech",
      name: "Logitech MX Master 3S",
      connection: "receiver",
      version: "0.14.0",
      build: null,
      os: "Linux",
      answers: {},
      checks: {},
    });

    const receiverOnly: DeviceTestFields = {
      model: "Logi Bolt receiver",
      usbId: "046d:c548",
      connection: "Logi Bolt receiver",
      report: [
        "PeriHub 0.14.0 on linux x86_64",
        "Receiver: Logi Bolt receiver, USB ID 046d:c548",
        "Paired device: none answered",
      ].join("\n"),
    };
    const ro = buildDeviceReportDraft(receiverOnly, "0.14.0", "linux x86_64", writes, false, []);
    expect(JSON.parse(splitMachineReport(ro.draft.body).block.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "046d:c548",
      receiver: "046d:c548",
      slot: null,
      kind: "receiver",
      brand: "Logitech",
      name: "Logi Bolt receiver",
      connection: "usb",
      version: "0.14.0",
      build: null,
      os: "Linux",
      answers: {},
      checks: {},
    });

    const directBt: DeviceTestFields = {
      model: "Logitech MX Anywhere 4",
      usbId: "046d:b099",
      connection: "Bluetooth connection",
      report: [
        "PeriHub 0.14.0 on linux x86_64",
        "Device: USB ID 046d:b099, on its Bluetooth connection (no receiver), read-only",
        "Device index ff: MX Anywhere 4, HID++ 4.5",
        "Kind: Mouse (3)",
      ].join("\n"),
    };
    const db = buildDeviceReportDraft(directBt, "0.14.0", "linux x86_64", writes, false, []);
    expect(JSON.parse(splitMachineReport(db.draft.body).block.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "046d:b099",
      receiver: null,
      slot: null,
      kind: "mouse",
      brand: "Logitech",
      name: "Logitech MX Anywhere 4",
      connection: "bluetooth",
      version: "0.14.0",
      build: null,
      os: "Linux",
      answers: {},
      checks: {},
    });
  });
});

describe("DeviceTestReport", () => {
  it("opens preview-first GithubSend without fallback or browser issue forms", async () => {
    render(DeviceTestReport, {
      props: {
        fields: (version, system) => corsairFields(version, system),
      },
    });

    const sendButton = screen.getByRole("button", { name: "Send test report" });
    await waitFor(() => expect(sendButton.hasAttribute("disabled")).toBe(false));
    expect(screen.queryByRole("button", { name: "Open test form" })).toBeNull();
    expect(screen.queryByTestId("github-send")).toBeNull();

    await fireEvent.click(sendButton);

    await waitFor(() => expect(screen.getByTestId("github-send")).toBeTruthy());
    expect(api.openTestForm).not.toHaveBeenCalled();
    expect(githubSendProps).toHaveLength(1);
    expect(githubSendProps[0].previewOpen).toBe(true);
    expect(githubSendProps[0].hasFallback).toBe(false);
    const draft = githubSendProps[0].draft as IssueDraft;
    expect(draft.title).toBe("Corsair K70 RGB test report");
    expect(draft.body).toContain("### Device model\n\nCorsair K70 RGB");
    expect(draft.body).toContain("### USB ID (vendor:product)\n\n1b1c:1b13");
    expect(draft.body).toContain("### Device type\n\nKeyboard");
  });

  it("handles missing appSettings gracefully and keeps local copy working", async () => {
    api.appSettings.mockRejectedValueOnce(new Error("settings unavailable"));
    render(DeviceTestReport, {
      props: {
        compact: true,
        fields: (version, system) => corsairFields(version, system),
      },
    });

    const copyButton = screen.getByRole("button", { name: "Copy test report" });
    await waitFor(() => expect(copyButton.hasAttribute("disabled")).toBe(false));

    await fireEvent.click(copyButton);
    await waitFor(() => expect(copyText).toHaveBeenCalledTimes(1));
    expect(copyText.mock.calls[0][0]).toContain("PeriHub 0.14.0 on unknown system");
    expect(api.openTestForm).not.toHaveBeenCalled();
  });
});
