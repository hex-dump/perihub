import type { DeviceStatus, PackageKind, ReportDevice } from "./api";
import type { MessageKey } from "./i18n/index.svelte";

export type TestBuildAssetKind = "windows-nsis" | "linux-appimage" | "linux-deb" | "linux-flatpak";

export interface TestBuildAsset {
  name: string;
  kind: TestBuildAssetKind;
  url: string;
  size: number;
  sha256: string;
}

export interface TestBuildEntry {
  branch: string;
  commit: string;
  built_at: string;
  issues: number[];
  usb_ids: string[];
  run_url: string;
  assets: TestBuildAsset[];
}

export interface TestBuildsList {
  builds: TestBuildEntry[];
  os: string;
  package_kind: PackageKind | null;
  store_packaged: boolean;
  flatpak: boolean;
}

export interface DownloadedTestBuild {
  path: string;
  filename: string;
  sha256: string;
}

export type TestBuildEnv = Pick<TestBuildsList, "os" | "package_kind" | "flatpak">;

const hex4 = (id: number) => id.toString(16).padStart(4, "0").toLowerCase();

const ASSET_KIND_LABELS: Record<TestBuildAssetKind, MessageKey> = {
  "windows-nsis": "settings.testBuilds.kind.windows",
  "linux-appimage": "settings.testBuilds.kind.appimage",
  "linux-deb": "settings.testBuilds.kind.deb",
  "linux-flatpak": "settings.testBuilds.kind.flatpak",
};

/** Translation key for a test build asset kind. */
export function assetKindLabelKey(kind: TestBuildAssetKind): MessageKey {
  return ASSET_KIND_LABELS[kind];
}

/** Normalized lowercase `vvvv:pppp` USB IDs of currently connected devices. */
export function connectedUsbIds(status: DeviceStatus, unknown: ReportDevice[] = []): Set<string> {
  const ids = new Set<string>();
  const add = (vid: number, pid: number) => ids.add(`${hex4(vid)}:${hex4(pid)}`);
  if (status.mouse) {
    add(0x046d, status.mouse.product_id);
    if (status.mouse.bluetooth != null) add(0x046d, status.mouse.bluetooth);
    if (status.mouse.link) add(0x046d, status.mouse.link.receiver_id);
  }
  for (const mouse of status.mouse_unopened ?? []) {
    add(0x046d, mouse.product_id);
    if (mouse.bluetooth != null) add(0x046d, mouse.bluetooth);
    if (mouse.link) add(0x046d, mouse.link.receiver_id);
  }
  if (status.g300) add(0x046d, status.g300.product_id);
  for (const corsair of status.corsair) {
    add(0x1b1c, corsair.product_id);
    if (corsair.receiver != null) add(0x1b1c, corsair.receiver);
  }
  for (const peripheral of status.peripherals) {
    ids.add(peripheral.key.toLowerCase());
  }
  for (const qmk of status.qmk) {
    ids.add(qmk.key.toLowerCase());
  }
  for (const receiver of status.receivers) {
    add(0x046d, receiver.product_id);
  }
  for (const device of unknown) {
    add(device.vendor_id, device.product_id);
  }
  return ids;
}

/** The USB IDs of `build` that match a connected device. */
export function matchingUsbIds(build: TestBuildEntry, connected: Set<string>): string[] {
  return build.usb_ids.filter((id) => connected.has(id.toLowerCase()));
}

function compareBuilds(a: TestBuildEntry, b: TestBuildEntry, connected: Set<string>): number {
  const aMatch = matchingUsbIds(a, connected).length > 0 ? 0 : 1;
  const bMatch = matchingUsbIds(b, connected).length > 0 ? 0 : 1;
  if (aMatch !== bMatch) return aMatch - bMatch;
  if (a.built_at !== b.built_at) return b.built_at.localeCompare(a.built_at);
  return a.branch.localeCompare(b.branch);
}

/** Filters active test builds by `#N` issue number, branch name, commit or USB ID, matching devices first. */
export function filterBuilds(builds: TestBuildEntry[], query: string, connected: Set<string>): TestBuildEntry[] {
  const q = query.trim().toLowerCase();
  const filtered = q
    ? builds.filter((build) => {
        if (/^#\d+$/.test(q)) {
          return build.issues.includes(Number(q.slice(1)));
        }
        if (/^\d+$/.test(q)) {
          const num = Number(q);
          if (build.issues.includes(num)) return true;
        }
        if (build.branch.toLowerCase().includes(q)) return true;
        if (build.commit.toLowerCase().includes(q)) return true;
        return build.usb_ids.some((id) => id.toLowerCase().includes(q));
      })
    : builds.slice();
  return filtered.sort((a, b) => compareBuilds(a, b, connected));
}

function preferredKinds(env: TestBuildEnv): TestBuildAssetKind[] {
  if (env.os === "windows") return ["windows-nsis"];
  if (env.os === "linux") {
    if (env.flatpak || env.package_kind === "flatpak") return ["linux-flatpak", "linux-appimage", "linux-deb"];
    if (env.package_kind === "deb") return ["linux-deb", "linux-appimage", "linux-flatpak"];
    return ["linux-appimage", "linux-deb", "linux-flatpak"];
  }
  return ["linux-appimage", "linux-deb", "linux-flatpak", "windows-nsis"];
}

/** The best matching asset for the current OS and install kind. */
export function recommendedAsset(build: TestBuildEntry, env: TestBuildEnv): TestBuildAsset | null {
  for (const kind of preferredKinds(env)) {
    const found = build.assets.find((asset) => asset.kind === kind);
    if (found) return found;
  }
  return null;
}

/** Assets relevant for the current OS, with the recommended one first. */
export function visibleAssets(build: TestBuildEntry, env: TestBuildEnv): TestBuildAsset[] {
  const order = preferredKinds(env);
  const rank = (kind: TestBuildAssetKind) => {
    const idx = order.indexOf(kind);
    return idx === -1 ? order.length : idx;
  };
  return build.assets.filter((asset) => order.includes(asset.kind)).sort((a, b) => rank(a.kind) - rank(b.kind));
}

/** Human-readable file size. */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "0 B";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(kb >= 100 ? 0 : 1)} KB`;
  const mb = kb / 1024;
  return `${mb.toFixed(mb >= 100 ? 0 : 1)} MB`;
}

/** Short UTC date-time string for a build timestamp. */
export function formatBuildDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toISOString().slice(0, 16).replace("T", " ") + " UTC";
}
