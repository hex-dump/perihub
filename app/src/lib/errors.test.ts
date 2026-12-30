import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));

import { errorText, rawErrorText } from "./api";
import { loadLanguage } from "./i18n/index.svelte";

describe("errorText", () => {
  it("explains the causes people meet often and keeps the raw text in brackets", () => {
    const denied = errorText("HID error: hidapi error: Permission denied");
    expect(denied).toContain("not allowed to open this device");
    expect(denied).toContain("(HID error: hidapi error: Permission denied)");
    expect(errorText("the device did not respond in time")).toContain("did not answer in time");
    expect(errorText("the device did not respond in time, and the request may still finish on it")).toContain("before saving again");
    expect(errorText("the device is still finishing an earlier request that did not respond in time")).toContain("still finishing");
    expect(errorText("the mouse is turned off or asleep")).toContain("Wake it");
    expect(errorText("device not connected")).toContain("not connected any more");
    expect(errorText("the device rejected the command: device busy (0x08)")).toContain("busy");
    expect(errorText("HID error: Device or resource busy")).toContain("Another program");
  });

  it("does not repeat a short message that says the same", () => {
    expect(errorText("Read-only mode is on")).toBe(
      "Read-only mode is on, so nothing was sent to the device. Turn it off first if you want to change it.",
    );
  });

  it("leaves an unknown error as it came", () => {
    expect(errorText("unexpected response from the device: 12 34")).toBe("unexpected response from the device: 12 34");
    expect(errorText(new Error("boom"))).toBe("boom");
    expect(errorText({ code: 3 })).toBe('{"code":3}');
    expect(rawErrorText("device not connected")).toBe("device not connected");
  });

  it("shows PeriHub's own backend messages in the chosen language, without repeating the English sentence", async () => {
    await loadLanguage("zh");
    expect(errorText("Choose a port between 1024 and 65535.")).toBe("请选择 1024 到 65535 之间的端口。");
    expect(errorText("PeriHub was installed with Scoop: update it from there")).toBe(
      "PeriHub 是通过 Scoop 安装的，请通过它来更新。",
    );
    expect(errorText("GitHub answered 404")).toBe("GitHub 返回了状态码 404。");
    expect(errorText("Windows left it off (state 5)")).toBe("Windows 仍将其保持关闭（状态 5）。");
    await loadLanguage("en");
    expect(errorText("Choose a port between 1024 and 65535.")).toBe("Choose a port between 1024 and 65535.");
  });
});
