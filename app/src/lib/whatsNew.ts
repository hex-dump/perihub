// "What's new": a dialog with the release notes of the version, once after each update. The version last
// seen is kept in the embedded browser's storage, as the other interface preferences are.
import notes from "virtual:perihub-release-notes";
import type { AppSettings } from "./api";
import type { ReleaseNotes } from "./changelog";

export const LAST_SEEN_KEY = "perihub.lastSeenVersion";
export const NEW_YEAR_LETTER_SEEN_KEY = "perihub.newYearLetter2027Seen";
export const NEW_YEAR_LETTER_VERSION = "0.21.0";

/** The release notes of this build, or null when its version has no section in CHANGELOG.md. */
export const currentNotes: ReleaseNotes | null = notes;

export type StartupDialog =
  | { kind: "none" }
  | { kind: "whatsNew"; notes: ReleaseNotes }
  | { kind: "newYearLetter" };

export interface StartupDialogOptions {
  available?: ReleaseNotes | null;
  now?: Date;
  /** Must be explicitly true (confirmed non-Microsoft-Store install); defaults to false (fail closed). */
  nonStore?: boolean;
}

interface ParsedVersion {
  major: number;
  minor: number;
  patch: number;
  prerelease: string[] | null;
}

const SEMVER = /^(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?$/;

function parseVersion(raw: string): ParsedVersion | null {
  const m = SEMVER.exec(raw.trim());
  if (!m) return null;
  return {
    major: Number(m[1]),
    minor: Number(m[2]),
    patch: Number(m[3]),
    prerelease: m[4] ? m[4].split(".") : null,
  };
}

function compareIdentifiers(a: string, b: string): number {
  const aNum = /^\d+$/.test(a);
  const bNum = /^\d+$/.test(b);
  if (aNum && bNum) return Number(a) - Number(b);
  if (aNum) return -1;
  if (bNum) return 1;
  return a < b ? -1 : a > b ? 1 : 0;
}

/** Compares two SemVer strings, or returns null when either cannot be parsed. */
export function compareVersions(a: string, b: string): number | null {
  const pa = parseVersion(a);
  const pb = parseVersion(b);
  if (!pa || !pb) return null;
  if (pa.major !== pb.major) return pa.major - pb.major;
  if (pa.minor !== pb.minor) return pa.minor - pb.minor;
  if (pa.patch !== pb.patch) return pa.patch - pb.patch;
  if (!pa.prerelease && !pb.prerelease) return 0;
  if (!pa.prerelease) return 1;
  if (!pb.prerelease) return -1;
  const len = Math.max(pa.prerelease.length, pb.prerelease.length);
  for (let i = 0; i < len; i++) {
    const ai = pa.prerelease[i];
    const bi = pb.prerelease[i];
    if (ai === undefined) return -1;
    if (bi === undefined) return 1;
    const cmp = compareIdentifiers(ai, bi);
    if (cmp !== 0) return cmp;
  }
  return 0;
}

/** True only when both versions are valid SemVer and `recorded` is strictly older than `target`. */
export function isOlderVersion(recorded: string, target: string): boolean {
  const cmp = compareVersions(recorded, target);
  return cmp !== null && cmp < 0;
}

/** Local Jan 1 through Jan 10, 2027 (inclusive). */
export function isNewYearLetterDate(now: Date = new Date()): boolean {
  if (Number.isNaN(now.getTime())) return false;
  return now.getFullYear() === 2027 && now.getMonth() === 0 && now.getDate() >= 1 && now.getDate() <= 10;
}

/**
 * Whether the installation is confirmed to be outside the Microsoft Store.
 * Fails closed when settings are missing, unreadable, or `package_manager` is unknown.
 */
export function isNonStoreInstall(settings: Partial<Pick<AppSettings, "package_manager">> | null | undefined): boolean {
  if (!settings || !("package_manager" in settings)) return false;
  const pm = settings.package_manager;
  if (pm === null) return true;
  if (typeof pm !== "string") return false;
  return pm.trim().toLowerCase() !== "microsoft store";
}

function readStorageState(): { ok: true; last: string | null; letterSeen: boolean } | { ok: false } {
  try {
    return {
      ok: true,
      last: localStorage.getItem(LAST_SEEN_KEY),
      letterSeen: localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY) !== null,
    };
  } catch {
    return { ok: false };
  }
}

