import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  keyboardConfig: vi.fn(),
  presets: vi.fn(),
  readBrightness: vi.fn(),
  setLighting: vi.fn(),
  setBrightness: vi.fn(),
  keyCatalog: vi.fn(),
  keymap: vi.fn(),
  softMacros: vi.fn(),
  keyAccess: vi.fn(),
  systemLayout: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import { loadLanguage } from "../lib/i18n/index.svelte";
import Keyboard from "./Keyboard.svelte";

const info = { name: "SteelSeries Apex 3 TKL", firmware: "3.0.4+d2c45ea7" };

beforeEach(() => {
  vi.clearAllMocks();
  api.keyboardConfig.mockResolvedValue({
    lighting: { type: "static", colors: Array(8).fill("#ff5200") },
    brightness: 16,
  });
  api.presets.mockResolvedValue([]);
  api.readBrightness.mockResolvedValue(16);
  api.setLighting.mockResolvedValue(undefined);
  api.setBrightness.mockResolvedValue(undefined);
  api.keyCatalog.mockResolvedValue({
    sources: [0x04, 0x28, 0xe0],
    targets: [
      { usage: 0x04, name: "A" },
      { usage: 0x28, name: "Enter" },
      { usage: 0xe0, name: "LeftCtrl" },
    ],
  });
  api.keymap.mockResolvedValue({
    normal: {
      0x04: { type: "key", usage: 0x04 },
      0x28: { type: "key", usage: 0x28 },
      0xe0: { type: "key", usage: 0xe0 },
    },
    steelseries: {},
  });
  api.softMacros.mockResolvedValue({
    macros: [],
    status: { available: false, error: null, running: [], keyboard_read: false, keyboard_error: null },
    free_keys: [0x68],
    rule_supported: false,
    rule_installed: false,
  });
  api.keyAccess.mockResolvedValue({ supported: false });
  api.systemLayout.mockResolvedValue(null);
});

afterEach(async () => {
  cleanup();
  await loadLanguage("en");
});

describe("Keyboard page", () => {
  // Issue #597: clicking any key on the Apex 3 TKL in German threw each_key_duplicate because both
  // devices.keys.group.modifiers and devices.keys.group.special translated to "Sondertasten" and the
  // key-group {#each} block was keyed on the translated label.
  it("selects a key in German without throwing each_key_duplicate (#597)", async () => {
    await loadLanguage("de");
    render(Keyboard, { props: { info, error: null, unsupported: null } });

    await waitFor(() => expect(api.keymap).toHaveBeenCalled());
    const keyA = screen.getByRole("button", { name: /^A,/ });
    await waitFor(() => expect(keyA.getAttribute("aria-disabled")).toBeNull());

    await fireEvent.click(keyA);

    const select = await screen.findByRole("combobox", { name: /Neue Funktion/ });
    const groupLabels = Array.from(select.querySelectorAll("optgroup")).map((g) => g.label);
    expect(groupLabels).toContain("Modifikatoren");
    expect(groupLabels).toContain("Sondertasten");
    expect(new Set(groupLabels).size).toBe(groupLabels.length);
  });
});
