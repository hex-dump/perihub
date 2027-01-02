import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  corsairSetLighting: vi.fn(),
  corsairLightingOff: vi.fn(),
  corsairKeepLighting: vi.fn(),
  corsairSetDpi: vi.fn(),
  corsairSetPollingRate: vi.fn(),
  corsairKeepSettings: vi.fn(),
  corsairUndoSettings: vi.fn(),
  corsairOtherPrograms: vi.fn(),
  appSettings: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.6.0" }));
api.appSettings.mockResolvedValue({ system: "linux x86_64" });

import type { CorsairInfo } from "../lib/api";
import { readOnly } from "../lib/readOnly.svelte";
import CorsairDevice from "./CorsairDevice.svelte";

const info: CorsairInfo = {
  product_id: 0x1b70,
  model: "M55 RGB PRO",
  kind: "mouse",
  tested: false,
  receiver: null,
  leds: 2,
  firmware: "4.5.12",
  mode: 1,
  polling_hz: 1000,
  dpi: 1600,
  read_errors: [],
  lighting: null,
};

const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  localStorage.clear();
  api.corsairSetLighting.mockImplementation(async (_id: number, color: string) => ({ ...info, lighting: color }));
  api.corsairLightingOff.mockResolvedValue(undefined);
  api.corsairKeepLighting.mockResolvedValue(true);
  api.corsairSetDpi.mockImplementation(async (_id: number, dpi: number) => ({ ...info, dpi, on_trial: true, trial_setting: "dpi" }));
  api.corsairSetPollingRate.mockImplementation(async (_id: number, hz: number) => ({ ...info, polling_hz: hz, on_trial: true, trial_setting: "polling_rate" }));
  api.corsairKeepSettings.mockResolvedValue(true);
  api.corsairUndoSettings.mockImplementation(async () => ({ ...info, on_trial: false }));
  api.corsairOtherPrograms.mockResolvedValue([]);
});

afterEach(() => {
  readOnly.on = false;
  cleanup();
  vi.useRealTimers();
});

