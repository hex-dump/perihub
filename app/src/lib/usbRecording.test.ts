import { describe, expect, it } from "vitest";
import type { ReportDevice, UsbRecordSummary } from "./api";
import {
  autoIncludesRecording,
  capabilities,
  isDiagnosticQuality,
  MAX_STEP,
  partialReason,
  putBackStep,
  recordingSteps,
  stepName,
} from "./usbRecording";
import { MAX_BOX, MAX_URL, RECORDING_HEADING, SHORTENED, SHORTENED_ATTACH, deviceDetails, deviceRequestLink, fitsInBox } from "./testReport";

const device: ReportDevice = {
  vendor_id: 0x1234,
  product_id: 0x00ab,
  manufacturer: "Maker",
  product: "Maker Pro Mouse",
  bus: "USB",
  collections: [{ interface: 1, usage_page: 0xff00, usage: 0x01 }],
  release: 0x0114,
  usb_interfaces: 2,
  descriptors: [{ interface: 1, hex: "0600ff0901a101".repeat(40), collections: null }],
  feature_reports: null,
};

describe("the steps of a recording", () => {
  it("follow the boxes in the form's order, then each line of something else, then putting back", () => {
    expect(recordingSteps(["lighting", "dpi"], "  Debounce time \n\n Lift-off distance")).toEqual([
      capabilities()[0].step,
      capabilities()[2].step,
      "Debounce time",
      "Lift-off distance",
      putBackStep(),
    ]);
  });

  it("are none when nothing is ticked or written", () => {
    expect(recordingSteps([], "  ")).toEqual([]);
  });

  it("are named by their first words and the user's note, kept short", () => {
    expect(stepName(capabilities()[0].step, " 800 to 1600 ")).toBe("DPI (800 to 1600)");
    expect(stepName(putBackStep(), "")).toBe(putBackStep());
    expect(stepName("x", "y".repeat(500)).length).toBeLessThanOrEqual(MAX_STEP + 4);
    expect(recordingSteps([], "z".repeat(500))[0].length).toBe(MAX_STEP);
  });
});

describe("a recording in the device request", () => {
  const recording = "USB recording of 1234:00ab (usbmon, bus 1 address 7)\nStep 1: DPI (at 0.0 s)\n   +0.002 → SET_REPORT output id 10 if1: 10ff001a00005a";

  it("comes last in the details, under its heading", () => {
    const details = deviceDetails(device, "0.9.6", "linux x86_64", true, recording);
    expect(details.endsWith(RECORDING_HEADING + "\n" + recording)).toBe(true);
    expect(deviceDetails(device, "0.9.6", "linux x86_64")).not.toContain(RECORDING_HEADING);
  });

  it("goes whole into a link that has room for it", () => {
    const { url, shortened } = deviceRequestLink({ ...device, descriptors: [] }, "0.9.6", "linux x86_64", recording);
    expect(shortened).toBe(false);
    expect(new URL(url).searchParams.get("details")).toContain("SET_REPORT output id 10 if1: 10ff001a00005a");
  });

  it("is cut from its end when the link is too long, and says so", () => {
    const long = recording + "\n" + Array.from({ length: 400 }, (_, k) => `   +${k}.000 ← in ep82 if1: 11ff${k}`).join("\n");
    const { url, shortened } = deviceRequestLink(device, "0.9.6", "linux x86_64", long);
    expect(shortened).toBe(true);
    expect(url.length).toBeLessThanOrEqual(MAX_URL);
    const details = new URL(url).searchParams.get("details")!;
    expect(details).toContain(RECORDING_HEADING);
    expect(details.endsWith(SHORTENED)).toBe(true);
    // The details before the recording are all there: only the recording's end went.
    expect(details).toContain("USB ID: 1234:00ab");
  });

  it("says to attach a file when the whole report is too long for one box on GitHub", () => {
    const long = recording + "\n" + Array.from({ length: 400 }, (_, k) => `   +${k}.000 ← in ep82 if1: 11ff${k}`).join("\n");
    const note = (attach: boolean) => new URL(deviceRequestLink(device, "0.9.6", "linux x86_64", long, attach).url).searchParams.get("details")!;
    expect(note(false).endsWith(SHORTENED)).toBe(true);
    expect(note(true).endsWith(SHORTENED_ATTACH)).toBe(true);
    expect(note(true)).not.toContain(SHORTENED);
    expect(fitsInBox("x".repeat(MAX_BOX))).toBe(true);
    expect(fitsInBox("x".repeat(MAX_BOX + 1))).toBe(false);
    expect(MAX_BOX).toBeLessThan(65536);
  });

  it("is the first thing a long link drops: recording, then raw descriptors, then feature reports, then the end", () => {
    const rec = recording + "\n" + Array.from({ length: 400 }, (_, k) => `   +${k}.000 ← in ep82 if1: 11ff${k}`).join("\n");
    const details = (d: ReportDevice, r: string | null) => new URL(deviceRequestLink(d, "0.9.6", "linux x86_64", r).url).searchParams.get("details")!;
    const features = { interface: 1, outcome: "read" as const, reports: [{ id: 5, length: 3, hex: "050a0b" }] };
    const base = { ...device, feature_reports: [features] };
    // 1. Raw descriptors and feature reports fit: only the recording is cut.
    const first = details(base, rec);
    expect(first).toContain(RECORDING_HEADING);
    expect(first).toContain("0600ff0901a101".repeat(40));
    expect(first).toContain("id 05 (3 bytes): 050a0b");
    // 2. The raw descriptors are too long even without the recording: recording and raw go, features stay.
    const big = { ...base, descriptors: [{ ...device.descriptors[0], hex: "05".repeat(4200) }] };
    const second = details(big, rec);
    expect(second).not.toContain(RECORDING_HEADING);
    expect(second).not.toContain("05".repeat(4200));
    expect(second).toContain("id 05 (3 bytes): 050a0b");
    // 3. The feature reports too: they go as well, and the rest of the details stays.
    const huge = { ...big, feature_reports: [{ interface: 1, outcome: "read" as const, reports: Array.from({ length: 32 }, (_, i) => ({ id: i + 1, length: 200, hex: "ab".repeat(200) })) }] };
    const third = details(huge, rec);
    expect(third).not.toContain(RECORDING_HEADING);
    expect(third).toContain("Feature reports (read only):\n  left out of the link: use Copy report");
    expect(third).toContain("USB ID: 1234:00ab");
    // Copy report has all of it.
    const all = deviceDetails(huge, "0.9.6", "linux x86_64", true, rec);
    expect(all).toContain("05".repeat(4200));
    expect(all).toContain("ab".repeat(200));
    expect(all).toContain(RECORDING_HEADING);
  });
});

