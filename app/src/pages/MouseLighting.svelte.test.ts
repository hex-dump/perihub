import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  previewLed: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import { COLOR_LED_EFFECTS, type LedEffect, type MouseInfo, type ProfileSettings } from "../lib/api";
import { G502_HERO, G502_HERO_WIRELESS } from "../lib/keys";
import { adjustPhysicalLedColor } from "../lib/ledColorAdjust";
import MouseLighting from "./MouseLighting.svelte";

const baseInfo = (overrides: Partial<MouseInfo> = {}): MouseInfo => ({
  product_id: G502_HERO,
  model: "G502 HERO",
  name: "G502 HERO Gaming Mouse",
  verified: true,
  experimental: false,
  pending_undo: false,
  receiver: false,
  bluetooth: null,
  link: null,
  host_mode: false,
  firmware: [{ kind: 0, name: "U1", version: "27.2.1" }],
  dpi: { min: 100, max: 25600, step: 50, list: [] },
  report_rates_ms: [1, 2, 4, 8],
  led_zones: [
    { index: 0, location: 1, feature: COLOR_LED_EFFECTS, slot: 0, effects: [0, 1, 10, 3] },
    { index: 1, location: 2, feature: COLOR_LED_EFFECTS, slot: 1, effects: [0, 1, 10, 3] },
  ],
  features: [],
  onboard: {
    memory_model: 1,
    profile_format: 2,
    macro_format: 1,
    profile_count: 2,
    rom_profile_count: 2,
    button_count: 11,
    sector_count: 16,
    sector_size: 256,
    has_gshift: true,
    has_dpi_shift: true,
  },
  writable: true,
  writable_format: true,
  switches_back: true,
  profile_list: "own",
  ...overrides,
});

