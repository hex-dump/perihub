import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ openSupportLink: vi.fn() }));
vi.mock("./api", async (original) => ({ ...(await original<typeof import("./api")>()), api }));

import { openNewYearLink, showLetter } from "./newYearActions";

beforeEach(() => {
  vi.clearAllMocks();
  api.openSupportLink.mockResolvedValue(undefined);
  document.body.innerHTML = "";
});

afterEach(() => {
  document.body.innerHTML = "";
});

describe("openNewYearLink", () => {
  it("opens the coffee and GitHub support URLs via api.openSupportLink", async () => {
    await openNewYearLink("coffee");
    expect(api.openSupportLink).toHaveBeenCalledWith("https://buymeacoffee.com/hexdump1");

    await openNewYearLink("github");
    expect(api.openSupportLink).toHaveBeenCalledWith("https://github.com/hex-dump/perihub");
  });

  it("lets errors propagate", async () => {
    api.openSupportLink.mockRejectedValueOnce(new Error("failed to open"));
    await expect(openNewYearLink("coffee")).rejects.toThrow("failed to open");
  });
});

describe("showLetter", () => {
  function mountDialog() {
    document.body.innerHTML = `<button id="opener">Open</button>
      <dialog id="letter">
        <button id="other">Other</button>
        <button id="continue" data-continue>Continue</button>
      </dialog>`;
    const opener = document.getElementById("opener") as HTMLButtonElement;
    const dialog = document.getElementById("letter") as HTMLDialogElement;
    const continueBtn = document.getElementById("continue") as HTMLButtonElement;
    opener.focus();
    return { opener, dialog, continueBtn };
  }

  it("calls showModal on mount, focuses button[data-continue], and restores focus on cleanup", () => {
    const { opener, dialog, continueBtn } = mountDialog();
    const showModal = vi.fn(() => dialog.setAttribute("open", ""));
    const close = vi.fn(() => dialog.removeAttribute("open"));
    dialog.showModal = showModal;
    dialog.close = close;

    const cleanup = showLetter(dialog);

    expect(showModal).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(continueBtn);

    cleanup();

    expect(close).toHaveBeenCalledTimes(1);
    expect(document.activeElement).toBe(opener);
  });

  it("handles jsdom gracefully when showModal and close are missing", () => {
    const { opener, dialog, continueBtn } = mountDialog();
    Object.defineProperty(dialog, "showModal", { value: undefined, configurable: true, writable: true });
    Object.defineProperty(dialog, "close", { value: undefined, configurable: true, writable: true });

    const cleanup = showLetter(dialog);
    expect(dialog.hasAttribute("open")).toBe(true);
    expect(document.activeElement).toBe(continueBtn);

    cleanup();
    expect(dialog.hasAttribute("open")).toBe(false);
    expect(document.activeElement).toBe(opener);
  });

  it("handles jsdom gracefully when showModal and close throw", () => {
    const { opener, dialog, continueBtn } = mountDialog();
    dialog.showModal = vi.fn(() => {
      throw new Error("Not implemented");
    });
    dialog.close = vi.fn(() => {
      throw new Error("Not implemented");
    });

    const cleanup = showLetter(dialog);
    expect(dialog.hasAttribute("open")).toBe(true);
    expect(document.activeElement).toBe(continueBtn);

    cleanup();
    expect(dialog.hasAttribute("open")).toBe(false);
    expect(document.activeElement).toBe(opener);
  });
});