describe("a Corsair mouse", () => {
  it("shows what was read and changes nothing by itself", async () => {
    render(CorsairDevice, { props: { info, error: null } });
    await wait(0);
    expect(screen.getByText("4.5.12")).toBeTruthy();
    expect(screen.getByText("1000 Hz")).toBeTruthy();
    expect(api.corsairSetLighting).not.toHaveBeenCalled();
  });

  it("says a tester confirmed it, and leaves the lighting experimental", async () => {
    render(CorsairDevice, { props: { info: { ...info, tested: true }, error: null } });
    await wait(0);
    expect(screen.getByText("Tested")).toBeTruthy();
    expect(document.body.textContent).toContain("A tester confirmed the M55 RGB PRO on real hardware");
    expect(document.body.textContent).not.toContain("Nobody has tested");
    expect(screen.getByRole("button", { name: "Try experimental lighting…" })).toBeTruthy();
  });

  it("turns lighting on only after the risk is acknowledged", async () => {
    render(CorsairDevice, { props: { info, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Try experimental lighting…" }));
    const turnOn = screen.getByRole("button", { name: "Turn on for this session" }) as HTMLButtonElement;
    expect(turnOn.disabled).toBe(true);
    expect(screen.getByRole("note").textContent).toContain("accepts no responsibility for any damage");
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(turnOn);
    await wait(0);
    expect(api.corsairSetLighting).toHaveBeenCalledWith(0x1b70, "#ff6a00");
  });

  it("gives the mouse back after 15 seconds unless it still works", async () => {
    const page = render(CorsairDevice, { props: { info, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Try experimental lighting…" }));
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Turn on for this session" }));
    await wait(0);
    // The status reports the lighting on.
    await page.rerender({ info: { ...info, lighting: "#ff6a00" }, error: null });
    expect(screen.getByRole("alertdialog").textContent).toContain("gives the mouse back to its own settings");
    await wait(15_000);
    expect(api.corsairLightingOff).toHaveBeenCalledOnce();
  });

  it("keeps the lighting when the mouse still works", async () => {
    const page = render(CorsairDevice, { props: { info, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Try experimental lighting…" }));
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Turn on for this session" }));
    await wait(0);
    await page.rerender({ info: { ...info, lighting: "#ff6a00" }, error: null });
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(20_000);
    expect(api.corsairKeepLighting).toHaveBeenCalledOnce();
    expect(api.corsairLightingOff).not.toHaveBeenCalled();
  });

  it("says so when the lighting was turned off before it was kept", async () => {
    api.corsairKeepLighting.mockResolvedValue(false);
    const page = render(CorsairDevice, { props: { info, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Try experimental lighting…" }));
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Turn on for this session" }));
    await wait(0);
    await page.rerender({ info: { ...info, lighting: "#ff6a00" }, error: null });
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(screen.getByRole("alert").textContent).toMatch(/PeriHub had already started to undo it/);
  });

  it("sends the last colour picked when the page is left, but not once the lighting is off", async () => {
    const lit = { ...info, lighting: "#ff6a00" };
    const page = render(CorsairDevice, { props: { info: lit, error: null } });
    const pick = (value: string) => fireEvent.input(document.querySelector("input[type=color]")!, { target: { value } });
    await pick("#00ff00");
    page.unmount();
    expect(api.corsairSetLighting).toHaveBeenCalledExactlyOnceWith(0x1b70, "#00ff00");

    const again = render(CorsairDevice, { props: { info: lit, error: null } });
    await pick("#0000ff");
    await again.rerender({ info, error: null });
    again.unmount();
    expect(api.corsairSetLighting).toHaveBeenCalledOnce();
  });

  it("offers no lighting on a mouse without LEDs", () => {
    render(CorsairDevice, { props: { info: { ...info, model: "SABRE V2 PRO", leds: 0 }, error: null } });
    expect(screen.queryByRole("button", { name: "Try experimental lighting…" })).toBeNull();
    expect(screen.getByText("The SABRE V2 PRO has no lighting.")).toBeTruthy();
  });

  it("only reads a mouse known by its own receiver, and shows its battery", () => {
    const katar = { ...info, product_id: 0x1b94, receiver: 0x1b94, model: "KATAR PRO WIRELESS", leds: 0, battery: 85 };
    render(CorsairDevice, { props: { info: katar, error: null } });
    expect(screen.queryByRole("button", { name: "Try experimental lighting…" })).toBeNull();
    expect(screen.getByText("PeriHub does not change the lighting of the KATAR PRO WIRELESS yet: it only reads it.")).toBeTruthy();
    expect(screen.getByText("85%")).toBeTruthy();
  });

  it("only reads a model PeriHub does not change yet, and says so at the top", async () => {
    const tkl = { ...info, product_id: 0x1bc7, model: "K60 RGB PRO TKL", kind: "keyboard" as const, dpi: null, leds: 123, read_only: true };
    render(CorsairDevice, { props: { info: tkl, error: null } });
    await wait(0);
    expect(screen.getByText("Read-only")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Try experimental lighting…" })).toBeNull();
    expect(screen.getByText("PeriHub does not change the lighting of the K60 RGB PRO TKL yet: it only reads it.")).toBeTruthy();
    expect(document.body.textContent).not.toContain("if you turn it on below");
  });

  it("explains Tournament Switch mode 7 and keeps the keyboard read-only", async () => {
    const tkl = {
      ...info,
      product_id: 0x1b73,
      model: "K70 RGB TKL",
      kind: "keyboard" as const,
      dpi: null,
      leds: 130,
      mode: 7,
      firmware: null,
      polling_hz: null,
      read_only: true,
    };
    render(CorsairDevice, { props: { info: tkl, error: null } });
    await wait(0);
    expect(screen.getByText("Read-only")).toBeTruthy();
    expect(screen.getByText(/reported mode 7, which on the K70 RGB TKL means the physical Tournament Switch is on/)).toBeTruthy();
    expect(screen.getByText(/keeps the keyboard read-only while the physical Tournament Switch is on/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Try experimental lighting…" })).toBeNull();
  });

  it("talks about keys on a keyboard", async () => {
    render(CorsairDevice, { props: { info: { ...info, model: "K70 CORE RGB", kind: "keyboard", dpi: null }, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Try experimental lighting…" }));
    expect(document.body.textContent).toContain("it is not known whether every key still types");
    expect(screen.queryByText("DPI")).toBeNull();
  });

  it("explains when the mouse could not be opened", () => {
    render(CorsairDevice, { props: { info: null, error: "Corsair M75: permission denied" } });
    expect(screen.getByText("Corsair M75: permission denied")).toBeTruthy();
  });

  it("changes DPI behind No warranty, confirms with 15-second undo, and never shows controls on keyboards", async () => {
    const editable: CorsairInfo = {
      ...info,
      product_id: 0x1b9e,
      model: "M65 RGB ULTRA",
      dpi_limits: { min: 100, max: 26000, step: 100 },
      polling_rates_hz: [125, 250, 500, 1000, 2000, 4000, 8000],
    };
    const page = render(CorsairDevice, { props: { info: editable, error: null } });
    const num = document.querySelector("#corsair-dpi-num") as HTMLInputElement;
    await fireEvent.input(num, { target: { value: "3200" } });
    await fireEvent.click(screen.getByRole("button", { name: "Apply DPI" }));

    // No warranty dialog appears first; Apply button stays disabled until ticked.
    const apply = screen.getByRole("button", { name: "Apply change" }) as HTMLButtonElement;
    expect(apply.disabled).toBe(true);
    expect(screen.getByRole("dialog").textContent).toContain("iCUE");
    await fireEvent.click(screen.getByRole("checkbox"));
    expect(apply.disabled).toBe(false);
    await fireEvent.click(apply);
    await wait(0);
    expect(api.corsairSetDpi).toHaveBeenCalledWith(0x1b9e, 3200);

    // 15-second KeepChangesDialog appears and auto-undoes when not confirmed.
    expect(screen.getByRole("alertdialog").textContent).toContain("puts the settings from before back");
    await wait(15_000);
    expect(api.corsairUndoSettings).toHaveBeenCalledWith(0x1b9e);

    // Keyboards never show DPI or polling controls even if fields were somehow set.
    await page.rerender({
      info: { ...editable, kind: "keyboard", model: "K70 CORE RGB", dpi: null },
      error: null,
    });
    expect(screen.queryByRole("button", { name: "Apply DPI" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Apply polling rate" })).toBeNull();
  });

  it("handles polling rate USB reconnect and resumes confirmation once on_trial returns", async () => {
    const mouse: CorsairInfo = {
      ...info,
      product_id: 0x1b93,
      model: "KATAR PRO",
      dpi_limits: null,
      polling_rates_hz: [125, 250, 500, 1000],
    };
    api.corsairSetPollingRate.mockResolvedValueOnce({ ...mouse, reconnecting: true, on_trial: false });
    const page = render(CorsairDevice, { props: { info: mouse, error: null } });

    expect(screen.getByText("Changing the polling rate may briefly reconnect the mouse on USB.")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "500 Hz" }));
    await fireEvent.click(screen.getByRole("button", { name: "Apply polling rate" }));
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Apply change" }));
    await wait(0);
    expect(api.corsairSetPollingRate).toHaveBeenCalledWith(0x1b93, 500);
    expect(screen.getByRole("status").textContent).toContain("reconnecting with the new polling rate");
    expect(screen.queryByRole("alertdialog")).toBeNull();

    // Mouse reconnects on USB and backend marks on_trial: true -> KeepChangesDialog opens!
    await page.rerender({ info: { ...mouse, polling_hz: 500, on_trial: true, trial_setting: "polling_rate" }, error: null });
    expect(screen.getByRole("alertdialog")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(api.corsairKeepSettings).toHaveBeenCalledWith(0x1b93);
  });

  it("shows DPI and cable-only polling note on a receiver mouse without polling buttons", () => {
    const katar: CorsairInfo = {
      ...info,
      product_id: 0x1b94,
      receiver: 0x1b94,
      model: "KATAR PRO WIRELESS",
      leds: 0,
      battery: 85,
      dpi: 800,
      dpi_limits: { min: 200, max: 10000, step: 100 },
      polling_rates_hz: [],
    };
    render(CorsairDevice, { props: { info: katar, error: null } });
    expect(screen.getByRole("button", { name: "Apply DPI" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Apply polling rate" })).toBeNull();
    expect(screen.getByText("Polling rate can only be changed on the USB cable.")).toBeTruthy();
  });

  it("warns and disables experimental DPI and polling buttons while iCUE runs", async () => {
    api.corsairOtherPrograms.mockResolvedValue(["Corsair iCUE"]);
    const editable: CorsairInfo = {
      ...info,
      product_id: 0x1b9e,
      model: "M65 RGB ULTRA",
      dpi_limits: { min: 100, max: 26000, step: 100 },
      polling_rates_hz: [125, 250, 500, 1000, 2000, 4000, 8000],
    };
    render(CorsairDevice, { props: { info: editable, error: null } });
    await wait(0);
    expect(screen.getByRole("alert").textContent).toContain("Corsair iCUE is running.");
    const num = document.querySelector("#corsair-dpi-num") as HTMLInputElement;
    await fireEvent.input(num, { target: { value: "3200" } });
    await fireEvent.click(screen.getByRole("button", { name: "500 Hz" }));
    expect((screen.getByRole("button", { name: "Apply DPI" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Apply polling rate" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("disables performance and lighting controls in read-only mode and hides performance on read_only models", () => {
    const editable: CorsairInfo = {
      ...info,
      product_id: 0x1b9e,
      model: "M65 RGB ULTRA",
      dpi_limits: { min: 100, max: 26000, step: 100 },
      polling_rates_hz: [125, 250, 500, 1000, 2000, 4000, 8000],
    };
    readOnly.on = true;
    const page = render(CorsairDevice, { props: { info: editable, error: null } });
    expect((document.querySelector('input[type="range"]') as HTMLInputElement).disabled).toBe(true);
    expect((document.querySelector("#corsair-dpi-num") as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Apply DPI" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "500 Hz" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Apply polling rate" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Try experimental lighting…" }) as HTMLButtonElement).disabled).toBe(true);

    readOnly.on = false;
    page.rerender({ info: { ...editable, read_only: true }, error: null });
    expect(screen.queryByRole("button", { name: "Apply DPI" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Apply polling rate" })).toBeNull();
  });

  it("undoes on Undo now and Escape, and reports late keep when backend returns false", async () => {
    const editable: CorsairInfo = {
      ...info,
      product_id: 0x1b9e,
      model: "M65 RGB ULTRA",
      dpi_limits: { min: 100, max: 26000, step: 100 },
      polling_rates_hz: [125, 250, 500, 1000, 2000, 4000, 8000],
    };
    // Undo now button calls corsairUndoSettings.
    render(CorsairDevice, { props: { info: { ...editable, on_trial: true, trial_setting: "dpi" }, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Undo now" }));
    await wait(0);
    expect(api.corsairUndoSettings).toHaveBeenCalledWith(0x1b9e);
    cleanup();

    // Escape key calls corsairUndoSettings.
    api.corsairUndoSettings.mockClear();
    render(CorsairDevice, { props: { info: { ...editable, on_trial: true, trial_setting: "dpi" }, error: null } });
    await fireEvent.keyDown(screen.getByRole("alertdialog"), { key: "Escape" });
    await wait(0);
    expect(api.corsairUndoSettings).toHaveBeenCalledWith(0x1b9e);
    cleanup();

    // corsairKeepSettings -> false shows dialogs.keep.late.
    api.corsairKeepSettings.mockResolvedValueOnce(false);
    render(CorsairDevice, { props: { info: { ...editable, on_trial: true, trial_setting: "dpi" }, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(screen.getByRole("alert").textContent).toMatch(/PeriHub had already started to undo it/);
  });

  it("shows pending undo banner and disables performance controls when pending_undo is true", () => {
    const pending: CorsairInfo = {
      ...info,
      product_id: 0x1b9e,
      model: "M65 RGB ULTRA",
      dpi_limits: { min: 100, max: 26000, step: 100 },
      polling_rates_hz: [125, 250, 500, 1000],
      pending_undo: true,
    };
    render(CorsairDevice, { props: { info: pending, error: null } });
    expect(document.body.textContent).toContain("A change to this device was not kept");
    expect((document.querySelector('input[type="range"]') as HTMLInputElement).disabled).toBe(true);
    expect((document.querySelector("#corsair-dpi-num") as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Apply DPI" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "500 Hz" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Apply polling rate" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("applies direct polling rate without reconnect and keeps Apply DPI disabled for out-of-range or off-step DPI", async () => {
    const editable: CorsairInfo = {
      ...info,
      product_id: 0x1bf0,
      model: "M75",
      dpi_limits: { min: 100, max: 26000, step: 100 },
      polling_rates_hz: [125, 250, 500, 1000, 2000, 4000, 8000],
    };
    render(CorsairDevice, { props: { info: editable, error: null } });
    const num = document.querySelector("#corsair-dpi-num") as HTMLInputElement;
    const applyDpi = screen.getByRole("button", { name: "Apply DPI" }) as HTMLButtonElement;
    for (const bad of ["50", "27000", "850"]) {
      await fireEvent.input(num, { target: { value: bad } });
      expect(applyDpi.disabled, `DPI ${bad} must be rejected`).toBe(true);
    }

    // Direct polling change (reconnecting: false, on_trial: true) opens KeepChangesDialog immediately.
    await fireEvent.click(screen.getByRole("button", { name: "500 Hz" }));
    await fireEvent.click(screen.getByRole("button", { name: "Apply polling rate" }));
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Apply change" }));
    await wait(0);
    expect(api.corsairSetPollingRate).toHaveBeenCalledWith(0x1bf0, 500);
    expect(screen.getByRole("alertdialog")).toBeTruthy();
    expect(screen.queryByText(/reconnecting with the new polling rate/)).toBeNull();
  });

  it("closes KeepChangesDialog when backend ends on_trial and unlocks reconnecting on pending_undo", async () => {
    const editable: CorsairInfo = {
      ...info,
      product_id: 0x1b79,
      model: "SABRE RGB PRO",
      dpi_limits: { min: 100, max: 18000, step: 100 },
      polling_rates_hz: [125, 250, 500, 1000],
    };
    const page = render(CorsairDevice, { props: { info: editable, error: null } });

    // Start DPI trial -> confirmSettings becomes true -> backend confirms on_trial: true -> then auto-undoes (on_trial: false).
    const num = document.querySelector("#corsair-dpi-num") as HTMLInputElement;
    await fireEvent.input(num, { target: { value: "2400" } });
    await fireEvent.click(screen.getByRole("button", { name: "Apply DPI" }));
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Apply change" }));
    await wait(0);
    await page.rerender({ info: { ...editable, dpi: 2400, on_trial: true, trial_setting: "dpi" }, error: null });
    expect(screen.getByRole("alertdialog")).toBeTruthy();

    await page.rerender({ info: { ...editable, dpi: 1600, on_trial: false, trial_setting: null }, error: null });
    expect(screen.queryByRole("alertdialog")).toBeNull();

    // Start polling reconnect -> local reconnecting becomes true -> backend returns pending_undo: true -> reconnecting unlocks!
    api.corsairSetPollingRate.mockResolvedValueOnce({ ...editable, reconnecting: true, on_trial: false });
    await fireEvent.click(screen.getByRole("button", { name: "500 Hz" }));
    await fireEvent.click(screen.getByRole("button", { name: "Apply polling rate" }));
    await wait(0);
    expect(screen.getByRole("status").textContent).toContain("reconnecting with the new polling rate");

    await page.rerender({ info: { ...editable, reconnecting: false, on_trial: false, pending_undo: true }, error: null });
    expect(screen.queryByText(/reconnecting with the new polling rate/)).toBeNull();
    expect(document.body.textContent).toContain("A change to this device was not kept");
  });
});