function makeSettings(leds: LedEffect[]): ProfileSettings {
  const settings = $state<ProfileSettings>({
    report_rate_ms: 1,
    dpi_levels: [800],
    default_dpi_index: 0,
    shift_dpi_index: 0,
    buttons: [{ type: "mouse", button: 1 }],
    gshift_buttons: [],
    leds,
  });
  return settings;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  api.previewLed.mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("MouseLighting physical LED color adjustment", () => {
  it("is shown only for wired G502 HERO (0xc08b) in fixed and breathing modes", async () => {
    const fixed = makeSettings([
      { mode: "fixed", color: "#ff8000" },
      { mode: "cycle", period_ms: 4000, brightness: 100 },
    ]);

    const page = render(MouseLighting, {
      props: { info: baseInfo(), settings: fixed, onpreview: vi.fn() },
    });

    // Only the fixed zone shows the disclosure; cycle does not.
    expect(screen.getAllByText("Adjust for physical LED")).toHaveLength(1);
    expect(api.previewLed).not.toHaveBeenCalled();

    // Non-G502 HERO mouse hides it.
    await page.rerender({ info: baseInfo({ product_id: G502_HERO_WIRELESS }), settings: fixed, onpreview: vi.fn() });
    expect(screen.queryByText("Adjust for physical LED")).toBeNull();

    // Wireless / receiver / Bluetooth G502 HERO hides it.
    await page.rerender({ info: baseInfo({ receiver: true }), settings: fixed, onpreview: vi.fn() });
    expect(screen.queryByText("Adjust for physical LED")).toBeNull();
    await page.rerender({ info: baseInfo({ bluetooth: 0xb024 }), settings: fixed, onpreview: vi.fn() });
    expect(screen.queryByText("Adjust for physical LED")).toBeNull();
  });

  it("recomputes from the initial raw color without double application, supports exact 0% undo, and uses previewLed", async () => {
    const settings = makeSettings([
      { mode: "fixed", color: "#ff8000" },
      { mode: "off" },
    ]);
    const onpreview = vi.fn();
    render(MouseLighting, { props: { info: baseInfo(), settings, onpreview } });

    const slider = screen.getByLabelText(/LED color adjustment: 0%/) as HTMLInputElement;
    expect(slider.value).toBe("0");
    expect(screen.getByText(/Resulting hex: #ff8000/)).toBeTruthy();
    expect(screen.getByText(/Applies to the current color only\./)).toBeTruthy();

    // Drag to 50%, then 100%, then back to 50%, then back to 0%.
    await fireEvent.input(slider, { target: { value: "50" } });
    const expected50 = adjustPhysicalLedColor("#ff8000", 50);
    expect((settings.leds[0] as { color: string }).color).toBe(expected50);
    expect(screen.getByText(new RegExp(`Resulting hex: ${expected50}`))).toBeTruthy();

    await fireEvent.input(slider, { target: { value: "100" } });
    const expected100 = adjustPhysicalLedColor("#ff8000", 100);
    expect((settings.leds[0] as { color: string }).color).toBe(expected100);

    // Dragging back to 50% must match the first 50% (recomputed from #ff8000, not double-applied).
    await fireEvent.input(slider, { target: { value: "50" } });
    expect((settings.leds[0] as { color: string }).color).toBe(expected50);

    await vi.advanceTimersByTimeAsync(200);
    expect(onpreview).toHaveBeenCalled();
    expect(api.previewLed).toHaveBeenLastCalledWith(0, { mode: "fixed", color: expected50 });

    // Dragging back to 0% restores the exact initial raw color.
    await fireEvent.input(slider, { target: { value: "0" } });
    expect((settings.leds[0] as { color: string }).color).toBe("#ff8000");
    expect(slider.value).toBe("0");
  });

  it("works in breathing mode and resets anchor on brightness, new color, mode, sync, and settings changes", async () => {
    const settings = makeSettings([
      { mode: "breathing", color: "#ff8000", period_ms: 4000, brightness: 100 },
      { mode: "off" },
    ]);
    const page = render(MouseLighting, {
      props: { info: baseInfo(), settings, onpreview: vi.fn() },
    });

    const getAdjustSlider = () => screen.getByLabelText(/LED color adjustment:/) as HTMLInputElement;

    // 1. Adjust in breathing mode.
    await fireEvent.input(getAdjustSlider(), { target: { value: "60" } });
    expect(getAdjustSlider().value).toBe("60");
    const adjusted60 = adjustPhysicalLedColor("#ff8000", 60);
    expect((settings.leds[0] as { color: string }).color).toBe(adjusted60);

    // 2. Breathing brightness change resets slider & anchor.
    const brightnessSlider = screen.getByLabelText(/Brightness: 100%/) as HTMLInputElement;
    await fireEvent.input(brightnessSlider, { target: { value: "80" } });
    expect(getAdjustSlider().value).toBe("0");

    // 3. New color picker input resets slider & anchor.
    await fireEvent.input(getAdjustSlider(), { target: { value: "40" } });
    expect(getAdjustSlider().value).toBe("40");
    const colorInput = screen.getByLabelText("Color") as HTMLInputElement;
    await fireEvent.input(colorInput, { target: { value: "#4080ff" } });
    expect(getAdjustSlider().value).toBe("0");
    // Next adjustment uses #4080ff as its new anchor.
    await fireEvent.input(getAdjustSlider(), { target: { value: "100" } });
    expect((settings.leds[0] as { color: string }).color).toBe(adjustPhysicalLedColor("#4080ff", 100));

    // 4. Mode change resets slider & anchor.
    await fireEvent.click(screen.getAllByRole("button", { name: "Fixed" })[0]);
    expect(getAdjustSlider().value).toBe("0");

    // 5. Fixed brightness change resets slider & anchor.
    await fireEvent.input(getAdjustSlider(), { target: { value: "50" } });
    expect(getAdjustSlider().value).toBe("50");
    const fixedBrightnessSlider = screen.getByLabelText(/Brightness:/) as HTMLInputElement;
    await fireEvent.input(fixedBrightnessSlider, { target: { value: "70" } });
    expect(getAdjustSlider().value).toBe("0");

    // 6. Sync toggle resets slider & anchor.
    await fireEvent.input(getAdjustSlider(), { target: { value: "50" } });
    expect(getAdjustSlider().value).toBe("50");
    const syncCheckbox = screen.getByRole("checkbox");
    await fireEvent.click(syncCheckbox);
    expect(getAdjustSlider().value).toBe("0");

    // 7. Settings replacement (profile load/save) resets slider & anchor without modifying loaded colors.
    await fireEvent.input(getAdjustSlider(), { target: { value: "75" } });
    expect(getAdjustSlider().value).toBe("75");
    const nextSettings = makeSettings([
      { mode: "fixed", color: "#33aa55" },
      { mode: "fixed", color: "#33aa55" },
    ]);
    await page.rerender({ info: baseInfo(), settings: nextSettings, onpreview: vi.fn() });
    expect(getAdjustSlider().value).toBe("0");
    expect((nextSettings.leds[0] as { color: string }).color).toBe("#33aa55");
    expect((nextSettings.leds[1] as { color: string }).color).toBe("#33aa55");
  });
});
