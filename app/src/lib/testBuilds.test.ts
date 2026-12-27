import { describe, expect, it } from "vitest";
import type { DeviceStatus } from "./api";
import {
  assetKindLabelKey,
  connectedUsbIds,
  filterBuilds,
  formatBuildDate,
  formatBytes,
  matchingUsbIds,
  recommendedAsset,
  visibleAssets,
  type TestBuildEntry,
} from "./testBuilds";

const emptyStatus = (): DeviceStatus => ({
  keyboard: null,
  mouse: null,
  keyboard_error: null,
  mouse_error: null,
  mouse_asleep: null,
  unsupported_keyboard: null,
  conflicts: [],
  g300: null,
  g300_error: null,
  corsair: [],
  corsair_error: null,
  peripherals: [],
  peripheral_error: null,
  qmk: [],
  receivers: [],
  logitech_programs: [],
  sandboxed: false,
  scanned: true,
});

const builds: TestBuildEntry[] = [
  {
    branch: "test/asus-miku-509",
    commit: "1111111abcdef",
    built_at: "2026-12-25T10:00:00Z",
    issues: [509],
    usb_ids: ["0b05:1c56", "0b05:1c57"],
    run_url: "https://github.com/hex-dump/perihub/actions/runs/1",
    assets: [
      { name: "win.exe", kind: "windows-nsis", url: "u1", size: 1000, sha256: "a".repeat(64) },
      { name: "lin.AppImage", kind: "linux-appimage", url: "u2", size: 2000, sha256: "b".repeat(64) },
      { name: "lin.deb", kind: "linux-deb", url: "u3", size: 3000, sha256: "c".repeat(64) },
      { name: "lin.flatpak", kind: "linux-flatpak", url: "u4", size: 4000, sha256: "d".repeat(64) },
    ],
  },
  {
    branch: "test/corsair-k70-508",
    commit: "2222222abcdef",
    built_at: "2026-12-26T12:00:00Z",
    issues: [508, 490],
    usb_ids: ["1b1c:2b14"],
    run_url: "https://github.com/hex-dump/perihub/actions/runs/2",
    assets: [{ name: "k70.exe", kind: "windows-nsis", url: "u5", size: 5000, sha256: "e".repeat(64) }],
  },
];

describe("testBuilds helpers", () => {
  it("extracts connected USB IDs across device collections and unknown devices", () => {
    const status = emptyStatus();
    status.corsair = [{ product_id: 0x2b14, receiver: 0x1b00 } as DeviceStatus["corsair"][number]];
    status.peripherals = [{ key: "0B05:1C56" } as DeviceStatus["peripherals"][number]];
    status.receivers = [{ product_id: 0xc547 } as DeviceStatus["receivers"][number]];
    const unknown = [{ vendor_id: 0x320f, product_id: 0x511b } as Parameters<typeof connectedUsbIds>[1] extends (infer U)[] | undefined ? U : never];
    const ids = connectedUsbIds(status, unknown);
    expect([...ids].sort()).toEqual(["046d:c547", "0b05:1c56", "1b1c:1b00", "1b1c:2b14", "320f:511b"]);
    expect(matchingUsbIds(builds[0], ids)).toEqual(["0b05:1c56"]);
  });

  it("filters by issue number, branch, and USB ID, putting connected matches first", () => {
    const connected = new Set(["0b05:1c56"]);
    expect(filterBuilds(builds, "", connected).map((b) => b.branch)).toEqual([
      "test/asus-miku-509",
      "test/corsair-k70-508",
    ]);
    expect(filterBuilds(builds, "#508", new Set()).map((b) => b.branch)).toEqual(["test/corsair-k70-508"]);
    expect(filterBuilds(builds, "490", new Set()).map((b) => b.branch)).toEqual(["test/corsair-k70-508"]);
    expect(filterBuilds(builds, "miku", new Set()).map((b) => b.branch)).toEqual(["test/asus-miku-509"]);
    expect(filterBuilds(builds, "1b1c:2b14", new Set()).map((b) => b.branch)).toEqual(["test/corsair-k70-508"]);
    expect(filterBuilds(builds, "#999", new Set())).toEqual([]);
  });

  it("picks recommended and visible assets per OS and package kind", () => {
    expect(recommendedAsset(builds[0], { os: "windows", package_kind: null, flatpak: false })?.kind).toBe("windows-nsis");
    expect(visibleAssets(builds[0], { os: "windows", package_kind: null, flatpak: false }).map((a) => a.kind)).toEqual(["windows-nsis"]);
    expect(recommendedAsset(builds[0], { os: "linux", package_kind: "deb", flatpak: false })?.kind).toBe("linux-deb");
    expect(visibleAssets(builds[0], { os: "linux", package_kind: "deb", flatpak: false }).map((a) => a.kind)).toEqual([
      "linux-deb",
      "linux-appimage",
      "linux-flatpak",
    ]);
    expect(recommendedAsset(builds[0], { os: "linux", package_kind: "appimage", flatpak: false })?.kind).toBe("linux-appimage");
    expect(recommendedAsset(builds[0], { os: "linux", package_kind: null, flatpak: true })?.kind).toBe("linux-flatpak");
    expect(assetKindLabelKey("linux-flatpak")).toBe("settings.testBuilds.kind.flatpak");
  });

  it("formats byte sizes and UTC timestamps", () => {
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(12.4 * 1024 * 1024)).toBe("12.4 MB");
    expect(formatBuildDate("2026-12-26T12:34:56Z")).toBe("2026-12-26 12:34 UTC");
    expect(formatBuildDate("not-a-date")).toBe("not-a-date");
  });
});
