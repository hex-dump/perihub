import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({ openSupportLink: vi.fn() }));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import Community from "./Community.svelte";

beforeEach(() => {
  vi.clearAllMocks();
  api.openSupportLink.mockResolvedValue(undefined);
});
afterEach(cleanup);

describe("Community", () => {
  it("shows nothing but the entry until it is clicked", () => {
    render(Community);
    expect(screen.queryByRole("link")).toBeNull();
    expect(screen.getByRole("button", { name: "Community" }).getAttribute("aria-expanded")).toBe("false");
  });

  it("offers both links and opens them through the app", async () => {
    render(Community);
    await fireEvent.click(screen.getByRole("button", { name: "Community" }));
    const discord = screen.getByRole("link", { name: /Join the Discord server/ });
    const issues = screen.getByRole("link", { name: /Report a bug or request a device/ });
    expect(discord.getAttribute("href")).toBe("https://discord.gg/ZPCj57N6VP");
    expect(issues.getAttribute("href")).toBe("https://github.com/hex-dump/perihub/issues");
    await fireEvent.click(discord);
    expect(api.openSupportLink).toHaveBeenCalledWith("https://discord.gg/ZPCj57N6VP");
    await fireEvent.click(issues);
    expect(api.openSupportLink).toHaveBeenCalledWith("https://github.com/hex-dump/perihub/issues");
  });

  it("also offers the two ways to support the project", async () => {
    render(Community);
    await fireEvent.click(screen.getByRole("button", { name: "Community" }));
    const coffee = screen.getByRole("link", { name: /Buy me a coffee/ });
    const star = screen.getByRole("link", { name: /Star on GitHub/ });
    expect(coffee.getAttribute("href")).toBe("https://buymeacoffee.com/hexdump1");
    expect(star.getAttribute("href")).toBe("https://github.com/hex-dump/perihub");
    await fireEvent.click(coffee);
    expect(api.openSupportLink).toHaveBeenCalledWith("https://buymeacoffee.com/hexdump1");
    await fireEvent.click(star);
    expect(api.openSupportLink).toHaveBeenCalledWith("https://github.com/hex-dump/perihub");
  });

  it("closes with Escape", async () => {
    render(Community);
    await fireEvent.click(screen.getByRole("button", { name: "Community" }));
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("link")).toBeNull();
  });
});