function isNewYearLetterEligible(
  version: string,
  last: string | null,
  letterSeen: boolean,
  now: Date,
  nonStore: boolean,
): boolean {
  return (
    nonStore &&
    version === NEW_YEAR_LETTER_VERSION &&
    last !== null &&
    isOlderVersion(last, NEW_YEAR_LETTER_VERSION) &&
    isNewYearLetterDate(now) &&
    !letterSeen
  );
}

/** Read-only precheck: whether store detection is needed to decide on the New Year letter. */
export function needsStoreCheckForNewYearLetter(version: string, now: Date = new Date()): boolean {
  if (version !== NEW_YEAR_LETTER_VERSION || !isNewYearLetterDate(now)) return false;
  const state = readStorageState();
  if (!state.ok) return false;
  return isNewYearLetterEligible(version, state.last, state.letterSeen, now, true);
}

/** Read-only check of which automatic startup dialog would be shown, without modifying storage. */
export function peekStartupDialog(version: string, options: StartupDialogOptions = {}): StartupDialog {
  const available = options.available === undefined ? currentNotes : options.available;
  const now = options.now ?? new Date();
  const nonStore = options.nonStore ?? false;
  const state = readStorageState();
  if (!state.ok || state.last === null || state.last === version) return { kind: "none" };
  if (isNewYearLetterEligible(version, state.last, state.letterSeen, now, nonStore)) {
    return { kind: "newYearLetter" };
  }
  return available?.version === version ? { kind: "whatsNew", notes: available } : { kind: "none" };
}

/**
 * Decides and persists the automatic startup dialog for `version`.
 * Replaces automatic What's New once with the New Year letter on updates to exact 0.21.0
 * from an older recorded version during local Jan 1–10 2027 (non-Microsoft-Store only).
 * Skips showing any dialog when storage cannot be read or written.
 */
export function commitStartupDialog(version: string, options: StartupDialogOptions = {}): StartupDialog {
  const available = options.available === undefined ? currentNotes : options.available;
  const now = options.now ?? new Date();
  const nonStore = options.nonStore ?? false;
  const state = readStorageState();
  if (!state.ok || state.last === version) return { kind: "none" };

  if (state.last === null) {
    try {
      localStorage.setItem(LAST_SEEN_KEY, version);
    } catch {
      // Storage unavailable: skip silently.
    }
    return { kind: "none" };
  }

  if (isNewYearLetterEligible(version, state.last, state.letterSeen, now, nonStore)) {
    try {
      localStorage.setItem(NEW_YEAR_LETTER_SEEN_KEY, "1");
      localStorage.setItem(LAST_SEEN_KEY, version);
    } catch {
      return { kind: "none" };
    }
    return { kind: "newYearLetter" };
  }

  try {
    localStorage.setItem(LAST_SEEN_KEY, version);
  } catch {
    return { kind: "none" };
  }
  return available?.version === version ? { kind: "whatsNew", notes: available } : { kind: "none" };
}

/** The notes to show for `version` now, or null. Nothing is shown on a first start (the version is only
 * remembered), when this version was already seen, when it has no notes, or when storage is unavailable. */
export function notesToShow(version: string, available: ReleaseNotes | null = currentNotes): ReleaseNotes | null {
  let last: string | null;
  try {
    last = localStorage.getItem(LAST_SEEN_KEY);
    if (last === version) return null;
    localStorage.setItem(LAST_SEEN_KEY, version);
  } catch {
    return null;
  }
  if (last === null) return null;
  return available?.version === version ? available : null;
}
