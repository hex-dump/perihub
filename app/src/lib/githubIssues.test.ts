import { beforeEach, describe, expect, it } from "vitest";
import { GITHUB_ISSUES_KEY, lastIssue, parseIssueNumber, rememberIssue } from "./githubIssues";

beforeEach(() => {
  localStorage.clear();
});

describe("githubIssues", () => {
  it("parses positive issue numbers with or without leading #", () => {
    expect(parseIssueNumber("42")).toBe(42);
    expect(parseIssueNumber("#42")).toBe(42);
    expect(parseIssueNumber("  #512  ")).toBe(512);
    expect(parseIssueNumber("0")).toBeNull();
    expect(parseIssueNumber("#0")).toBeNull();
    expect(parseIssueNumber("-5")).toBeNull();
    expect(parseIssueNumber("12a")).toBeNull();
    expect(parseIssueNumber("12.3")).toBeNull();
    expect(parseIssueNumber("")).toBeNull();
    expect(parseIssueNumber("   ")).toBeNull();
  });

  it("remembers and retrieves the last issue per device key", () => {
    expect(lastIssue("0b05:195c")).toBeNull();
    rememberIssue("0b05:195c", { number: 312, url: "https://github.com/hex-dump/perihub/issues/312" }, 1000);
    expect(lastIssue("0b05:195c")).toEqual({
      number: 312,
      url: "https://github.com/hex-dump/perihub/issues/312",
      at: 1000,
    });
    expect(lastIssue("046d:c08b")).toBeNull();
    // Overwrites with newer issue for the same device without losing others.
    rememberIssue("046d:c08b", { number: 400, url: "https://github.com/hex-dump/perihub/issues/400" }, 2000);
    rememberIssue("0b05:195c", { number: 350, url: "https://github.com/hex-dump/perihub/issues/350#issuecomment-1" }, 3000);
    expect(lastIssue("0b05:195c")?.number).toBe(350);
    expect(lastIssue("046d:c08b")?.number).toBe(400);
  });

  it("handles corrupted storage and invalid inputs safely", () => {
    localStorage.setItem(GITHUB_ISSUES_KEY, "{not json");
    expect(lastIssue("0b05:195c")).toBeNull();
    rememberIssue("", { number: 12, url: "https://github.com/hex-dump/perihub/issues/12" });
    rememberIssue("0b05:195c", { number: 0, url: "https://github.com/hex-dump/perihub/issues/0" });
    expect(lastIssue("0b05:195c")).toBeNull();
    localStorage.setItem(GITHUB_ISSUES_KEY, JSON.stringify({ "0b05:195c": { number: -1, url: "x", at: 1 } }));
    expect(lastIssue("0b05:195c")).toBeNull();
  });
});
