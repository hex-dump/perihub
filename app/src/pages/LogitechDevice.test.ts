import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  appSettings: vi.fn(async () => ({ system: "linux x86_64" })),
  openTestForm: vi.fn(),
  logitechLive: vi.fn(),
  logitechSetDpi: vi.fn(),
  logitechResetDpi: vi.fn(),
  logitechDriveLights: vi.fn(),
  logitechGiveBackLights: vi.fn(),
  logitechSetBrightness: vi.fn(),
  logitechSaveLightMemory: vi.fn(),
  logitechKeepLightMemory: vi.fn(),
  logitechSetGkeys: vi.fn(),
  softMacros: vi.fn(async () => ({
    macros: [{ key: 0x6e, name: "Launch", mode: { type: "once" }, steps: [{ type: "text", text: "hi" }] }],
    status: { available: true, error: null, running: [], keyboard_read: false, keyboard_error: null },
    free_keys: [],
    rule_installed: false,
    rule_supported: false,
  })),
  logitechSetControl: vi.fn(),
  logitechSetActions: vi.fn(),
  logitechResetControls: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.6.7" }));

import type { ControlsWanted, LogitechLive, MouseControl, MouseControls, ReceiverReport, UnsupportedReceiverDevice } from "../lib/api";
import { loadLanguage } from "../lib/i18n/index.svelte";
import { acceptNoWarranty } from "../lib/noWarranty";
import { readOnly } from "../lib/readOnly.svelte";
import LogitechDevice from "./LogitechDevice.svelte";

const device: UnsupportedReceiverDevice = {
  slot: 1,
  name: "MX Master 3S",
  kind: 3,
  protocol: "4.5",
  wireless_id: null,
  device_info: null,
  firmware: ["RBM 12.01.0008"],
  features: [0x0001, 0x1004, 0x1b04, 0x2201, 0x2110, 0x2121, 0x2150, 0x1815].map((id) => ({ id, kind: 0, version: 0 })),
  dpi: { min: 200, max: 8000, step: 50, list: [] },
  report_rates_ms: [],
  onboard: null,
  lighting: null,
  led_zones: [],
  battery: null,
  battery_reply: null,
  read_only: false,
  read_errors: [],
};

const receiver: ReceiverReport = {
  product_id: 0xc548,
  name: "Logi Bolt receiver",
  collections: [],
  bolt: true,
  unifying: false,
  direct: false,
  reachable: true,
  denied: false,
  open_slots: [1],
  slots: [],
  unsupported: [device],
};

let live: LogitechLive;
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

