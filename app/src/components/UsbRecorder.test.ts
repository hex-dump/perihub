import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  usbRecordStart: vi.fn(),
  usbRecordStop: vi.fn(),
  usbRecordCancel: vi.fn(),
  onUsbRecord: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import type { ReportDevice, UsbRecordProgress, UsbRecordSummary, UsbRecorderInfo } from "../lib/api";
import { putBackStep } from "../lib/usbRecording";
import UsbRecorder from "./UsbRecorder.svelte";

const device: ReportDevice = {
  vendor_id: 0x1234,
  product_id: 0x00ab,
  manufacturer: "Maker",
  product: "Maker Pro Mouse",
  bus: "USB",
  collections: [],
  release: null,
  usb_interfaces: null,
  descriptors: [],
    feature_reports: null,
};

const windows: UsbRecorderInfo = { available: true, reason: null, tool: "USBPcap", windows: true, leftover: false };

let send: (p: UsbRecordProgress) => void = () => {};
const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  vi.clearAllMocks();
  api.usbRecordStart.mockResolvedValue(undefined);
  api.usbRecordStop.mockResolvedValue(undefined);
  api.usbRecordCancel.mockResolvedValue(undefined);
  api.onUsbRecord.mockImplementation(async (handler: (p: UsbRecordProgress) => void) => {
    send = handler;
    return () => {};
  });
});

afterEach(cleanup);

function setup(info = windows) {
  const onrecorded = vi.fn();
  render(UsbRecorder, { device, info, onrecorded, onclose: vi.fn() });
  return onrecorded;
}

