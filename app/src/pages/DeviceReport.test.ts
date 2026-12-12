import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  devicesForReport: vi.fn(),
  usbRecordInfo: vi.fn(),
  appSettings: vi.fn(),
  openTestForm: vi.fn(),
  githubStatus: vi.fn(),
  githubCreateIssue: vi.fn(),
  githubSignInStart: vi.fn(),
  githubSignInWait: vi.fn(),
  githubSignInCancel: vi.fn(),
  githubOpen: vi.fn(),
  githubOpenIssue: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.12.0" }));

import type { ReportDevice } from "../lib/api";
import DeviceReport from "./DeviceReport.svelte";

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

beforeEach(() => {
  vi.clearAllMocks();
  api.devicesForReport.mockResolvedValue([keyboard]);
  api.usbRecordInfo.mockRejectedValue("no recorder");
  api.appSettings.mockResolvedValue({ system: "linux x86_64", build: null, config_dir: "/home/ann/.config/perihub", log_dir: "/home/ann/.local/state/perihub" });
  api.openTestForm.mockResolvedValue(undefined);
  api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
  api.githubCreateIssue.mockResolvedValue({ number: 400, url: "https://github.com/hex-dump/perihub/issues/400" });
  api.githubSignInCancel.mockResolvedValue(undefined);
});
afterEach(cleanup);

const request = () => screen.getByRole("button", { name: "Request support" });

describe("Send a report for your device", () => {
  it("shows the whole request, then sends it to GitHub, the form staying as the second choice", async () => {
    render(DeviceReport, { props: { alone: false, shown: [] } });
    await waitFor(() => expect((request() as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(request());
    await waitFor(() => expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy());
    const shown = document.querySelector("pre")!.textContent!;
    expect(shown).toContain("### What PeriHub saw");
    expect(shown).toContain("Raw descriptors (hex):");
    expect(shown).toContain("### Operating system\n\nLinux");
    await fireEvent.click(screen.getByRole("button", { name: "Send to GitHub" }));
    await waitFor(() => expect(api.githubCreateIssue).toHaveBeenCalled());
    const [title, body] = api.githubCreateIssue.mock.calls[0] as [string, string];
    expect(title).toBe("Device request: SONiX USB Keyboard");
    expect(body).toBe(shown);
    expect(api.openTestForm).not.toHaveBeenCalled();
    await waitFor(() => expect(document.body.textContent).toContain("issue #400 is on GitHub"));
  });

  it("opens the form instead when asked", async () => {
    render(DeviceReport, { props: { alone: false, shown: [] } });
    await waitFor(() => expect((request() as HTMLButtonElement).disabled).toBe(false));
    await fireEvent.click(request());
    await waitFor(() => expect(screen.getByRole("button", { name: "Open the form instead" })).toBeTruthy());
    await fireEvent.click(screen.getByRole("button", { name: "Open the form instead" }));
    await waitFor(() => expect(api.openTestForm).toHaveBeenCalled());
    expect(api.openTestForm.mock.calls[0][0]).toContain("template=device_request.yml");
    expect(api.githubCreateIssue).not.toHaveBeenCalled();
  });

  it("opens the form at once in a build without the GitHub App, as before", async () => {
    api.githubStatus.mockResolvedValue({ configured: false, signed_in: false, remembered: false });
    render(DeviceReport, { props: { alone: false, shown: [] } });
    await waitFor(() => expect((request() as HTMLButtonElement).disabled).toBe(false));
    await new Promise((r) => setTimeout(r, 0));
    await fireEvent.click(request());
    await waitFor(() => expect(api.openTestForm).toHaveBeenCalled());
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });
});
