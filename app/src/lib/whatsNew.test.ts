import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { ReleaseNotes } from "./changelog";
import {
  LAST_SEEN_KEY,
  NEW_YEAR_LETTER_SEEN_KEY,
  NEW_YEAR_LETTER_VERSION,
  commitStartupDialog,
  compareVersions,
  isNewYearLetterDate,
  isNonStoreInstall,
  isOlderVersion,
  needsStoreCheckForNewYearLetter,
  notesToShow,
  peekStartupDialog,
} from "./whatsNew";

const notes: ReleaseNotes = { version: "0.9.5", date: "2026-11-19", summary: "S", sections: [] };
const notes021: ReleaseNotes = { version: "0.21.0", date: "2027-01-01", summary: "New year", sections: [] };
const jan1 = new Date(2027, 0, 1, 0, 0, 0, 0);
const jan5 = new Date(2027, 0, 5, 12, 0, 0, 0);
const jan10End = new Date(2027, 0, 10, 23, 59, 59, 999);
const dec31 = new Date(2026, 11, 31, 23, 59, 59, 999);
const jan11 = new Date(2027, 0, 11, 0, 0, 0, 0);

beforeEach(() => localStorage.clear());
afterEach(() => vi.restoreAllMocks());

describe("notesToShow", () => {
  it("shows nothing on a fresh install, only remembers the version", () => {
    expect(notesToShow("0.9.5", notes)).toBeNull();
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.9.5");
  });

  it("shows nothing for a version already seen", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.9.5");
    expect(notesToShow("0.9.5", notes)).toBeNull();
  });

  it("shows the notes once after a version change", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.9.4");
    expect(notesToShow("0.9.5", notes)).toBe(notes);
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.9.5");
    expect(notesToShow("0.9.5", notes)).toBeNull();
  });

  it("shows nothing when the version has no notes, and still remembers it", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.9.4");
    expect(notesToShow("0.9.6", notes)).toBeNull();
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.9.6");
    expect(notesToShow("0.9.6", null)).toBeNull();
  });

  it("shows nothing and does not fail when storage is unavailable", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(notesToShow("0.9.5", notes)).toBeNull();
    vi.restoreAllMocks();
    localStorage.setItem(LAST_SEEN_KEY, "0.9.4");
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("full");
    });
    expect(notesToShow("0.9.5", notes)).toBeNull();
  });
});

describe("version comparison and date window", () => {
  it("compares SemVer versions numerically and rejects invalid strings", () => {
    expect(isOlderVersion("0.20.0", "0.21.0")).toBe(true);
    expect(isOlderVersion("0.9.5", "0.21.0")).toBe(true);
    expect(isOlderVersion("0.21.0-rc.1", "0.21.0")).toBe(true);
    expect(isOlderVersion("0.21.0", "0.21.0")).toBe(false);
    expect(isOlderVersion("0.21.1", "0.21.0")).toBe(false);
    expect(isOlderVersion("0.22.0", "0.21.0")).toBe(false);
    expect(isOlderVersion("1.0.0", "0.21.0")).toBe(false);
    expect(isOlderVersion("", "0.21.0")).toBe(false);
    expect(isOlderVersion("not-a-version", "0.21.0")).toBe(false);
    expect(compareVersions("0.20.0", "0.20.0")).toBe(0);
    expect(compareVersions("bad", "0.21.0")).toBeNull();
  });

  it("matches local Jan 1 through Jan 10, 2027 inclusive", () => {
    expect(isNewYearLetterDate(dec31)).toBe(false);
    expect(isNewYearLetterDate(jan1)).toBe(true);
    expect(isNewYearLetterDate(jan5)).toBe(true);
    expect(isNewYearLetterDate(jan10End)).toBe(true);
    expect(isNewYearLetterDate(jan11)).toBe(false);
    expect(isNewYearLetterDate(new Date(2027, 1, 1, 12, 0, 0))).toBe(false);
    expect(isNewYearLetterDate(new Date(2028, 0, 1, 12, 0, 0))).toBe(false);
    expect(isNewYearLetterDate(new Date(Number.NaN))).toBe(false);
  });

  it("excludes Microsoft Store and fails closed when store detection is missing or unknown", () => {
    expect(isNonStoreInstall({ package_manager: null })).toBe(true);
    expect(isNonStoreInstall({ package_manager: "Scoop" })).toBe(true);
    expect(isNonStoreInstall({ package_manager: "Microsoft Store" })).toBe(false);
    expect(isNonStoreInstall({ package_manager: " microsoft store " })).toBe(false);
    expect(isNonStoreInstall(null)).toBe(false);
    expect(isNonStoreInstall(undefined)).toBe(false);
    expect(isNonStoreInstall({})).toBe(false);
    expect(isNonStoreInstall({ package_manager: undefined })).toBe(false);
  });
});

