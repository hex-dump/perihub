import { t } from "./i18n/index.svelte";
import { api, errorText, type PackageKind, type UpdateInfo, type UpdateProgress } from "./api";

const DISMISSED_KEY = "perihub.updateNoticeDismissed";

/** The version whose notice was closed (kept, so that it does not come back at every start). */
function dismissedVersion(): string | null {
  try {
    return localStorage.getItem(DISMISSED_KEY);
  } catch {
    return null;
  }
}

/** Update state, shared by the sidebar and the settings page. */
export const updates = $state({
  available: null as UpdateInfo | null,
  checking: false,
  installing: false,
  /** A check finished in this session (to say "up to date"). */
  checked: false,
  error: null as string | null,
  /** The download of the installer, which starts as soon as an update is found. */
  progress: null as UpdateProgress | null,
  /** The version an update just installed, until the message is closed. */
  installed: null as string | null,
  /** The version whose "new version" notice (Linux copies that cannot update themselves) was closed. */
  dismissed: dismissedVersion(),
});

/** The release page is where the files of a version are; the notice names the one to take. */
const NOTICE_MESSAGES = {
  deb: "shell.updateNotice.deb",
  rpm: "shell.updateNotice.rpm",
  appimage: "shell.updateNotice.appimage",
  flatpak: "shell.updateNotice.flatpak",
} as const;

/** The file of a release that replaces this install, as the release lists it (see tools/release.py). */
export function noticeFile(kind: PackageKind, version: string): string {
  switch (kind) {
    case "deb":
      return `PeriHub_${version}_amd64.deb`;
    case "rpm":
      return `PeriHub-${version}-1.x86_64.rpm`;
    case "appimage":
      return `PeriHub_${version}_amd64.AppImage`;
    case "flatpak":
      return `PeriHub_${version}_x86_64.flatpak`;
  }
}

/** What the notice says about the new version, for the way this copy was installed. */
export function noticeText(kind: PackageKind, version: string): string {
  return t(NOTICE_MESSAGES[kind], { file: noticeFile(kind, version) });
}

/** What the notice says about the udev rules: a package installs them, the AppImage and the Flatpak do not. */
export function noticeUdevText(kind: PackageKind): string {
  return t(kind === "deb" || kind === "rpm" ? "shell.updateNotice.udevPackage" : "shell.updateNotice.udevManual");
}

/** The update found by the last check, when it is only a notice and was not closed. */
export function openNotice(): UpdateInfo | null {
  const found = updates.available;
  return found?.notice && updates.dismissed !== found.version ? found : null;
}

/** Closes the notice of a version; a newer version brings it back. */
export function dismissNotice(version: string) {
  updates.dismissed = version;
  try {
    localStorage.setItem(DISMISSED_KEY, version);
  } catch {
    /* storage unavailable: it comes back at the next start */
  }
}

/** What the update button says while it works. */
export function installingText(progress: UpdateProgress | null): string {
  if (!progress) return t("shell.update.starting");
  if (!progress.total) return t("shell.update.downloading");
  if (progress.received < progress.total) {
    return t("shell.update.downloadingPercent", { percent: Math.floor((progress.received * 100) / progress.total) });
  }
  return t("shell.update.installing");
}

/** What happens once the installer starts: there is no installer window. */
export function installNote(): string {
  return t("shell.update.installNote");
}


export async function checkForUpdate() {
  if (updates.checking || updates.installing) return;
  updates.checking = true;
  updates.error = null;
  try {
    updates.available = await api.checkUpdate();
    updates.checked = true;
  } catch (e) {
    updates.error = errorText(e);
  } finally {
    updates.checking = false;
  }
}

/** Runs the installer, downloading it first if needed: PeriHub closes and the new version starts. */
export async function installUpdate() {
  updates.installing = true;
  updates.error = null;
  try {
    await api.installUpdate();
  } catch (e) {
    updates.error = errorText(e);
    updates.installing = false;
  }
}
