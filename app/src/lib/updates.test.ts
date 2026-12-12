import { describe, expect, it, vi } from "vitest";

vi.mock("./api", async (original) => ({ ...(await original<typeof import("./api")>()), api: {} }));

import { dismissNotice, installingText, noticeFile, noticeText, noticeUdevText, openNotice, updates } from "./updates.svelte";

describe("Update button", () => {
  it("shows the download, then the install", () => {
    expect(installingText(null)).toBe("Starting…");
    expect(installingText({ received: 1_000_000, total: 4_000_000 })).toBe("Downloading 25%…");
    expect(installingText({ received: 4_000_000, total: 4_000_000 })).toBe("Installing…");
    expect(installingText({ received: 300_000, total: null })).toBe("Downloading…");
  });
});

describe("The new version notice of Linux copies that cannot update themselves", () => {
  it("names the file of the release that replaces each kind of install", () => {
    // The names tools/release.py checks for in every release.
    expect(noticeFile("deb", "0.13.0")).toBe("PeriHub_0.13.0_amd64.deb");
    expect(noticeFile("rpm", "0.13.0")).toBe("PeriHub-0.13.0-1.x86_64.rpm");
    expect(noticeFile("appimage", "0.13.0")).toBe("PeriHub_0.13.0_amd64.AppImage");
    expect(noticeFile("flatpak", "0.13.0")).toBe("PeriHub_0.13.0_x86_64.flatpak");
    expect(noticeText("flatpak", "0.13.0")).toContain("flatpak install --user PeriHub_0.13.0_x86_64.flatpak");
    expect(noticeText("deb", "0.13.0")).toContain("PeriHub_0.13.0_amd64.deb");
  });

  it("reminds that the udev rules may change: a package installs them, the others need them by hand", () => {
    expect(noticeUdevText("deb")).toContain("The package installs the new ones");
    expect(noticeUdevText("rpm")).toBe(noticeUdevText("deb"));
    expect(noticeUdevText("appimage")).toContain("by hand");
    expect(noticeUdevText("flatpak")).toBe(noticeUdevText("appimage"));
  });

  it("is shown only for an update that cannot be installed, until its version is closed", () => {
    updates.dismissed = null;
    updates.available = null;
    expect(openNotice()).toBeNull();
    // Windows: the update has an installer, so it is not a notice.
    updates.available = { version: "0.13.0", notice: null };
    expect(openNotice()).toBeNull();
    updates.available = { version: "0.13.0", notice: "appimage" };
    expect(openNotice()?.version).toBe("0.13.0");
    dismissNotice("0.13.0");
    expect(openNotice()).toBeNull();
    expect(localStorage.getItem("perihub.updateNoticeDismissed")).toBe("0.13.0");
    // The next version brings it back.
    updates.available = { version: "0.13.1", notice: "appimage" };
    expect(openNotice()?.version).toBe("0.13.1");
    updates.available = null;
    updates.dismissed = null;
    localStorage.clear();
  });
});
