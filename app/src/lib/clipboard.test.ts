import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const copy = vi.hoisted(() => vi.fn());
vi.mock("./api", () => ({ api: { copyText: copy } }));

import { copyText } from "./clipboard";

const writeText = vi.fn();

beforeEach(() => {
  vi.clearAllMocks();
  Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
});

afterEach(() => vi.restoreAllMocks());

describe("copyText", () => {
  // Issue #40: WebKitGTK refuses the browser's clipboard (NotAllowedError) on some Linux setups.
  it("uses PeriHub's own command first, so that WebKitGTK's refusal does not matter", async () => {
    copy.mockResolvedValue(undefined);
    writeText.mockRejectedValue(new DOMException("The request is not allowed by the user agent", "NotAllowedError"));
    await copyText("the report");
    expect(copy).toHaveBeenCalledWith("the report");
    expect(writeText).not.toHaveBeenCalled();
  });

  it("falls back to the browser's clipboard where the command is not there (Windows, macOS)", async () => {
    copy.mockRejectedValue("the browser's clipboard is used on this system");
    writeText.mockResolvedValue(undefined);
    await copyText("the report");
    expect(writeText).toHaveBeenCalledWith("the report");
  });

  it("throws the browser's error when neither works", async () => {
    copy.mockRejectedValue("no");
    writeText.mockRejectedValue(new DOMException("denied", "NotAllowedError"));
    await expect(copyText("the report")).rejects.toThrow("denied");
  });
});