async function open(props: Record<string, unknown> = {}) {
  render(LogitechDevice, { props: { receiver, device, ...props } });
  await wait(0);
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  live = { battery: { percent: 80, estimated: false, state: "discharging" }, dpi: 1000, saved_dpi: null, lighting: null, host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };
  api.logitechLive.mockImplementation(async () => live);
  api.logitechSetDpi.mockImplementation(async (_r: number, _s: number, dpi: number) => {
    live = { ...live, dpi, saved_dpi: dpi };
  });
  api.logitechResetDpi.mockImplementation(async () => {
    live = { ...live, dpi: 1000, saved_dpi: null, lighting: null };
  });
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

function dpiBox() {
  return screen.getByRole("spinbutton", { name: "DPI" }) as HTMLInputElement;
}

describe("a Logitech keyboard's lighting", () => {
  const lighting = {
    brightness: { min: 0, max: 100, steps: 5, on_off: true },
    effects: {
      zones: [
        {
          index: 0,
          location: 1,
          effects: [
            { index: 0, id: 0, caps: 0, period_ms: 0 },
            { index: 1, id: 1, caps: 1, period_ms: 0 },
            { index: 2, id: 0x15, caps: 4, period_ms: 10000 },
          ],
        },
      ],
      startup: { enabled: true, colors: ["#ff0081", "#80aaff"] as [string, string] },
      shutdown: null,
      idle_s: 60,
      sleep_s: 300,
    },
    keys: [4, 5, 6, 7],
    layout: 1,
    raw: ["8071 0 (ff ff 00): ff ff 01 00 00 00 01", "8040 0: 00 64 05 04"],
    errors: ["8071 function 3 (00 00 40): HID++ error 0x02"],
  };
  const keyboard = { ...device, name: "G915 X LS", kind: 0, dpi: null, features: [], lighting };

  it("is shown as read, with nothing to change", async () => {
    live = { battery: null, dpi: null, saved_dpi: null, lighting: { brightness: 50, on: true, control: 0 }, host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };
    await open({ device: keyboard, receiver: { ...receiver, unsupported: [keyboard] } });
    const card = screen.getByRole("heading", { name: /Lighting/ }).closest("section")!;
    expect(card.textContent).toContain("Read-only");
    expect(card.textContent).toContain("50 of 100");
    expect(card.textContent).toContain("The keyboard itself, with its own effects");
    expect(card.textContent).toContain("Off, Fixed colour, Colour cycle");
    expect(card.textContent).toContain("4 keys");
    expect(card.textContent).toContain("Dims after 1 min, off 5 min later");
    expect(card.textContent).toContain("code 1");
    // Only the button that explains the section's state.
    expect(card.querySelectorAll("button:not(.note-chip), input, select").length).toBe(0);
  });

  it.each([[0xc33f, "G815"], [0xc339, "PRO K/DA"]] as const)("keeps mixed interface %i closed and shows only model-specific controls", async (product_id, name) => {
    const usb = { ...keyboard, name, lighting: null, slot: 0xff, read_only: true,
      read_errors: ["its HID++ collection shares a device node with the keyboard's typing (Linux): PeriHub does not open it"] };
    await open({ device: usb, receiver: { ...receiver, product_id, direct: true, reachable: false, open_slots: [], unsupported: [usb] } });
    expect(screen.getByText(/only shows information from the system/)).toBeTruthy();
    expect(screen.getByText(/protect what you type/)).toBeTruthy();
    // The heading and the notice say what the sidebar says, not "Read-only": PeriHub reads nothing from it.
    expect(screen.getByText("Not opened (typing)")).toBeTruthy();
    expect(screen.getByText("Not opened:")).toBeTruthy();
    expect(screen.queryByText(/^Read-only/)).toBeNull();
    expect(api.logitechLive).not.toHaveBeenCalled();
    const board = screen.getByRole("img", { name: /Logitech/ });
    expect(board.querySelectorAll(".g815 [data-usage], .g815 button")).toHaveLength(0);
    if (product_id === 0xc33f) {
      expect(board.getAttribute("aria-label")).toContain("volume wheel");
      expect(board.querySelector(".g815")?.textContent?.replace(/\s/g, "")).toBe("G1G2G3G4G5M1M2M3MR");
      expect(board.querySelectorAll(".g815 svg")).toHaveLength(6);
      expect(board.querySelector(".roller")).toBeTruthy();
    } else {
      expect(board.querySelector(".g815")).toBeNull();
    }
  });

  it("shows extended rates for a read-only USB keyboard (#146)", async () => {
    const usb = { ...keyboard, name: "PRO X RAPID", slot: 0xff, lighting: null, read_only: true, report_rates_hz: [125, 1000, 2000] };
    await open({ device: usb, receiver: { ...receiver, product_id: 0xc35b, direct: true, unsupported: [usb] } });
    expect(screen.getByText("125 Hz, 1000 Hz, 2000 Hz")).toBeTruthy();
  });

  // Issue #40: features that would let PeriHub drive the lights and change the DPI, on a device it only reads.
  it("offers nothing to change on a keyboard on its own USB connection", async () => {
    const ids = [0x8071, 0x8101, 0x2201];
    const usb = { ...keyboard, slot: 0xff, name: "PRO K/DA", dpi: device.dpi, read_only: true, features: ids.map((id) => ({ id, kind: 0, version: 0 })) };
    const cable = { ...receiver, product_id: 0xc339, name: "USB cable", bolt: false, direct: true, open_slots: [0xff], unsupported: [usb] };
    live = { battery: null, dpi: 1000, saved_dpi: null, lighting: { brightness: 50, on: true, control: 0 }, host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };
    await open({ device: usb, receiver: cable });
    expect(screen.getByText(/Keyboard · on its USB cable/)).toBeTruthy();
    expect(screen.getByText("Read-only.")).toBeTruthy();
    expect(screen.queryByRole("spinbutton", { name: "DPI" })).toBeNull();
    expect(screen.queryByRole("button", { name: /Drive the lights/ })).toBeNull();
    expect(api.logitechLive).toHaveBeenCalledWith(0xc339, 0xff);
  });

  it("says when a program drives the lights", async () => {
    live = { battery: null, dpi: null, saved_dpi: null, lighting: { brightness: 50, on: false, control: 3 }, host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };
    await open({ device: keyboard, receiver: { ...receiver, unsupported: [keyboard] } });
    const card = screen.getByRole("heading", { name: /Lighting/ }).closest("section")!;
    expect(card.textContent).toContain("A program, such as G HUB");
    expect(card.textContent).toContain("lights off");
  });
});

describe("a Logitech keyboard whose lights PeriHub can drive", () => {
  const effect = (index: number, id: number, caps: number, period_ms: number) => ({ index, id, caps, period_ms });
  const keys = [...Array.from({ length: 111 }, (_, i) => i + 1), 153, 155, 156, 157, 158, 180, 181, 210];
  const lighting = {
    brightness: { min: 0, max: 100, steps: 5, on_off: false },
    effects: {
      zones: [
        {
          index: 0,
          location: 1,
          effects: [
            effect(0, 0x00, 0, 0),
            effect(1, 0x01, 0x0001, 0),
            effect(2, 0x0a, 0xc001, 7691),
            effect(3, 0x15, 0xc005, 992),
            effect(4, 0x16, 0xdce1, 30),
            effect(5, 0x17, 0, 50),
          ],
        },
        { index: 1, location: 2, effects: [effect(0, 0x00, 0, 0), effect(1, 0x01, 0x0001, 0), effect(2, 0x0a, 0xc001, 7691)] },
      ],
      startup: null,
      shutdown: null,
      idle_s: 60,
      sleep_s: 270,
    },
    keys,
    layout: 4,
    raw: [],
    errors: [],
  };
  const features = [0x8040, 0x8071, 0x8081, 0x8101].map((id) => ({ id, kind: 0, version: 0 }));
  const keyboard = { ...device, name: "G915 X LS", kind: 0, dpi: null, features, lighting };
  const props = { device: keyboard, receiver: { ...receiver, product_id: 0xc547, unsupported: [keyboard] } };
  const host = (look: LogitechLive["host"] extends infer H ? (H extends { look: infer L } ? L : never) : never) => ({
    look,
    power: "full" as const,
    idle_events: 0,
    active_events: 0,
    retaken: 0,
    shown: 0,
    resets: 0,
  });

  beforeEach(() => {
    live = {
      battery: { percent: 89, estimated: false, state: "discharging" },
      dpi: null,
      saved_dpi: null,
      lighting: { brightness: 100, on: null, control: 0 },
      host: null,
      gave_back: null,
    saved_look: null,
    host_log: null,
    drive_at_start: false,
    waiting: null,
    };
    api.logitechDriveLights.mockImplementation(async (_r: number, _s: number, look) => {
      live = { ...live, host: host(look), lighting: { brightness: 100, on: null, control: 3 } };
    });
    api.logitechGiveBackLights.mockImplementation(async () => {
      live = { ...live, host: null, lighting: { brightness: 100, on: null, control: 0 } };
    });
  });

  function select(name: string) {
    return screen.getByRole("combobox", { name }) as HTMLSelectElement;
  }

  it("says PeriHub drives the lights while it has them in host mode, a program otherwise (issue #30)", async () => {
    const look = { zones: [{ zone: 0, effect: 1, color: "#00ff00", period_ms: null, direction: null }], keys: [] };
    live = { ...live, host: host(look), lighting: { brightness: 100, on: null, control: 3 } };
    await open(props);
    const driver = () => screen.getByText("Lights driven by").nextElementSibling!.textContent;
    expect(driver()).toBe("PeriHub");
    cleanup();
    live = { ...live, host: null };
    await open(props);
    expect(driver()).toBe("A program, such as G HUB");
  });

  it("offers nothing that changes the lights in read-only mode", async () => {
    readOnly.on = true;
    try {
      await open(props);
      expect(screen.getByText(/Read-only mode is on/)).toBeTruthy();
      const drive = screen.getByRole("button", { name: "Drive the lights" }) as HTMLButtonElement;
      expect(drive.disabled).toBe(true);
      expect((screen.getByRole("button", { name: "Set brightness" }) as HTMLButtonElement).disabled).toBe(true);
      await fireEvent.click(drive);
      expect(api.logitechDriveLights).not.toHaveBeenCalled();
    } finally {
      readOnly.on = false;
    }
  });

  it("reads the keyboard's lighting memory again and says so when a save was undone before it was kept", async () => {
    acceptNoWarranty("lights-memory:G915 X LS");
    const memory = (idle_s: number, pending_undo: boolean) => ({ current: { startup: null, shutdown: null, idle_s, sleep_s: null }, pending_undo });
    live = { ...live, light_memory: memory(60, false) };
    api.logitechSaveLightMemory.mockImplementation(async () => {
      live = { ...live, light_memory: memory(600, true) };
      return live.light_memory;
    });
    api.logitechKeepLightMemory.mockImplementation(async () => {
      live = { ...live, light_memory: memory(60, false) };
      return false;
    });
    await open(props);
    const dim = () => screen.getByRole("spinbutton", { name: /dim/i }) as HTMLInputElement;
    expect(dim().value).toBe("1");
    await fireEvent.input(dim(), { target: { value: "10" } });
    await fireEvent.click(screen.getByRole("button", { name: /Save to the keyboard/ }));
    await wait(0);
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(dim().value).toBe("1");
    expect(screen.getByText(/PeriHub had already started to undo it/)).toBeTruthy();
  });

  it("takes the lights over after the No warranty box, with a fixed colour on each zone", async () => {
    await open(props);
    const card = screen.getByRole("heading", { name: /Lighting/ }).closest("section")!;
    expect(card.textContent).toContain("Experimental");
    expect(screen.getByText(/It can drive its lights/)).toBeTruthy();
    // The keys offer per-key colours; the wave has no inward or outward direction on this keyboard.
    expect([...select("Effect, Keys").options].map((o) => o.text)).toEqual([
      "Off",
      "Fixed colour",
      "Colours per key",
      "Breathing",
      "Colour cycle",
      "Colour wave",
      "Ripple",
    ]);
    await fireEvent.click(screen.getByRole("button", { name: "Drive the lights" }));
    expect(api.logitechDriveLights).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(screen.getByRole("button", { name: "Continue" }));
    await wait(0);
    expect(api.logitechDriveLights).toHaveBeenCalledWith(0xc547, 1, {
      zones: [
        { zone: 0, effect: 1, color: "#ffffff", period_ms: null, direction: null },
        { zone: 1, effect: 1, color: "#ffffff", period_ms: null, direction: null },
      ],
      keys: [],
    });
    expect(screen.getByText("PeriHub drives the lights")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Give the lights back" }));
    await wait(0);
    expect(api.logitechGiveBackLights).toHaveBeenCalledWith(0xc547, 1);
    expect(screen.queryByText("PeriHub drives the lights")).toBeNull();
  });

  it("sends a wave with its period and direction, and colours per group of keys", async () => {
    acceptNoWarranty("lights:G915 X LS");
    await open(props);
    await fireEvent.change(select("Effect, Logo"), { target: { value: "10" } });
    await fireEvent.input(screen.getByRole("spinbutton", { name: "Seconds" }), { target: { value: "3" } });
    await fireEvent.change(select("Effect, Keys"), { target: { value: "-1" } });
    await fireEvent.input(screen.getByLabelText("Colour, Keys"), { target: { value: "#ff0000" } });
    await fireEvent.input(screen.getByLabelText("Letters"), { target: { value: "#0000ff" } });
    await fireEvent.click(screen.getByRole("button", { name: "Drive the lights" }));
    await wait(0);
    const look = api.logitechDriveLights.mock.calls[0][2];
    expect(look.zones).toEqual([
      { zone: 0, effect: 1, color: "#ff0000", period_ms: null, direction: null },
      { zone: 1, effect: 0x0a, color: "#ffffff", period_ms: 3000, direction: null },
    ]);
    // The logo follows its own zone: its key is not among the colours per key.
    expect(look.keys).toHaveLength(keys.length - 1);
    expect(look.keys.filter(([, c]: [number, string]) => c === "#0000ff").map(([k]: [number, string]) => k)).toEqual(
      Array.from({ length: 26 }, (_, i) => i + 1),
    );
    expect(look.keys.find(([k]: [number, string]) => k === 210)).toBeUndefined();
    expect(screen.queryByLabelText("Logo")).toBeNull();

    await fireEvent.change(select("Effect, Keys"), { target: { value: "22" } });
    expect([...select("Direction").options].map((o) => o.value)).toEqual(["0", "1", "6", "2", "7", "3", "8"]);
  });

  it("starts from what PeriHub shows, and says when it gave the lights back", async () => {
    const look = {
      zones: [
        { zone: 0, effect: 1, color: "#00ff00", period_ms: null, direction: null },
        { zone: 1, effect: 0, color: null, period_ms: null, direction: null },
      ],
      keys: keys.map((k) => [k, "#00ff00"] as [number, string]),
    };
    live = { ...live, host: { ...host(look), power: "dimmed", retaken: 1 } };
    await open(props);
    expect(select("Effect, Keys").value).toBe("-1");
    expect(select("Effect, Logo").value).toBe("0");
    expect(screen.getByText(/dimmed: nobody is using it/)).toBeTruthy();
    expect(screen.getByText(/taken again 1 time/)).toBeTruthy();
    cleanup();

    live = { ...live, host: null, gave_back: "Logitech G HUB started" };
    await open(props);
    expect(screen.getByText(/PeriHub gave the G915 X LS its own lights back: Logitech G HUB started/)).toBeTruthy();
  });

  it("starts from the last look PeriHub showed, also after a restart, without taking the lights", async () => {
    const look = {
      zones: [
        { zone: 0, effect: 0x16, color: null, period_ms: 5000, direction: 8 },
        { zone: 1, effect: 0x0a, color: "#00ff00", period_ms: 4000, direction: null },
      ],
      keys: [],
    };
    live = { ...live, saved_look: look };
    await open(props);
    expect(select("Effect, Keys").value).toBe("22");
    expect(select("Direction").value).toBe("8");
    expect(select("Effect, Logo").value).toBe("10");
    expect(screen.getByRole("button", { name: "Drive the lights" })).toBeTruthy();
    expect(api.logitechDriveLights).not.toHaveBeenCalled();
  });

  it("says that PeriHub drives the lights at every start, why not now, and how to stop it", async () => {
    const look = { zones: [{ zone: 0, effect: 1, color: "#00ff00", period_ms: null, direction: null }], keys: [] };
    live = { ...live, saved_look: look, drive_at_start: true, waiting: "quit Logitech G HUB first" };
    await open(props);
    expect(screen.getByText(/PeriHub drives these lights at every start/)).toBeTruthy();
    expect(screen.getByText(/Not now: quit Logitech G HUB first/)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Stop driving them" }));
    await wait(0);
    expect(api.logitechGiveBackLights).toHaveBeenCalledWith(0xc547, 1);
  });

  it("sets the brightness", async () => {
    acceptNoWarranty("lights:G915 X LS");
    await open(props);
    await fireEvent.input(screen.getByRole("slider", { name: "Brightness" }), { target: { value: "60" } });
    await fireEvent.click(screen.getByRole("button", { name: "Set brightness" }));
    await wait(0);
    expect(api.logitechSetBrightness).toHaveBeenCalledWith(0xc547, 1, 60);
  });

  it("waits while the keyboard is asleep", async () => {
    await open({ ...props, receiver: { ...props.receiver, open_slots: [] } });
    expect(screen.getByText(/press a key or turn it on to change its lights/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Drive the lights" })).toBeNull();
  });
});

describe("a Logitech device PeriHub knows by its features", () => {
  it("shows what it is, what it can do, its battery and DPI now, and offers a test report", async () => {
    await open();
    expect(screen.getByRole("heading", { name: "Logitech MX Master 3S" })).toBeTruthy();
    expect(screen.getByText(/Mouse · through its Logi Bolt receiver, slot 1/)).toBeTruthy();
    expect(screen.getByText("80%")).toBeTruthy();
    expect(screen.getAllByText("1000")[0]).toBeTruthy();
    const items = screen.getAllByRole("listitem").map((li) => li.textContent);
    expect(items).toEqual([
      "Battery level",
      "Adjustable DPI",
      "SmartShift wheel",
      "High-resolution wheel",
      "Thumb wheel",
      "Programmable buttons and keys",
    ]);
    expect(screen.getByText(/And 1 more feature PeriHub has no name for yet/)).toBeTruthy();
    expect(screen.getByText("200 to 8000, in steps of 50")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy test report" })).toBeTruthy();
  });

  it("asks for the No warranty box before the first DPI change only", async () => {
    await open({ device: { ...device, name: "MX Anywhere 3" } });
    await fireEvent.input(dpiBox(), { target: { value: "1600" } });
    await fireEvent.click(screen.getByRole("button", { name: "Set DPI" }));
    expect(api.logitechSetDpi).not.toHaveBeenCalled();
    expect(screen.getByRole("note").textContent).toContain("accepts no responsibility for any damage");
    const confirm = screen.getAllByRole("button", { name: "Set DPI" }).at(-1) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(confirm);
    await wait(0);
    expect(api.logitechSetDpi).toHaveBeenCalledWith(0xc548, 1, 1600);
    expect(screen.getByText("DPI set to 1600.")).toBeTruthy();
    expect(screen.getByText(/PeriHub sets 1600 DPI every time the MX Anywhere 3 connects/)).toBeTruthy();

    // The second change goes straight to the device.
    await fireEvent.input(dpiBox(), { target: { value: "2400" } });
    await fireEvent.click(screen.getByRole("button", { name: "Set DPI" }));
    await wait(0);
    expect(api.logitechSetDpi).toHaveBeenLastCalledWith(0xc548, 1, 2400);
    expect(screen.queryByRole("note")).toBeNull();
  });

  it("puts the device's own DPI back", async () => {
    acceptNoWarranty("dpi:MX Master 3S");
    live = { ...live, dpi: 1600, saved_dpi: 1600 };
    await open();
    await fireEvent.click(screen.getByRole("button", { name: "Back to the device's own DPI" }));
    await wait(0);
    expect(api.logitechResetDpi).toHaveBeenCalledWith(0xc548, 1);
    expect(screen.queryByText(/PeriHub sets 1600 DPI/)).toBeNull();
  });

  it("waits for a device that is asleep", async () => {
    await open({ receiver: { ...receiver, open_slots: [] } });
    expect(api.logitechLive).not.toHaveBeenCalled();
    expect(screen.getByText(/The MX Master 3S is asleep: move it or turn it on/)).toBeTruthy();
  });

  it("warns that Solaar may undo what PeriHub sets", async () => {
    await open({ programs: ["Solaar"] });
    expect(screen.getByText("Solaar is running.")).toBeTruthy();
  });

  it("only reads a device without adjustable DPI", async () => {
    await open({ device: { ...device, dpi: null } });
    expect(screen.getByText("Not supported yet:")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Set DPI" })).toBeNull();
  });

  it("shows the onboard memory format of a device that has one", async () => {
    const onboard = {
      memory_model: 1,
      profile_format: 5,
      macro_format: 1,
      profile_count: 5,
      rom_profile_count: 5,
      button_count: 13,
      sector_count: 16,
      sector_size: 255,
      has_gshift: false,
      has_dpi_shift: true,
    };
    await open({ device: { ...device, onboard } });
    expect(screen.getByText(/5 profiles, profile format 5,\s+255-byte sectors/)).toBeTruthy();
    // Its active profile sets the DPI: PeriHub does not change it.
    expect(screen.queryByRole("button", { name: "Set DPI" })).toBeNull();
    expect(screen.getByText("Not supported yet:")).toBeTruthy();
  });

  it("says when the device is gone", async () => {
    await open({ receiver: null, device: null });
    expect(screen.getByText(/This device is not connected, or it is asleep/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Copy test report" })).toBeNull();
  });
});

describe("a Logitech keyboard with G keys (issue #157)", () => {
  const g915: UnsupportedReceiverDevice = {
    ...device,
    name: "G915 WIRELESS RGB MECHANICAL GAMING KEYBOARD",
    kind: 0,
    dpi: null,
    features: [0x8010, 0x8020, 0x8030, 0x8081, 0x8100].map((id) => ({ id, kind: 0, version: 0 })),
  };

  it("lets the user assign software macros per M bank, enables after No warranty, and gives them back", async () => {
    const gkeys = {
      info: { g_keys: 5, m_keys: 3, mr: true },
      settings: { enabled: false, banks: [], mr: 0 },
      active: false,
      bank: 1,
      presses: 0,
      last: null,
      waiting: null,
    };
    live = {
      battery: null,
      dpi: null,
      saved_dpi: null,
      lighting: null,
      host: null,
      gave_back: null,
      saved_look: null,
      host_log: null,
      drive_at_start: false,
      waiting: null,
      gkeys,
    };
    api.logitechSetGkeys.mockImplementation(async (_r: number, _s: number, settings: typeof gkeys.settings) => {
      live = { ...live, gkeys: { ...gkeys, settings, active: settings.enabled } };
    });
    acceptNoWarranty(`gkeys:${g915.name}`);
    await open({ device: g915, receiver: { ...receiver, product_id: 0xc541, unsupported: [g915] } });

    expect(screen.getByRole("heading", { name: /G keys/ })).toBeTruthy();
    const g1 = screen.getByRole("combobox", { name: "G1 (M1)" }) as HTMLSelectElement;
    await fireEvent.change(g1, { target: { value: "110" } });
    await fireEvent.click(screen.getByRole("button", { name: "Use the G keys" }));
    await wait(0);

    expect(api.logitechSetGkeys).toHaveBeenCalledWith(0xc541, 1, {
      enabled: true,
      banks: [
        [0x6e, 0, 0, 0, 0],
        [0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0],
      ],
      mr: 0,
    });
    expect(screen.getByText(/PeriHub gets the G keys/)).toBeTruthy();

    await fireEvent.click(screen.getByRole("button", { name: "Give the G keys back" }));
    await wait(0);
    expect(api.logitechSetGkeys).toHaveBeenLastCalledWith(0xc541, 1, {
      enabled: false,
      banks: [
        [0x6e, 0, 0, 0, 0],
        [0, 0, 0, 0, 0],
        [0, 0, 0, 0, 0],
      ],
      mr: 0,
    });
  });
});

describe("the G keys page in another language", () => {
  afterEach(() => loadLanguage("en"));

  it("is translated, with the number of presses in the plural of the language", async () => {
    const g915: UnsupportedReceiverDevice = {
      ...device,
      name: "G915 WIRELESS RGB MECHANICAL GAMING KEYBOARD",
      kind: 0,
      dpi: null,
      features: [0x8010, 0x8020, 0x8030].map((id) => ({ id, kind: 0, version: 0 })),
    };
    live = {
      battery: null,
      dpi: null,
      saved_dpi: null,
      lighting: null,
      host: null,
      gave_back: null,
      saved_look: null,
      host_log: null,
      drive_at_start: false,
      waiting: null,
      gkeys: {
        info: { g_keys: 5, m_keys: 3, mr: true },
        settings: { enabled: true, banks: [], mr: 0 },
        active: true,
        bank: 1,
        presses: 2,
        last: "G1",
        waiting: null,
      },
    };
    await loadLanguage("de");
    await open({ device: g915, receiver: { ...receiver, product_id: 0xc541, unsupported: [g915] } });

    expect(screen.getByRole("heading", { name: "G-Tasten" })).toBeTruthy();
    expect(screen.getByText(/PeriHub übernimmt die G-Tasten/)).toBeTruthy();
    expect(screen.getByText(/2 Tastendrücke/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "G-Tasten speichern" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "G-Tasten zurückgeben" })).toBeTruthy();
    expect(screen.getByRole("combobox", { name: "G1 (M1)" }).textContent).toContain("Nichts");
    expect(screen.getByRole("heading", { name: "Was PeriHub gelesen hat" })).toBeTruthy();
    expect(document.body.textContent).not.toContain("Give the G keys back");
  });
});

describe("the wheels and buttons of an MX mouse (issue #179)", () => {
  const control = (cid: number, targets: number[], extra: Partial<MouseControl> = {}): MouseControl => ({
    cid,
    task: 0,
    flags: targets.length ? 0x31 : 0x01,
    position: 0,
    group: targets.length ? 3 : 0,
    group_mask: targets.length ? 0x04 : 0,
    mapped_to: cid,
    reporting: 0,
    targets,
    ...extra,
  });
  const controls = (): MouseControls => ({
    smartshift: { free_spin: false, threshold: 10, default_threshold: 10 },
    hires_wheel: { multiplier: 15, has_invert: true, has_ratchet_switch: true, high_resolution: false, inverted: false, diverted: false, ratchet: true },
    thumbwheel: { diverted: false, inverted: false },
    controls: [
      control(0x50, [], {flags: 0x20}),
      control(0x53, [0x53, 0x52, 0x56]),
      control(0xc3, [0xc3, 0xc4], { reporting: 0x01, flags: 0x131 }),
    ],
    replies: ["2110 function 0: 02 0a 0a"],
    read_errors: [],
  });
  const none: ControlsWanted = { smartshift: null, high_resolution: null, wheel_inverted: null, thumb_inverted: null, remaps: [] };
  const mx = { ...device, name: "MX Master 3S For Business", easy_switch: { hosts: 3, current: 0 } };

  beforeEach(() => {
    live = { ...live, controls: controls(), controls_changeable: true, actions_changeable: true, software_buttons: [0x53,0xc3], saved_controls: none };
    api.logitechSetControl.mockImplementation(async (_r: number, _s: number, change: { kind: string; control?: number; to?: number }) => {
      if (change.kind === "remap") {
        const c = controls();
        c.controls[1].mapped_to = change.to!;
        live = { ...live, controls: c, saved_controls: { ...none, remaps: [{ control: change.control!, to: change.to! }] } };
      }
    });
    api.logitechResetControls.mockImplementation(async () => {
      live = { ...live, controls: controls(), saved_controls: none };
    });
  });

  function card() {
    return screen.getByRole("heading", { name: /Wheels and buttons/ }).closest("section")!;
  }

  it("shows the wheels, buttons and Easy-Switch as the mouse reports them", async () => {
    await open({ device: mx, receiver: { ...receiver, unsupported: [mx] } });
    const text = card().textContent!;
    expect(text).toContain("Experimental");
    expect(text).toContain("ratchet, spins freely past 10");
    expect(text).toContain("high resolution off (15 steps per notch)");
    expect(text).toContain("Ratchet switch: ratcheted.");
    expect(text).toContain("the thumb wheel set to volume and to zoom");
    expect(screen.getByText("3 computers, connected to computer 1")).toBeTruthy();
    expect(text).toContain("taken by another program");
    // The left click has no choice; back can do what middle click and forward do.
    expect(screen.queryByRole("combobox", { name: "What Left click does" })).toBeNull();
    const back = screen.getByRole("combobox", { name: "What Back does" }) as HTMLSelectElement;
    expect([...back.options].map((o) => o.textContent)).toEqual(["Its own action", "Middle click", "Forward"]);
  });

  it("asks for the No warranty box, then remaps a button and puts the mouse's own back", async () => {
    await open({ device: mx, receiver: { ...receiver, unsupported: [mx] } });
    const back = screen.getByRole("combobox", { name: "What Back does" }) as HTMLSelectElement;
    await fireEvent.change(back, { target: { value: String(0x56) } });
    expect(api.logitechSetControl).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(screen.getByRole("button", { name: "Change it" }));
    await wait(0);
    expect(api.logitechSetControl).toHaveBeenCalledWith(0xc548, 1, { kind: "remap", control: 0x53, to: 0x56 });
    expect(screen.getByText("Back now does Forward.")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Back to the device's own wheels and buttons" }));
    await wait(0);
    expect(api.logitechResetControls).toHaveBeenCalledWith(0xc548, 1);
  });

  it("sends the ratchet, the scrolling and the thumb wheel as set on the page", async () => {
    acceptNoWarranty("controls:MX Master 3S For Business");
    await open({ device: mx, receiver: { ...receiver, unsupported: [mx] } });
    await fireEvent.click(screen.getByRole("checkbox", { name: "Always ratchet" }));
    await fireEvent.click(screen.getByRole("button", { name: "Set the ratchet" }));
    await wait(0);
    expect(api.logitechSetControl).toHaveBeenLastCalledWith(0xc548, 1, { kind: "smart_shift", free_spin: false, threshold: 255 });
    await fireEvent.click(screen.getByRole("checkbox", { name: "High resolution" }));
    await fireEvent.click(screen.getByRole("button", { name: "Set scrolling" }));
    await wait(0);
    expect(api.logitechSetControl).toHaveBeenLastCalledWith(0xc548, 1, { kind: "hires_wheel", high_resolution: true, inverted: false });
    const thumb = screen.getAllByRole("checkbox", { name: "Scroll the other way" }).at(-1)!;
    await fireEvent.click(thumb);
    await fireEvent.click(screen.getByRole("button", { name: "Set the thumb wheel" }));
    await wait(0);
    expect(api.logitechSetControl).toHaveBeenLastCalledWith(0xc548, 1, { kind: "thumbwheel", inverted: true });
  });

  it("offers only the Fn keys on an office keyboard", async () => {
    acceptNoWarranty("controls:MX Keys");
    const keyboard = { ...mx, name: "MX Keys", kind: 0, dpi: null };
    live = {
      ...live, dpi: null, actions_changeable: false, fn_keys_only: true,
      controls: { ...controls(), hires_scrolling: false, fn_swap: { media_first: true, feature: 0x40a3, host: 0 } },
    };
    await open({ device: keyboard, receiver: { ...receiver, unsupported: [keyboard] } });
    // Not the texts for the wheels: this keyboard keeps the setting, and PeriHub does not set it again.
    expect(card().textContent).toContain("PeriHub sets it once, for this computer");
    expect(card().textContent).not.toContain("sets them again every time it connects");
    expect(document.body.textContent).toContain("It can change what the F1–F12 keys do without Fn");
    expect(document.body.textContent).not.toContain("PeriHub only reads this device.");
    expect(screen.queryByRole("combobox", { name: "What Back does" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Set scrolling" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Set the ratchet" })).toBeNull();
    await fireEvent.click(screen.getByRole("checkbox", { name: "Use F1–F12 as standard function keys" }));
    await fireEvent.click(screen.getByRole("button", { name: "Set the F keys" }));
    await wait(0);
    expect(api.logitechSetControl).toHaveBeenLastCalledWith(0xc548, 1, { kind: "fn_swap", media_first: false });
  });

  it("shows a keyboard's settings as the keyboard has them", async () => {
    const keyboard = { ...mx, name: "Alto Keys K98M", kind: 0, dpi: null };
    live = {
      ...live, dpi: null, actions_changeable: false, fn_keys_only: true,
      controls: { ...controls(), fn_swap: { media_first: false, feature: 0x40a3, host: 0 }, backlight: { on: true, level: 3, levels: 8 } },
    };
    await open({ device: keyboard, receiver: { ...receiver, unsupported: [keyboard] } });
    const checked = (name: string) => (screen.getByRole("checkbox", { name }) as HTMLInputElement).checked;
    expect([checked("Backlight on"), checked("Use F1–F12 as standard function keys")]).toEqual([true, true]);
    expect((screen.getByRole("slider", { name: "Backlight level" }) as HTMLInputElement).value).toBe("3");
  });

  it("sets a keyboard's backlight after the No warranty box", async () => {
    const keyboard = { ...mx, name: "Alto Keys K98M", kind: 0, dpi: null };
    live = {
      ...live, dpi: null, actions_changeable: false, fn_keys_only: true,
      controls: { ...controls(), fn_swap: { media_first: false, feature: 0x40a3, host: 0 }, backlight: { on: false, level: 0, levels: 8 } },
    };
    await open({ device: keyboard, receiver: { ...receiver, unsupported: [keyboard] } });
    expect(document.body.textContent).toContain("It can change the backlight and what the F1–F12 keys do");
    const level = screen.getByRole("slider", { name: "Backlight level" }) as HTMLInputElement;
    expect([level.min, level.max, level.disabled]).toEqual(["0", "7", true]);
    await fireEvent.click(screen.getByRole("checkbox", { name: "Backlight on" }));
    await fireEvent.input(level, { target: { value: "5" } });
    vi.mocked(api.logitechSetControl).mockClear();
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled;
    await fireEvent.click(screen.getByRole("button", { name: "Set the backlight" }));
    // The question is under the buttons: it is brought into view.
    expect(scrolled).toHaveBeenCalled();
    expect(api.logitechSetControl).not.toHaveBeenCalled();
    expect(card().textContent).toContain("Change the backlight of the Alto Keys K98M?");
    await fireEvent.click(card().querySelector(".ask input[type=checkbox]")!);
    await fireEvent.click(screen.getByRole("button", { name: "Change it" }));
    await wait(0);
    expect(api.logitechSetControl).toHaveBeenLastCalledWith(0xc548, 1, { kind: "backlight", on: true, level: 5 });
  });

  it("explains per-app actions before confirmation and shows a failed save", async () => {
    // A different warranty key so an earlier test cannot accept this prompt.
    const mouse = { ...mx, name: "MX rule test" };
    await open({ device: mouse });
    expect(screen.getByText(/only while that app is in focus, and in other apps it keeps its own action/)).toBeTruthy();
    const button = screen.getByRole("combobox", { name: "Button" }) as HTMLSelectElement;
    expect([...button.options].map(o => o.textContent)).toEqual(["Back"]);
    await fireEvent.input(screen.getByRole("textbox", { name: "App" }), {target: {value: "Firefox"}});
    await fireEvent.click(screen.getByRole("checkbox", { name: "Ctrl" }));
    await fireEvent.click(screen.getByRole("button", { name: "Assign action" }));
    expect(api.logitechSetActions).not.toHaveBeenCalled();
    api.logitechSetActions.mockRejectedValueOnce("button read-back differs");
    await fireEvent.click(screen.getByRole("checkbox", {name: /I have read this/}));
    await fireEvent.click(screen.getByRole("button", {name: "Change it"}));
    await wait(0);
    expect(api.logitechSetActions).toHaveBeenCalledWith(0xc548, 1, [
      {control: 0x53, app: "firefox", gesture: null, action: {type: "keys", key: 6, modifiers: 1}},
    ]);
    expect(screen.getByRole("alert").textContent).toContain("button read-back differs");
    expect(screen.queryByText("Software actions saved.")).toBeNull();
  });

  it("edits a gesture for an owned button and offers restore for software-only rules", async () => {
    acceptNoWarranty("controls:MX Master 3S For Business");
    live = { ...live, taken_buttons: [0xc3], saved_controls: { ...none, actions: [
      {control: 0xc3, app: null, gesture: "up", action: {type: "media", usage: 0xe9}},
    ] } };
    await open({ device: mx });
    await fireEvent.change(screen.getByRole("combobox", {name: "Button"}), {target: {value: "195"}});
    await fireEvent.change(screen.getByRole("combobox", {name: "Gesture"}), {target: {value: "up"}});
    await fireEvent.change(screen.getByRole("combobox", {name: "Action"}), {target: {value: "nothing"}});
    await fireEvent.click(screen.getByRole("button", {name: "Assign action"}));
    await wait(0);
    expect(api.logitechSetActions).toHaveBeenCalledWith(0xc548, 1, [{control: 0xc3, app: null, gesture: "up", action: {type: "nothing"}}]);
    expect(screen.getByRole("button", {name: "Back to the device's own wheels and buttons"})).toBeTruthy();
  });

  it("gives the thumb wheel a sideways scroll for one app", async () => {
    acceptNoWarranty("controls:MX Master 3S For Business");
    live = { ...live, software_buttons: [0x53, 0xc3, 0x2150] };
    await open({ device: mx });
    const button = screen.getByRole("combobox", { name: "Button" }) as HTMLSelectElement;
    expect([...button.options].map(o => o.textContent)).toEqual(["Back", "Thumb wheel"]);
    await fireEvent.change(button, { target: { value: String(0x2150) } });
    const action = screen.getByRole("combobox", { name: "Action" }) as HTMLSelectElement;
    expect([...action.options].map(o => o.textContent)).toEqual(["Scroll sideways", "Zoom", "Volume", "Do nothing"]);
    await fireEvent.change(action, { target: { value: "zoom" } });
    await fireEvent.input(screen.getByRole("spinbutton", { name: "Rotation per step" }), { target: { value: "8" } });
    await fireEvent.input(screen.getByRole("textbox", { name: "App" }), { target: { value: "GIMP" } });
    await fireEvent.click(screen.getByRole("button", { name: "Assign action" }));
    await wait(0);
    expect(api.logitechSetActions).toHaveBeenCalledWith(0xc548, 1, [
      { control: 0x2150, app: "gimp", gesture: null, action: { type: "zoom", step: 8 } },
    ]);
  });

  it("says the thumb wheel is PeriHub's while it has it", async () => {
    live = { ...live, taken_buttons: [0x2150], controls: { ...controls(), thumbwheel: { diverted: true, inverted: false } },
      saved_controls: { ...none, actions: [{ control: 0x2150, app: null, gesture: null, action: { type: "volume", step: 5 } }] } };
    await open({ device: mx });
    expect(card().textContent).toContain("PeriHub handles the thumb wheel's movement now");
    expect(card().textContent).toContain("Thumb wheel · press · All apps · Volume, every 5");
  });

  it("asks for a test report before software actions on another MX model", async () => {
    live = { ...live, actions_changeable: false };
    const other = { ...mx, name: "MX Master 3" };
    await open({ device: other });
    expect(card().textContent).toContain("Needs a test report");
    expect(card().textContent).toContain("turned on only for the MX Master 3S For Business");
    expect(screen.queryByRole("button", { name: "Assign action" })).toBeNull();
  });

  it("only shows them on a device PeriHub does not change", async () => {
    live = { ...live, controls_changeable: false };
    await open({ device: mx, receiver: { ...receiver, unsupported: [mx] } });
    expect(card().textContent).toContain("Read-only");
    expect(card().querySelectorAll("button, input, select").length).toBe(0);
  });

  it("offers nothing that changes them in read-only mode", async () => {
    readOnly.on = true;
    try {
      acceptNoWarranty("controls:MX Master 3S For Business");
      await open({ device: mx, receiver: { ...receiver, unsupported: [mx] } });
      expect((screen.getByRole("button", { name: "Set the ratchet" }) as HTMLButtonElement).disabled).toBe(true);
      expect((screen.getByRole("combobox", { name: "What Back does" }) as HTMLSelectElement).disabled).toBe(true);
    } finally {
      readOnly.on = false;
    }
  });
});