describe("recording quality helpers", () => {
  const base: UsbRecordSummary = {
    quality: "captured",
    found: true,
    transfers: 4,
    truncated: false,
    enumeration_transfers: 1,
    read_only_transfers: 0,
    useful_transfers: 3,
    useful_ok_transfers: 3,
    useful_in_steps: 3,
    steps: [{ name: "DPI", transfers: 3, useful: 3 }],
  };

  it("auto-includes only non-truncated captured recordings", () => {
    expect(autoIncludesRecording(base)).toBe(true);
    expect(autoIncludesRecording({ ...base, truncated: true })).toBe(false);
    expect(autoIncludesRecording({ ...base, quality: "partial" })).toBe(false);
    expect(autoIncludesRecording({ ...base, quality: "device_not_found", found: false, transfers: 0 })).toBe(false);
    expect(autoIncludesRecording({ ...base, quality: "empty", transfers: 0 })).toBe(false);
    expect(autoIncludesRecording({ ...base, quality: "enumeration_only", useful_transfers: 0, useful_ok_transfers: 0, useful_in_steps: 0 })).toBe(false);
    expect(autoIncludesRecording(undefined)).toBe(false);
  });

  it("identifies diagnostic-only qualities", () => {
    expect(isDiagnosticQuality("device_not_found")).toBe(true);
    expect(isDiagnosticQuality("empty")).toBe(true);
    expect(isDiagnosticQuality("enumeration_only")).toBe(true);
    expect(isDiagnosticQuality("partial")).toBe(false);
    expect(isDiagnosticQuality("captured")).toBe(false);
  });

  it("distinguishes truncated partial from non-truncated partial reasons", () => {
    expect(partialReason({ ...base, quality: "partial", truncated: true })).toBe("truncated");
    expect(partialReason({ ...base, quality: "partial", read_only_transfers: 2, useful_transfers: 0, useful_ok_transfers: 0, useful_in_steps: 0 })).toBe("read_only");
    expect(partialReason({ ...base, quality: "partial", useful_transfers: 2, useful_ok_transfers: 0, useful_in_steps: 0 })).toBe("failed_only");
    expect(partialReason({ ...base, quality: "partial", useful_transfers: 2, useful_ok_transfers: 2, useful_in_steps: 0 })).toBe("before_steps");
  });
});