describe("Record the official software", () => {
  it("says what is installed and what is never recorded, and waits for consent and a step", async () => {
    setup();
    expect(screen.getByText(/for this recording only/)).toBeTruthy();
    expect(screen.getByText(/disconnect for a couple of seconds twice/)).toBeTruthy();
    expect(screen.getByText(/Never what you/)).toBeTruthy();
    const start = screen.getByRole("button", { name: "Start recording" }) as HTMLButtonElement;
    expect(start.disabled).toBe(true);
    await fireEvent.click(screen.getByLabelText("DPI"));
    expect(start.disabled).toBe(true);
    await fireEvent.click(screen.getByLabelText(/I understand that USBPcap is installed/));
    expect(start.disabled).toBe(false);
  });

  it("goes through the steps, marks when each one started, and hands over the text", async () => {
    const onrecorded = setup();
    await fireEvent.click(screen.getByLabelText("Lighting"));
    await fireEvent.click(screen.getByLabelText(/I understand/));
    await fireEvent.click(screen.getByRole("button", { name: "Start recording" }));
    await flush();
    expect(api.usbRecordStart).toHaveBeenCalledWith(device);
    send({ state: "status", text: "Installing USBPcap…" });
    await flush();
    expect(screen.getByText("Installing USBPcap…")).toBeTruthy();
    send({ state: "recording", text: "" });
    await flush();
    expect(screen.getByText("Step 1 of 2")).toBeTruthy();
    await fireEvent.input(screen.getByLabelText(/What you changed/), { target: { value: "Breathing" } });
    await fireEvent.click(screen.getByRole("button", { name: "Done, next step" }));
    expect(screen.getByText("Step 2 of 2")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Done, finish" }));
    await flush();
    const steps = api.usbRecordStop.mock.calls[0][0] as { at_ms: number; name: string }[];
    expect(steps.map((s) => s.name)).toEqual(["Lighting (Breathing)", putBackStep()]);
    expect(steps[0].at_ms).toBeLessThanOrEqual(steps[1].at_ms);
    send({ state: "cleanup", text: "USBPcap was removed: nothing of it is left." });
    send({
      state: "done",
      text: "USB recording of 1234:00ab",
      summary: {
        quality: "captured",
        found: true,
        transfers: 4,
        truncated: false,
        enumeration_transfers: 2,
        read_only_transfers: 0,
        useful_transfers: 2,
        useful_ok_transfers: 2,
        useful_in_steps: 2,
        steps: [
          { name: "Lighting (Breathing)", transfers: 2, useful: 2 },
          { name: putBackStep(), transfers: 0, useful: 0 },
        ],
      },
    });
    await flush();
    expect(onrecorded).toHaveBeenCalledWith("USB recording of 1234:00ab");
    expect(screen.getByText(/Possible device traffic was captured/)).toBeTruthy();
    expect(screen.getByText(/4 kept transfers \(2 possible device\/control\)/)).toBeTruthy();
    expect(screen.getByText(/Lighting \(Breathing\): 2 kept \(2 possible device\/control\)/)).toBeTruthy();
    expect(screen.getByText("USBPcap was removed: nothing of it is left.")).toBeTruthy();
  });

  async function finishWith(summary: UsbRecordSummary, text = "USB recording text") {
    const onrecorded = setup();
    await fireEvent.click(screen.getByLabelText("Lighting"));
    await fireEvent.click(screen.getByLabelText(/I understand/));
    await fireEvent.click(screen.getByRole("button", { name: "Start recording" }));
    await flush();
    send({ state: "recording", text: "" });
    await flush();
    await fireEvent.click(screen.getByRole("button", { name: "Done, next step" }));
    await fireEvent.click(screen.getByRole("button", { name: "Done, finish" }));
    await flush();
    send({ state: "done", text, summary });
    await flush();
    return onrecorded;
  }

  it("does not auto-include absent, empty, or enumeration-only recordings and offers retry or diagnostic-only", async () => {
    const cases: { summary: UsbRecordSummary; match: RegExp }[] = [
      {
        summary: {
          quality: "device_not_found",
          found: false,
          transfers: 0,
          truncated: false,
          enumeration_transfers: 0,
          read_only_transfers: 0,
          useful_transfers: 0,
          useful_ok_transfers: 0,
          useful_in_steps: 0,
          steps: [],
        },
        match: /device was not found/i,
      },
      {
        summary: {
          quality: "empty",
          found: true,
          transfers: 0,
          truncated: false,
          enumeration_transfers: 0,
          read_only_transfers: 0,
          useful_transfers: 0,
          useful_ok_transfers: 0,
          useful_in_steps: 0,
          steps: [{ name: "Lighting", transfers: 0, useful: 0 }],
        },
        match: /No device traffic was recorded/i,
      },
      {
        summary: {
          quality: "enumeration_only",
          found: true,
          transfers: 3,
          truncated: false,
          enumeration_transfers: 3,
          read_only_transfers: 0,
          useful_transfers: 0,
          useful_ok_transfers: 0,
          useful_in_steps: 0,
          steps: [{ name: "Lighting", transfers: 1, useful: 0 }],
        },
        match: /Only USB startup or ordinary keyboard LED traffic/i,
      },
    ];

    for (const { summary, match } of cases) {
      const onrecorded = await finishWith(summary, `log-${summary.quality}`);
      expect(onrecorded).not.toHaveBeenCalled();
      expect(screen.getByText(match)).toBeTruthy();
      expect(screen.getByRole("button", { name: "Record again" })).toBeTruthy();
      await fireEvent.click(screen.getByRole("button", { name: "Include as diagnostic only" }));
      expect(onrecorded).toHaveBeenCalledWith(`log-${summary.quality}`);
      expect(screen.getByText(/Included as a diagnostic log only/)).toBeTruthy();
      cleanup();
    }
  });

  it("distinguishes cut partial recordings from non-truncated partial recordings and requires review before including", async () => {
    // Cut short (truncated = true).
    const onCut = await finishWith(
      {
        quality: "partial",
        found: true,
        transfers: 120,
        truncated: true,
        enumeration_transfers: 2,
        read_only_transfers: 0,
        useful_transfers: 118,
        useful_ok_transfers: 118,
        useful_in_steps: 118,
        steps: [{ name: "Lighting", transfers: 118, useful: 118 }],
      },
      "cut-log"
    );
    expect(onCut).not.toHaveBeenCalled();
    expect(screen.getByText(/cut short because it became too large/i)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Include in request" }));
    expect(onCut).toHaveBeenCalledWith("cut-log");
    cleanup();

    // Not truncated, read-only GET_REPORT only (Example #361).
    const onReadOnly = await finishWith(
      {
        quality: "partial",
        found: true,
        transfers: 4,
        truncated: false,
        enumeration_transfers: 2,
        read_only_transfers: 2,
        useful_transfers: 0,
        useful_ok_transfers: 0,
        useful_in_steps: 0,
        steps: [{ name: "Lighting", transfers: 2, useful: 0 }],
      },
      "get-report-only-log"
    );
    expect(onReadOnly).not.toHaveBeenCalled();
    expect(screen.getByText(/not cut short, but it only captured read-only queries \(GET_REPORT\)/i)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Record again" }));
    expect(screen.getByRole("button", { name: "Start recording" })).toBeTruthy();
  });

  it("can be cancelled, and says why it cannot record here", async () => {
    setup();
    await fireEvent.click(screen.getByLabelText("DPI"));
    await fireEvent.click(screen.getByLabelText(/I understand/));
    await fireEvent.click(screen.getByRole("button", { name: "Start recording" }));
    await flush();
    send({ state: "recording", text: "" });
    await flush();
    await fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(api.usbRecordCancel).toHaveBeenCalled();
    send({ state: "cancelled", text: "" });
    await flush();
    expect(screen.getByText(/nothing was kept/)).toBeTruthy();
    cleanup();
    setup({ ...windows, windows: false, available: false, reason: "PeriHub runs as a Flatpak" });
    expect(screen.getByText(/not available here: PeriHub runs as a Flatpak/)).toBeTruthy();
  });
});