describe("commitStartupDialog and peekStartupDialog", () => {
  it("replaces automatic What's New once on update to exact 0.21.0 from an older version during Jan 1–10 2027", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.20.0");
    expect(needsStoreCheckForNewYearLetter(NEW_YEAR_LETTER_VERSION, jan1)).toBe(true);
    expect(peekStartupDialog("0.21.0", { available: notes021, now: jan1, nonStore: true })).toEqual({
      kind: "newYearLetter",
    });
    // peek does not mutate storage
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.20.0");
    expect(localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY)).toBeNull();

    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan1, nonStore: true })).toEqual({
      kind: "newYearLetter",
    });
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.21.0");
    expect(localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY)).toBe("1");

    // Second launch on 0.21.0 shows nothing
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true })).toEqual({ kind: "none" });
  });

  it("shows New Year letter even when release notes are absent", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.9.5");
    expect(commitStartupDialog("0.21.0", { available: null, now: jan10End, nonStore: true })).toEqual({
      kind: "newYearLetter",
    });
  });

  it("never shows on first install, only records version", () => {
    expect(needsStoreCheckForNewYearLetter("0.21.0", jan5)).toBe(false);
    expect(peekStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true })).toEqual({ kind: "none" });
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true })).toEqual({ kind: "none" });
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.21.0");
    expect(localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY)).toBeNull();
  });

  it("does not repeat New Year letter after downgrade then upgrade back to 0.21.0", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.20.0");
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan1, nonStore: true })).toEqual({
      kind: "newYearLetter",
    });
    // Downgrade to 0.20.0 updates LAST_SEEN_KEY but preserves NEW_YEAR_LETTER_SEEN_KEY
    expect(commitStartupDialog("0.20.0", { available: null, now: jan5, nonStore: true })).toEqual({ kind: "none" });
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.20.0");
    expect(localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY)).toBe("1");

    // Upgrade back to 0.21.0 during Jan 1–10 2027 must NOT show New Year letter again
    expect(needsStoreCheckForNewYearLetter("0.21.0", jan5)).toBe(false);
    const result = commitStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true });
    expect(result.kind).not.toBe("newYearLetter");
    expect(localStorage.getItem(LAST_SEEN_KEY)).toBe("0.21.0");
  });

  it("does not show New Year letter on downgrade to 0.21.0 from a newer version", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.22.0");
    expect(needsStoreCheckForNewYearLetter("0.21.0", jan5)).toBe(false);
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true })).toEqual({
      kind: "whatsNew",
      notes: notes021,
    });
    expect(localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY)).toBeNull();
  });

  it("falls back to automatic What's New outside Jan 1–10 2027 and for other versions", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.20.0");
    expect(commitStartupDialog("0.21.0", { available: notes021, now: dec31, nonStore: true })).toEqual({
      kind: "whatsNew",
      notes: notes021,
    });

    localStorage.clear();
    localStorage.setItem(LAST_SEEN_KEY, "0.20.0");
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan11, nonStore: true })).toEqual({
      kind: "whatsNew",
      notes: notes021,
    });

    localStorage.clear();
    localStorage.setItem(LAST_SEEN_KEY, "0.21.0");
    const notes0211: ReleaseNotes = { version: "0.21.1", date: "2027-01-05", summary: "Patch", sections: [] };
    expect(commitStartupDialog("0.21.1", { available: notes0211, now: jan5, nonStore: true })).toEqual({
      kind: "whatsNew",
      notes: notes0211,
    });
    expect(localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY)).toBeNull();
  });

  it("fails closed when nonStore is false or omitted (e.g. Microsoft Store or failed detection) and falls back to What's New", () => {
    localStorage.setItem(LAST_SEEN_KEY, "0.20.0");
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: false })).toEqual({
      kind: "whatsNew",
      notes: notes021,
    });
    expect(localStorage.getItem(NEW_YEAR_LETTER_SEEN_KEY)).toBeNull();

    localStorage.clear();
    localStorage.setItem(LAST_SEEN_KEY, "0.20.0");
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan5 })).toEqual({
      kind: "whatsNew",
      notes: notes021,
    });
  });

  it("skips showing any dialog on storage read or write errors", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    expect(needsStoreCheckForNewYearLetter("0.21.0", jan5)).toBe(false);
    expect(peekStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true })).toEqual({ kind: "none" });
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true })).toEqual({ kind: "none" });
    vi.restoreAllMocks();

    localStorage.setItem(LAST_SEEN_KEY, "0.20.0");
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan5, nonStore: true })).toEqual({ kind: "none" });
    expect(commitStartupDialog("0.21.0", { available: notes021, now: jan11, nonStore: true })).toEqual({ kind: "none" });
  });
});
