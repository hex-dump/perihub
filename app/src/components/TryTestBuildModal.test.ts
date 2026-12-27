import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DeviceStatus } from "../lib/api";

const api = vi.hoisted(() => ({
  testBuildsList: vi.fn(),
  testBuildsDownload: vi.fn(),
  testBuildsOpen: vi.fn(),
  testBuildsOpenRelease: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import TryTestBuildModal from "./TryTestBuildModal.svelte";

const emptyStatus: DeviceStatus = {
  keyboard: null,
  mouse: null,
  keyboard_error: null,
  mouse_error: null,
  mouse_asleep: null,
  unsupported_keyboard: null,
  conflicts: [],
  g300: null,
  g300_error: null,
  corsair: [{ product_id: 0x2b14, receiver: null } as DeviceStatus["corsair"][number]],
  corsair_error: null,
  peripherals: [],
  peripheral_error: null,
  qmk: [],
  receivers: [],
  logitech_programs: [],
  sandboxed: false,
  scanned: true,
};

const sampleList = {
  os: "windows",
  package_kind: null,
  store_packaged: false,
  flatpak: false,
  builds: [
    {
      branch: "test/k70-508",
      commit: "1111111abcdef",
      built_at: "2026-12-26T10:00:00Z",
      issues: [508],
      usb_ids: ["1b1c:2b14"],
      run_url: "https://github.com/hex-dump/perihub/actions/runs/1",
      assets: [
        {
          name: "perihub-test-k70-508-1111111-x64-setup.exe",
          kind: "windows-nsis",
          url: "https://github.com/hex-dump/perihub/releases/download/test-builds/perihub-test-k70-508-1111111-x64-setup.exe",
          size: 12 * 1024 * 1024,
          sha256: "a".repeat(64),
        },
      ],
    },
    {
      branch: "test/other-99",
      commit: "2222222abcdef",
      built_at: "2026-12-25T10:00:00Z",
      issues: [99],
      usb_ids: [],
      run_url: "https://github.com/hex-dump/perihub/actions/runs/2",
      assets: [
        {
          name: "perihub-test-other-99-2222222-x64-setup.exe",
          kind: "windows-nsis",
          url: "https://github.com/hex-dump/perihub/releases/download/test-builds/perihub-test-other-99-2222222-x64-setup.exe",
          size: 10 * 1024 * 1024,
          sha256: "b".repeat(64),
        },
      ],
    },
  ],
};

beforeEach(() => {
  vi.clearAllMocks();
  api.testBuildsList.mockResolvedValue(sampleList);
  api.testBuildsDownload.mockResolvedValue({
    path: "C:\\Users\\test\\Downloads\\perihub-test-k70-508-1111111-x64-setup.exe",
    filename: "perihub-test-k70-508-1111111-x64-setup.exe",
    sha256: "a".repeat(64),
  });
  api.testBuildsOpen.mockResolvedValue(undefined);
  api.testBuildsOpenRelease.mockResolvedValue(undefined);
});

afterEach(() => cleanup());

describe("TryTestBuildModal", () => {
  it("highlights matching devices, filters by issue, downloads and opens on click", async () => {
    const onclose = vi.fn();
    render(TryTestBuildModal, { props: { status: emptyStatus, onclose } });

    await screen.findByText("test/k70-508");
    expect(screen.getByText("Matches a connected device")).toBeTruthy();

    const search = screen.getByRole("searchbox");
    await fireEvent.input(search, { target: { value: "#508" } });
    expect(screen.queryByText("test/other-99")).toBeNull();
    expect(screen.getByText("test/k70-508")).toBeTruthy();

    await fireEvent.click(screen.getByRole("button", { name: "Download" }));
    await screen.findByText("SHA-256 verified");
    expect(api.testBuildsDownload).toHaveBeenCalledWith("test/k70-508", "perihub-test-k70-508-1111111-x64-setup.exe");

    await fireEvent.click(screen.getByRole("button", { name: "Open folder" }));
    expect(api.testBuildsOpen).toHaveBeenCalledWith(
      "C:\\Users\\test\\Downloads\\perihub-test-k70-508-1111111-x64-setup.exe",
      false,
    );

    await fireEvent.click(screen.getByRole("button", { name: "Run installer" }));
    expect(api.testBuildsOpen).toHaveBeenCalledWith(
      "C:\\Users\\test\\Downloads\\perihub-test-k70-508-1111111-x64-setup.exe",
      true,
    );

    await fireEvent.keyDown(window, { key: "Escape" });
    expect(onclose).toHaveBeenCalled();
  });

  it("shows empty state and retries after load error", async () => {
    api.testBuildsList
      .mockRejectedValueOnce("network down")
      .mockResolvedValueOnce({ ...sampleList, os: "linux", flatpak: true, builds: [] });

    render(TryTestBuildModal, { props: { status: emptyStatus, onclose: vi.fn() } });
    await screen.findByText(/network down/);

    await fireEvent.click(screen.getByRole("button", { name: "Retry" }));
    await waitFor(() => {
      expect(screen.getByText("There are no active test builds right now.")).toBeTruthy();
    });
    expect(screen.getByText(/Flatpak sandbox/)).toBeTruthy();
  });
});
