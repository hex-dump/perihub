import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  peripheralInfo: vi.fn(),
  peripheralChange: vi.fn(),
  peripheralKeepChanges: vi.fn(),
  peripheralUndo: vi.fn(),
  peripheralSetBlind: vi.fn(),
  peripheralPutBackBlind: vi.fn(),
  appSettings: vi.fn(),
  ledMaps: vi.fn(),
  ledMapGet: vi.fn(),
  ledMapSelect: vi.fn(),
  ledMapSave: vi.fn(),
  ledMapDelete: vi.fn(),
  ledMapParse: vi.fn(),
  ledMapText: vi.fn(),
  exportLedMap: vi.fn(),
  importLedMap: vi.fn(),
  copyText: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({
  ...(await original<typeof import("../lib/api")>()),
  api,
}));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.7.0" }));
api.appSettings.mockResolvedValue({ system: "linux x86_64" });

import type { BlindValue, KeyAction, LedMap, LedMapChoices, PeripheralInfo } from "../lib/api";
import { peripheralTest } from "../lib/testReport";
import Peripheral from "./Peripheral.svelte";

const info: PeripheralInfo = {
  key: "0b05:195c",
  vendor_id: 0x0b05,
  product_id: 0x195c,
  brand: "ASUS",
  model: "ROG Keris",
  kind: "mouse",
  source: "libratbag (MIT)",
  tested: false,
  profiles: 3,
  firmware: "1.02.03",
  battery: null,
  active_profile: 2,
  active_dpi: 2,
  readable: true,
  settings: {
    dpi_levels: [400, 800, 1600, 3200],
    polling_hz: 1000,
    options: { debounce: 1, angle_snapping: 0 },
    leds: [
      { mode: 0, brightness: 100, color: "#ff0000" },
      { mode: 1, brightness: 50, color: "#0000ff" },
    ],
  },
  limits: {
    dpi: { min: 100, max: 16000, step: 100 },
    polling_hz: [125, 250, 500, 1000],
    options: [
      {
        id: "debounce",
        label: "Button response",
        values: [
          [0, "4 ms"],
          [1, "8 ms"],
        ],
      },
      {
        id: "angle_snapping",
        label: "Angle snapping",
        values: [
          [0, "Off"],
          [1, "On"],
        ],
      },
    ],
    leds: [
      {
        name: "LED 1",
        modes: [
          [0, "Static"],
          [1, "Breathing"],
          [2, "Colour cycle"],
        ],
        brightness_step: 25,
        color: true,
      },
      {
        name: "LED 2",
        modes: [
          [0, "Static"],
          [1, "Breathing"],
          [2, "Colour cycle"],
        ],
        brightness_step: 25,
        color: true,
      },
    ],
  },
  buttons: [{ name: "Left", action: "Left" }],
  details: [],
  blind: [],
  editable: true,
  can_save: true,
  changes_stay: false,
  problem: null,
  pending_undo: false,
  raw: ["12 04 00 00 → 12 04 00 00 03 00"],
};

const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  localStorage.clear();
  api.peripheralInfo.mockResolvedValue(info);
  api.peripheralChange.mockImplementation(
    async (_key: string, settings: PeripheralInfo["settings"]) => ({
      ...info,
      settings,
    }),
  );
  api.peripheralKeepChanges.mockResolvedValue(true);
  api.peripheralUndo.mockResolvedValue(info);
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

async function setPolling(hz: number) {
  await fireEvent.click(screen.getByRole("button", { name: `${hz} Hz` }));
}

describe("a mouse of another brand", () => {
  it("shows what was read, says nobody has tried it, and changes nothing by itself", async () => {
    render(Peripheral, { props: { info, error: null } });
    await wait(0);
    expect(screen.getByText("ASUS ROG Keris")).toBeTruthy();
    expect(document.body.textContent).toContain(
      "Nobody has tried PeriHub on the ASUS ROG Keris yet",
    );
    expect(document.body.textContent).toContain("libratbag (MIT)");
    expect(screen.getByText("1.02.03")).toBeTruthy();
    expect(api.peripheralChange).not.toHaveBeenCalled();
    expect(
      (screen.getByRole("button", { name: "Apply" }) as HTMLButtonElement)
        .disabled,
    ).toBe(true);
  });

  it("says a tester confirmed it, keeps the safety checks and still offers the test report", async () => {
    render(Peripheral, { props: { info: { ...info, tested: true }, error: null } });
    await wait(0);
    expect(screen.getByText("Tested")).toBeTruthy();
    expect(document.body.textContent).toContain("A tester confirmed the ASUS ROG Keris on real hardware");
    expect(document.body.textContent).not.toContain("Nobody has tried");
    expect(screen.getByRole("button", { name: "Apply" })).toBeTruthy();
  });

  it("always shows the warning next to Apply, without asking for anything more", async () => {
    render(Peripheral, { props: { info, error: null } });
    expect(document.body.textContent).toContain(
      "sends the change without saving it to the device's memory",
    );
    await setPolling(500);
    await fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await wait(0);
    expect(api.peripheralChange).toHaveBeenCalledWith(
      "0b05:195c",
      { ...info.settings, polling_hz: 500 },
      false,
      2,
    );
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("puts the settings back after 15 seconds unless they are kept", async () => {
    render(Peripheral, { props: { info, error: null } });
    await setPolling(250);
    await fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await wait(0);
    expect(screen.getByRole("alertdialog")).toBeTruthy();
    await wait(15_000);
    expect(api.peripheralUndo).toHaveBeenCalledWith("0b05:195c");
    expect(api.peripheralKeepChanges).not.toHaveBeenCalled();
  });

  it("keeps the change when asked", async () => {
    render(Peripheral, { props: { info, error: null } });
    await setPolling(250);
    await fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await wait(0);
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(20_000);
    expect(api.peripheralKeepChanges).toHaveBeenCalledWith("0b05:195c");
    expect(api.peripheralUndo).not.toHaveBeenCalled();
  });

  it("reads the device again and says so when the change was undone before it was kept", async () => {
    api.peripheralKeepChanges.mockResolvedValue(false);
    render(Peripheral, { props: { info, error: null } });
    await setPolling(250);
    await fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await wait(0);
    const pressed = (hz: number) => screen.getByRole("button", { name: `${hz} Hz` }).getAttribute("aria-pressed");
    expect(pressed(250)).toBe("true");
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(pressed(info.settings.polling_hz!)).toBe("true");
    expect(screen.getByRole("alert").textContent).toMatch(/PeriHub had already started to undo it/);
    expect(document.body.textContent).not.toContain("Changes kept");
  });

  it("saves to memory only after the No warranty box, asked once", async () => {
    render(Peripheral, { props: { info, error: null } });
    await fireEvent.click(
      screen.getByRole("button", { name: "Save to memory…" }),
    );
    const save = screen.getByRole("button", {
      name: "Save to memory",
    }) as HTMLButtonElement;
    expect(save.disabled).toBe(true);
    expect(screen.getByRole("note").textContent).toContain(
      "accepts no responsibility for any damage",
    );
    expect(api.peripheralChange).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(save);
    await wait(0);
    expect(api.peripheralChange).toHaveBeenCalledWith(
      "0b05:195c",
      info.settings,
      true,
      2,
    );
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    await fireEvent.click(
      screen.getByRole("button", { name: "Save to memory…" }),
    );
    await wait(0);
    expect(api.peripheralChange).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("offers no change on a device that answered something unexpected", () => {
    render(Peripheral, {
      props: {
        info: {
          ...info,
          editable: false,
          problem: "unexpected answer: polling rate index 9",
        },
        error: null,
      },
    });
    expect(document.body.textContent).toContain("polling rate index 9");
    expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Save to memory…" }),
    ).toBeNull();
    expect(screen.queryByRole("combobox")).toBeNull();
    expect(document.body.textContent).toContain("PeriHub reads only this one");
    expect(document.body.textContent).not.toContain("changes only this one");
  });

  it("says that the profile in use is the one read and changed", () => {
    render(Peripheral, { props: { info, error: null } });
    expect(document.body.textContent).toContain("PeriHub reads and changes only this one");
  });

  it("does not offer to change the DPI where the device's DPI is not changed", () => {
    render(Peripheral, {
      props: {
        info: { ...info, limits: { ...info.limits, dpi: null } },
        error: null,
      },
    });
    expect(screen.queryByRole("spinbutton")).toBeNull();
    expect(document.body.textContent).toContain("not changed on this device");
  });

  it("shows what a profile stores as it is, also in the test report", () => {
    const g500s: PeripheralInfo = {
      ...info,
      details: [
        ["DPI levels stored", "800 · 1600 · 3200"],
        ["Polling rate stored", "500 Hz"],
      ],
    };
    render(Peripheral, { props: { info: g500s, error: null } });
    expect(document.body.textContent).toContain("DPI levels stored800 · 1600 · 3200");
    const report = peripheralTest(g500s, "0.8.0", "Linux").report;
    expect(report).toContain("DPI levels stored: 800 · 1600 · 3200\nPolling rate stored: 500 Hz");
  });

  it("does not say the profile is changed where only the RAM is", () => {
    render(Peripheral, { props: { info: { ...info, can_save: false, changes_stay: false }, error: null } });
    expect(document.body.textContent).toContain("PeriHub reads only this one");
  });

  it("explains when the device could not be opened", () => {
    render(Peripheral, {
      props: { info: null, error: "ASUS ROG Keris: permission denied" },
    });
    expect(screen.getByText("ASUS ROG Keris: permission denied")).toBeTruthy();
  });

  it("puts every request and answer in the test report", () => {
    const report = peripheralTest(info, "0.7.0", "Linux").report;
    expect(report).toContain(
      "ASUS ROG Keris (mouse), USB ID 0b05:195c, protocol from libratbag (MIT)",
    );
    expect(report).toContain(
      "DPI levels: 400 / 800 / 1600 / 3200, polling: 1000 Hz",
    );
    expect(report).toContain("Button response: 8 ms, Angle snapping: Off");
    expect(report).toContain("  12 04 00 00 → 12 04 00 00 03 00");
  });

  it("puts the whole transcript in the test report instead of the short list, when the core gives one", () => {
    const transcript = '{\n  "format": "perihub-transcript",\n  "version": 1,\n  "events": [\n    {"op":"write","data":"12 04"}\n  ]\n}\n';
    const report = peripheralTest({ ...info, transcript }, "0.9.3", "Linux").report;
    expect(report).toContain('Transcript (every request and answer, for a replay test):\n{\n  "format": "perihub-transcript"');
    expect(report).not.toContain("Requests and answers");
    expect(report).not.toContain("12 04 00 00 → 12 04 00 00 03 00");
  });
});

const rival3: PeripheralInfo = {
  ...info,
  key: "1038:1824",
  vendor_id: 0x1038,
  product_id: 0x1824,
  brand: "SteelSeries",
  model: "Rival 3",
  source: "rivalcfg (WTFPL)",
  tested: false,
  profiles: 1,
  firmware: "1.37",
  active_profile: null,
  active_dpi: null,
  readable: false,
  can_save: false,
  settings: { dpi_levels: [], polling_hz: null, options: {}, leds: [] },
  limits: { dpi: null, polling_hz: [], options: [], leds: [] },
  buttons: [],
  blind: [
    {
      id: "sensitivity",
      label: "Sensitivity presets",
      kind: { type: "dpi", min: 200, max: 8500, step: 100, max_presets: 5 },
      last: null,
    },
    {
      id: "polling_rate",
      label: "Polling rate",
      kind: { type: "choice", values: ["125", "250", "500", "1000"] },
      last: null,
    },
    {
      id: "logo_color",
      label: "Logo LED color",
      kind: { type: "color" },
      last: null,
    },
  ],
};

describe("a mouse that cannot report its settings", () => {
  it("always warns that nothing can be read, checked or undone, and how to go back", () => {
    render(Peripheral, { props: { info: rival3, error: null } });
    expect(document.body.textContent).toContain("cannot report its settings");
    expect(document.body.textContent).toContain(
      "unplug it and plug it back in",
    );
    expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
    expect(
      screen.queryByRole("button", { name: "Save to memory…" }),
    ).toBeNull();
    expect(screen.getAllByText("Last sent: not sent yet").length).toBe(3);
  });

  it("sends one setting at a time, without asking for anything more", async () => {
    api.peripheralSetBlind.mockResolvedValue(rival3);
    render(Peripheral, { props: { info: rival3, error: null } });
    const select = screen.getByRole("combobox", {
      name: "Polling rate",
    }) as HTMLSelectElement;
    select.value = "500";
    await fireEvent.change(select);
    await fireEvent.click(screen.getAllByRole("button", { name: "Send" })[1]);
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenCalledWith(
      "1038:1824",
      "polling_rate",
      { type: "choice", value: "500" },
    );
    expect(screen.queryByRole("checkbox")).toBeNull();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("refuses DPI presets the mouse does not take before sending anything", async () => {
    render(Peripheral, { props: { info: rival3, error: null } });
    const dpi = screen.getByRole("textbox", {
      name: "Sensitivity presets",
    }) as HTMLInputElement;
    dpi.value = "800, 1650";
    await fireEvent.change(dpi);
    await fireEvent.click(screen.getAllByRole("button", { name: "Send" })[0]);
    expect(document.body.textContent).toContain(
      "each from 200 to 8500 DPI in steps of 100",
    );
    dpi.value = "400, 800, 1600, 3200, 6400, 8000";
    await fireEvent.change(dpi);
    await fireEvent.click(screen.getAllByRole("button", { name: "Send" })[0]);
    expect(document.body.textContent).toContain("at most 5 presets");
    expect(api.peripheralSetBlind).not.toHaveBeenCalled();
    dpi.value = "800, 1600";
    await fireEvent.change(dpi);
    await fireEvent.click(screen.getAllByRole("button", { name: "Send" })[0]);
    expect(api.peripheralSetBlind).toHaveBeenCalledWith(
      "1038:1824",
      "sensitivity",
      { type: "dpi", value: [800, 1600] },
    );
  });

  it("offers nothing to send on a read-only connection", () => {
    render(Peripheral, {
      props: { info: { ...rival3, editable: false }, error: null },
    });
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
  });

  it("reports what was last sent and the battery", () => {
    const report = peripheralTest(
      {
        ...rival3,
        battery: { level: 80, charging: true },
        blind: [{ ...rival3.blind[1], last: { type: "choice", value: "500" } }],
      },
      "0.7.0",
      "Linux",
    ).report;
    expect(report).toContain("Battery: 80 %, charging");
    expect(report).toContain("Sent: Polling rate = 500");
    expect(report).toContain("cannot be read back");
  });
});

const g213: PeripheralInfo = {
  ...info,
  key: "046d:c336",
  vendor_id: 0x046d,
  product_id: 0xc336,
  brand: "Logitech",
  model: "G213 Prodigy",
  kind: "keyboard",
  source: "OpenRGB, g810-led, G213Colors and gdevd",
  profiles: 1,
  firmware: null,
  active_profile: null,
  active_dpi: null,
  readable: false,
  can_save: false,
  settings: { dpi_levels: [], polling_hz: null, options: {}, leds: [] },
  limits: { dpi: null, polling_hz: [], options: [], leds: [] },
  buttons: [],
  details: [
    ["HID++ version", "4.2"],
    ["Colour LED effects (8070)", "at index 0c, version 0"],
  ],
  blind: [
    { id: "area-4", label: "Arrows and home keys", kind: { type: "color" }, last: null },
    {
      id: "effect",
      label: "Effect",
      kind: { type: "choice", values: ["Off", "Colour cycle", "Wave, left to right"] },
      last: null,
    },
    {
      id: "speed",
      label: "Time of one cycle (ms), for the effect sent last",
      kind: { type: "range", min: 1000, max: 20000, step: 100 },
      last: null,
    },
  ],
};

describe("a keyboard that cannot report its lighting", () => {
  it("warns about a keyboard, not a mouse, and says how to go back", () => {
    render(Peripheral, { props: { info: g213, error: null } });
    const text = document.body.textContent ?? "";
    expect(text).toContain("The Logitech G213 Prodigy cannot report its settings");
    expect(text).toContain("until the keyboard is unplugged");
    expect(text).toContain("its sources say the keyboard forgets what was sent");
    expect(text).toContain("saved in the keyboard, unplug it and plug it back in");
    expect(text).not.toContain("mouse");
    expect(text).not.toContain("rivalcfg");
    expect(text).toContain("Colour LED effects (8070)");
    expect(screen.queryByRole("button", { name: "Save to memory…" })).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("sends a colour, an effect and a time one at a time, and refuses a time out of range", async () => {
    api.peripheralSetBlind.mockResolvedValue(g213);
    render(Peripheral, { props: { info: g213, error: null } });
    const send = () => screen.getAllByRole("button", { name: "Send" });
    await fireEvent.click(send()[0]);
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenLastCalledWith("046d:c336", "area-4", {
      type: "color",
      value: "#ffffff",
    });
    const effect = screen.getByRole("combobox", { name: "Effect" }) as HTMLSelectElement;
    effect.value = "Wave, left to right";
    await fireEvent.change(effect);
    await fireEvent.click(send()[1]);
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenLastCalledWith("046d:c336", "effect", {
      type: "choice",
      value: "Wave, left to right",
    });
    const time = screen.getByRole("textbox", {
      name: "Time of one cycle (ms), for the effect sent last",
    }) as HTMLInputElement;
    time.value = "1050";
    await fireEvent.change(time);
    await fireEvent.click(send()[2]);
    expect(document.body.textContent).toContain("from 1000 to 20000 in steps of 100");
    expect(api.peripheralSetBlind).toHaveBeenCalledTimes(2);
    time.value = "2500";
    await fireEvent.change(time);
    await fireEvent.click(send()[2]);
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenLastCalledWith("046d:c336", "speed", { type: "number", value: 2500 });
  });

  it("offers nothing to send when the lighting is not where the sources send it", () => {
    render(Peripheral, {
      props: {
        info: { ...g213, editable: false, problem: "the keyboard lists the colour LED effects (8070) at index 0d" },
        error: null,
      },
    });
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
    expect(document.body.textContent).toContain("at index 0d");
  });

  it("puts what was sent and the version into the test report", () => {
    const report = peripheralTest(
      {
        ...g213,
        blind: [{ ...g213.blind[1], last: { type: "choice", value: "Colour cycle" } }],
      },
      "0.9.7",
      "Windows",
    ).report;
    expect(report).toContain("Device: Logitech G213 Prodigy (keyboard), USB ID 046d:c336, protocol from OpenRGB, g810-led, G213Colors and gdevd");
    expect(report).toContain("Settings: this device cannot be read back; PeriHub sends them one at a time");
    expect(report).toContain("Sent: Effect = Colour cycle");
    expect(report).toContain("HID++ version: 4.2");
    expect(report).toContain("Changes: available (experimental)");
  });
});

const apexPro: PeripheralInfo = {
  ...g213,
  key: "1038:1610",
  vendor_id: 0x1038,
  product_id: 0x1610,
  brand: "SteelSeries",
  model: "Apex Pro",
  source: "OpenRGB (facts only) and apex-tux",
  firmware: "1.2.3",
  readable: true,
  settings: { dpi_levels: [], polling_hz: null, options: {}, leds: [{ mode: 0, brightness: 80, color: "#000000" }] },
  limits: {
    dpi: null,
    polling_hz: [],
    options: [],
    leds: [{ name: "Backlight", modes: [], brightness_step: 10, color: false }],
  },
  details: [["Protocol", "first generation (colours in feature report 3a)"]],
  blind: [
    { id: "colour-all", label: "Whole keyboard, one colour", kind: { type: "color" }, last: null },
    {
      id: "display",
      label: "Display",
      kind: { type: "choice", values: ["Clear the display", "Light every pixel"] },
      last: null,
    },
  ],
};

describe("a keyboard with a brightness it reads and colours it cannot report", () => {
  it("shows the brightness to change, and the colours and display under a warning about a keyboard", () => {
    render(Peripheral, { props: { info: apexPro, error: null } });
    const text = document.body.textContent ?? "";
    expect(text).toContain("Not saved in the device");
    expect(text).toContain("PeriHub cannot read the lighting effect of the SteelSeries Apex Pro");
    expect(text.replace(/\s+/g, " ")).toContain("Send sends what you picked, without saving it to the keyboard's memory");
    expect(text).toContain("after the keyboard is unplugged");
    expect(text).toContain("OpenRGB (facts only) and apex-tux");
    expect(text).not.toContain("mouse");
    const slider = screen.getByRole("slider", { name: "Backlight brightness" }) as HTMLInputElement;
    expect([slider.step, slider.value]).toEqual(["10", "80"]);
    expect(screen.getByRole("button", { name: "Apply" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Save to memory…" })).toBeNull();
  });

  it("sends a colour for the whole keyboard and a picture for the display one at a time", async () => {
    api.peripheralSetBlind.mockResolvedValue(apexPro);
    render(Peripheral, { props: { info: apexPro, error: null } });
    const send = () => screen.getAllByRole("button", { name: "Send" });
    await fireEvent.click(send()[0]);
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenLastCalledWith("1038:1610", "colour-all", { type: "color", value: "#ffffff" });
    const display = screen.getByRole("combobox", { name: "Display" }) as HTMLSelectElement;
    display.value = "Light every pixel";
    await fireEvent.change(display);
    await fireEvent.click(send()[1]);
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenLastCalledWith("1038:1610", "display", {
      type: "choice",
      value: "Light every pixel",
    });
  });

  it("changes the brightness through the usual change, with its undo", async () => {
    api.peripheralChange.mockResolvedValue({
      ...apexPro,
      settings: { ...apexPro.settings, leds: [{ mode: 0, brightness: 30, color: "#000000" }] },
    });
    render(Peripheral, { props: { info: apexPro, error: null } });
    const slider = screen.getByRole("slider", { name: "Backlight brightness" }) as HTMLInputElement;
    slider.value = "30";
    await fireEvent.change(slider);
    await fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await wait(0);
    expect(api.peripheralChange).toHaveBeenCalledWith(
      "1038:1610",
      { ...apexPro.settings, leds: [{ mode: 0, brightness: 30, color: "#000000" }] },
      false,
      null,
    );
  });
});

describe("a mouse that stores every change", () => {
  const razer: PeripheralInfo = {
    ...info,
    key: "1532:0084",
    vendor_id: 0x1532,
    product_id: 0x0084,
    brand: "Razer",
    model: "DeathAdder V2",
    source: "OpenRazer (facts only)",
    tested: false,
    profiles: 1,
    active_profile: null,
    active_dpi: null,
    can_save: false,
    changes_stay: true,
    settings: { dpi_levels: [800], polling_hz: 1000, options: {}, leds: [] },
    limits: {
      dpi: { min: 100, max: 20000, step: 50 },
      polling_hz: [125, 500, 1000],
      options: [],
      leds: [],
    },
    buttons: [],
  };

  it("offers only Save to memory, after the No warranty box, and the change is undone unless kept", async () => {
    render(Peripheral, { props: { info: razer, error: null } });
    expect(screen.queryByRole("button", { name: "Apply" })).toBeNull();
    expect(document.body.textContent).toContain(
      "treats every change on this device as stored in its memory",
    );
    await setPolling(500);
    await fireEvent.click(
      screen.getByRole("button", { name: "Save to memory…" }),
    );
    expect(api.peripheralChange).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(
      screen.getByRole("button", { name: "Save to memory" }),
    );
    await wait(0);
    expect(api.peripheralChange).toHaveBeenCalledWith(
      "1532:0084",
      { ...razer.settings, polling_hz: 500 },
      false,
      null,
    );
    await wait(15_000);
    expect(api.peripheralUndo).toHaveBeenCalledWith("1532:0084");
  });
});

describe("the lights of a Razer mouse", () => {
  const razer: PeripheralInfo = {
    ...info,
    key: "1532:0084",
    vendor_id: 0x1532,
    product_id: 0x0084,
    brand: "Razer",
    model: "DeathAdder V2",
    source: "OpenRazer (facts only)",
    tested: false,
    profiles: 1,
    active_profile: null,
    active_dpi: null,
    can_save: false,
    changes_stay: true,
    settings: {
      dpi_levels: [800],
      polling_hz: 1000,
      options: {},
      leds: [
        { mode: 0, brightness: 100, color: "#000000" },
        { mode: 0, brightness: 50, color: "#000000" },
      ],
    },
    limits: {
      dpi: { min: 100, max: 20000, step: 50 },
      polling_hz: [125, 500, 1000],
      options: [],
      leds: [
        { name: "Logo", modes: [], brightness_step: 1, color: false },
        { name: "Scroll wheel", modes: [], brightness_step: 1, color: false },
      ],
    },
    buttons: [],
    blind: [{ id: "color", label: "One colour, not saved", kind: { type: "color" }, last: null }],
  };

  it("changes only the brightness, saved with the undo, and no mode or colour of a light", async () => {
    render(Peripheral, { props: { info: razer, error: null } });
    expect(screen.queryByRole("combobox", { name: "Logo mode" })).toBeNull();
    expect(screen.queryByRole("textbox", { name: "Logo colour" })).toBeNull();
    const wheel = screen.getByRole("slider", { name: "Scroll wheel brightness" }) as HTMLInputElement;
    wheel.value = "80";
    await fireEvent.change(wheel);
    await fireEvent.click(screen.getByRole("button", { name: "Save to memory…" }));
    // The No warranty box, unless an earlier test of this mouse already accepted it in this session.
    const box = screen.queryByRole("checkbox");
    if (box) {
      expect(api.peripheralChange).not.toHaveBeenCalled();
      await fireEvent.click(box);
      await fireEvent.click(screen.getByRole("button", { name: "Save to memory" }));
    }
    await wait(0);
    const leds = [razer.settings.leds[0], { ...razer.settings.leds[1], brightness: 80 }];
    expect(api.peripheralChange).toHaveBeenCalledWith("1532:0084", { ...razer.settings, leds }, false, null);
  });

  it("sends one colour by itself, with the warning that it cannot be read or put back", async () => {
    api.peripheralSetBlind.mockResolvedValue(razer);
    render(Peripheral, { props: { info: razer, error: null } });
    const text = document.body.textContent!.replace(/\s+/g, " ");
    expect(text).toContain("cannot read the lighting effect of the Razer DeathAdder V2");
    expect(text).toContain("the way OpenRazer does, without saving it to the mouse's memory");
    expect(document.body.textContent).not.toContain("cannot report its settings");
    await fireEvent.click(screen.getByRole("button", { name: "Send" }));
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenCalledWith("1532:0084", "color", { type: "color", value: "#ffffff" });
    expect(api.peripheralChange).not.toHaveBeenCalled();
  });

  it("shows the brightness alone on a read-only connection, and names the lights in the test report", () => {
    render(Peripheral, { props: { info: { ...razer, editable: false }, error: null } });
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
    expect(document.body.textContent).not.toContain("Other (mode 0)");
    expect(document.body.textContent).toContain("50 %");
    const report = peripheralTest(razer, "0.8.2", "Linux").report;
    expect(report).toContain("Logo: brightness 100 %");
    expect(report).toContain("Scroll wheel: brightness 50 %");
  });
});

describe("a QMK keyboard", () => {
  const keyboard: PeripheralInfo = {
    ...info,
    key: "3434:0311",
    vendor_id: 0x3434,
    product_id: 0x0311,
    brand: "Keychron",
    model: "Q1 Pro",
    kind: "keyboard",
    source: "the QMK and Vial firmware sources (no code copied)",
    tested: false,
    profiles: 1,
    firmware: "VIA protocol 13, 4 layers, 16 macros",
    active_profile: null,
    active_dpi: null,
    settings: {
      dpi_levels: [],
      polling_hz: null,
      options: { rgb_matrix_speed: 128 },
      leds: [{ mode: 4, brightness: 80, color: "#ff0000" }],
    },
    limits: {
      dpi: null,
      polling_hz: [],
      options: [
        {
          id: "rgb_matrix_speed",
          label: "Per-key RGB speed",
          values: [
            [0, "0 of 255"],
            [128, "128 of 255"],
          ],
        },
      ],
      leds: [
        {
          name: "Per-key RGB",
          modes: [
            [0, "Off"],
            [4, "Effect 4"],
          ],
          brightness_step: 10,
          color: true,
        },
      ],
    },
    buttons: [],
  };

  it("shows its lighting and no DPI or polling rate", async () => {
    render(Peripheral, { props: { info: keyboard, error: null } });
    await wait(0);
    expect(screen.getByText("Keychron Q1 Pro")).toBeTruthy();
    expect(
      screen.getByText("VIA protocol 13, 4 layers, 16 macros"),
    ).toBeTruthy();
    expect(screen.queryByText("DPI levels")).toBeNull();
    expect(screen.queryByText("Polling rate")).toBeNull();
    expect(screen.getByText("Per-key RGB")).toBeTruthy();
    expect(
      screen.getByRole("combobox", { name: "Per-key RGB speed" }),
    ).toBeTruthy();
  });

  it("sends a test report without mouse lines", () => {
    const report = peripheralTest(keyboard, "0.7.0", "linux x86_64").report;
    expect(report).toContain("Firmware: VIA protocol 13, 4 layers, 16 macros");
    expect(report).toContain("LED 1: mode 4, brightness 80, #ff0000");
    expect(report).not.toContain("DPI");
    expect(report).not.toContain("polling");
  });

  it("asks to look at the lighting before keeping a change", async () => {
    render(Peripheral, { props: { info: keyboard, error: null } });
    const mode = screen.getByRole("combobox", {
      name: "Per-key RGB mode",
    }) as HTMLSelectElement;
    mode.value = "0";
    await fireEvent.change(mode);
    await fireEvent.click(screen.getByRole("button", { name: "Apply" }));
    await wait(0);
    expect(api.peripheralChange.mock.calls[0][1].leds[0].mode).toBe(0);
    expect(screen.getByRole("alertdialog").textContent).toContain(
      "look at its lighting",
    );
  });
});

describe("the lighting effects of a Razer keyboard", () => {
  const speeds: [number, string][] = [
    [1, "500 ms"],
    [2, "1000 ms"],
    [3, "1500 ms"],
    [4, "2000 ms"],
  ];
  const effects = [
    { name: "Off (no effect)", colors: 0, speeds: [] },
    { name: "Static, one colour", colors: 1, speeds: [] },
    { name: "Breathing, two colours", colors: 2, speeds: [] },
    { name: "Reactive, one colour", colors: 1, speeds },
  ];
  const label = "Lighting effect, saved in the keyboard";
  const v4: PeripheralInfo = {
    ...info,
    key: "1532:02b9",
    vendor_id: 0x1532,
    product_id: 0x02b9,
    brand: "Razer",
    model: "BlackWidow V4 Mini HyperSpeed",
    kind: "keyboard",
    source: "OpenRazer (facts only)",
    tested: false,
    profiles: 1,
    active_profile: null,
    active_dpi: null,
    can_save: false,
    changes_stay: true,
    settings: {
      dpi_levels: [],
      polling_hz: null,
      options: { game_mode: 1 },
      leds: [{ mode: 0, brightness: 50, color: "#000000" }],
    },
    limits: {
      dpi: null,
      polling_hz: [],
      options: [
        {
          id: "game_mode",
          label: "Game mode",
          values: [
            [0, "Off"],
            [1, "On"],
          ],
        },
      ],
      leds: [{ name: "Backlight", modes: [], brightness_step: 1, color: false }],
    },
    buttons: [],
    blind: [
      { id: "color", label: "One colour, not saved", kind: { type: "color" }, last: null },
      {
        id: "effect",
        label,
        kind: { type: "effect", effects },
        last: null,
        remembered: true,
        previous: null,
      },
    ],
    sent: [],
  };
  const text = () => document.body.textContent!.replace(/\s+/g, " ");
  const sentEffect: BlindValue = {
    type: "effect",
    value: { name: "Static, one colour", colors: ["#00ff00"], speed: null },
  };
  const lastEffect: BlindValue = {
    type: "effect",
    value: { name: "Breathing, two colours", colors: ["#ff0000", "#00ff00"], speed: null },
  };
  /** The Send button of the effect: the colour above it has one too. */
  const sendEffect = () => screen.getAllByRole("button", { name: "Send" })[1];

  /** The No warranty box, when this device has not accepted it yet in this session. */
  async function confirmIfAsked() {
    const box = screen.queryByRole("checkbox");
    if (!box) return;
    await fireEvent.click(box);
    await fireEvent.click(screen.getByRole("button", { name: "Save to memory" }));
  }

  it("says plainly that the effect the keyboard had before is unknown, and offers nothing to put back", () => {
    render(Peripheral, { props: { info: v4, error: null } });
    expect(text()).toContain("cannot read which lighting effect the Razer BlackWidow V4 Mini HyperSpeed shows");
    expect(text()).toContain("PeriHub has not sent an effect yet");
    expect(text()).toContain("set by Razer Synapse");
    expect(text()).toContain("Note it in Razer Synapse first");
    expect(text()).toContain("Last sent by PeriHub: not sent yet");
    expect(screen.queryByRole("button", { name: "Put back" })).toBeNull();
    // The brightness and the game mode keep their own saved changes, and the colour is not saved.
    expect(screen.getByRole("slider", { name: "Backlight brightness" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Colour" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "Lighting effects" })).toBeTruthy();
  });

  it("sends an effect with its colours only after the No warranty box", async () => {
    api.peripheralSetBlind.mockResolvedValue(v4);
    render(Peripheral, { props: { info: v4, error: null } });
    const select = screen.getByRole("combobox", { name: label }) as HTMLSelectElement;
    select.value = "Breathing, two colours";
    await fireEvent.change(select);
    const second = screen.getByLabelText(`${label}: colour 2`) as HTMLInputElement;
    expect(screen.getByLabelText(`${label}: colour 1`)).toBeTruthy();
    expect(screen.queryByLabelText(`${label}: speed`)).toBeNull();
    await fireEvent.change(second, { target: { value: "#123456" } });
    await fireEvent.click(sendEffect());
    expect(api.peripheralSetBlind).not.toHaveBeenCalled();
    expect(screen.getByRole("note").textContent).toContain("accepts no responsibility for any damage");
    expect(screen.getByRole("dialog").textContent!.replace(/\s+/g, " ")).toContain("cannot report which effect it shows");
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Save to memory" }));
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenCalledWith("1532:02b9", "effect", {
      type: "effect",
      value: { name: "Breathing, two colours", colors: ["#ff0000", "#123456"], speed: null },
    });
    // Asked once: the next effect goes out at once.
    await fireEvent.click(sendEffect());
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("checkbox")).toBeNull();
  });

  it("shows the colours and the speed only for the effects that take them", async () => {
    api.peripheralSetBlind.mockResolvedValue(v4);
    render(Peripheral, { props: { info: v4, error: null } });
    const select = screen.getByRole("combobox", { name: label }) as HTMLSelectElement;
    expect(select.value).toBe("Off (no effect)");
    expect(screen.queryByLabelText(`${label}: colour 1`)).toBeNull();
    select.value = "Reactive, one colour";
    await fireEvent.change(select);
    expect(screen.getByLabelText(`${label}: colour 1`)).toBeTruthy();
    const speed = screen.getByRole("combobox", { name: `${label}: speed` }) as HTMLSelectElement;
    expect([...speed.options].map((o) => o.textContent)).toEqual(["500 ms", "1000 ms", "1500 ms", "2000 ms"]);
    speed.value = "3";
    await fireEvent.change(speed);
    await fireEvent.click(sendEffect());
    await confirmIfAsked();
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenCalledWith("1532:02b9", "effect", {
      type: "effect",
      value: { name: "Reactive, one colour", colors: ["#ff0000"], speed: 3 },
    });
    // Back to an effect without a speed: none is sent with it.
    select.value = "Static, one colour";
    await fireEvent.change(select);
    expect(screen.queryByLabelText(`${label}: speed`)).toBeNull();
    await fireEvent.click(sendEffect());
    await confirmIfAsked();
    await wait(0);
    expect(api.peripheralSetBlind).toHaveBeenLastCalledWith("1532:02b9", "effect", {
      type: "effect",
      value: { name: "Static, one colour", colors: ["#ff0000"], speed: null },
    });
  });

  it("offers to put back the effect from before the last one, and the one from before the first stays unknown", async () => {
    const twice: PeripheralInfo = {
      ...v4,
      key: "1532:02ba",
      product_id: 0x02ba,
      blind: [
        v4.blind[0],
        { ...v4.blind[1], last: lastEffect, previous: sentEffect },
      ],
    };
    const afterPutBack: PeripheralInfo = {
      ...twice,
      blind: [twice.blind[0], { ...twice.blind[1], last: sentEffect, previous: null }],
    };
    api.peripheralPutBackBlind.mockResolvedValue(afterPutBack);
    render(Peripheral, { props: { info: twice, error: null } });
    expect(text()).toContain("Last sent by PeriHub: Breathing, two colours (#ff0000, #00ff00)");
    expect(text()).toContain("before it, PeriHub sent: Static, one colour (#00ff00)");
    expect(text()).not.toContain("PeriHub has not sent an effect yet");
    expect(text()).not.toContain("PeriHub can only put back what it sent itself");
    await fireEvent.click(screen.getByRole("button", { name: "Put back" }));
    // A stored change: the same box as before the first one, if this keyboard has not accepted it.
    expect(api.peripheralPutBackBlind).not.toHaveBeenCalled();
    await confirmIfAsked();
    await wait(0);
    expect(api.peripheralPutBackBlind).toHaveBeenCalledWith("1532:02ba", "effect");
    // Everything PeriHub sent before was put back: what came before is not known any more.
    expect(screen.queryByRole("button", { name: "Put back" })).toBeNull();
    expect(text()).toContain("Last sent by PeriHub: Static, one colour (#00ff00)");
    expect(text()).toContain("PeriHub can only put back what it sent itself");
    expect(text()).toContain("set by Razer Synapse");
  });

  it("says what PeriHub could not put back, and what the keyboard said", async () => {
    api.peripheralSetBlind.mockRejectedValue("invalid value: the device does not support this command");
    render(Peripheral, { props: { info: v4, error: null } });
    await fireEvent.click(sendEffect());
    await confirmIfAsked();
    await wait(0);
    expect(screen.getByRole("alert").textContent).toContain("the device does not support this command");
  });

  it("offers nothing to send or put back on a read-only connection, and still says what is known", () => {
    const twice: PeripheralInfo = {
      ...v4,
      editable: false,
      blind: [v4.blind[0], { ...v4.blind[1], last: lastEffect, previous: sentEffect }],
    };
    render(Peripheral, { props: { info: twice, error: null } });
    expect(screen.queryByRole("button", { name: "Send" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Put back" })).toBeNull();
    expect(text()).toContain("Last sent by PeriHub: Breathing, two colours (#ff0000, #00ff00)");
  });

  it("puts what was sent, what came before it and the keyboard's answers into the test report", () => {
    const sent = [
      "lighting effect Breathing, two colours #ff0000 #00ff00: 0f 02 01 05 02 02 00 02 ff 00 00 00 ff 00 (transaction id 1f) → accepted (status 02)",
      "lighting effect Wave, left to right: 0f 02 01 05 04 01 28 00 (transaction id 1f) → not accepted: the device does not support this command",
    ];
    const twice: PeripheralInfo = {
      ...v4,
      blind: [v4.blind[0], { ...v4.blind[1], last: lastEffect, previous: sentEffect }],
      sent,
    };
    const report = peripheralTest(twice, "0.9.7", "Linux").report;
    expect(report).toContain(
      "Last sent by PeriHub: Lighting effect, saved in the keyboard = Breathing, two colours (#ff0000, #00ff00); before that: Static, one colour (#00ff00)",
    );
    expect(report).toContain("Changes sent, with the answer of the device to each:");
    for (const line of sent) expect(report).toContain(`  ${line}`);
    // The first change: what was before it is not known.
    const first = peripheralTest({ ...v4, blind: [v4.blind[0], { ...v4.blind[1], last: sentEffect }] }, "0.9.7", "Linux").report;
    expect(first).toContain("before that: not known (set by other software)");
    // Nothing sent: no heading, no lines.
    expect(peripheralTest(v4, "0.9.7", "Linux").report).not.toContain("Changes sent");
  });
});

describe("an EVision keyboard with colours per key and a key table", () => {
  const esc: KeyAction = { type: "key", usage: 0x29 };
  const a: KeyAction = { type: "key", usage: 0x04 };
  const caps: KeyAction = { type: "key", usage: 0x39 };
  const ctrl: KeyAction = { type: "modifier", bit: 0x01 };
  const colors = Array.from({ length: 126 }, (_, i) => (i === 0 ? "#ff0000" : "#000000"));
  const evision: PeripheralInfo = {
    ...info,
    key: "320f:5000",
    vendor_id: 0x320f,
    product_id: 0x5000,
    brand: "EVision",
    model: "RGB keyboard 320f 5000",
    kind: "keyboard",
    source: "OpenRGB, OpenEVision (GPL-2.0, facts only)",
    profiles: 1,
    firmware: null,
    active_profile: null,
    active_dpi: null,
    can_save: false,
    changes_stay: true,
    settings: {
      dpi_levels: [],
      polling_hz: null,
      options: { speed: 3 },
      leds: [{ mode: 20, brightness: 100, color: "#000000" }],
      key_colors: colors,
      // Esc, A, left Shift, Fn, an entry no source describes, and Caps Lock changed to Esc.
      keys: [esc, a, { type: "modifier", bit: 0x02 }, { type: "fn" }, { type: "other", bytes: [0xd0, 0xa2, 0x01] }, esc],
    },
    limits: {
      dpi: null,
      polling_hz: [],
      options: [{ id: "speed", label: "Speed", values: [[3, "3 (normal)"], [0, "0 (fastest)"]] }],
      leds: [{ name: "Lighting", modes: [[6, "Static"], [20, "Custom (per key)"]], brightness_step: 25, color: true }],
      key_colors: {
        columns: 21,
        keys: colors.map((_, i) => (i === 0 ? esc : null)),
        note: "Key names from OpenRGB's map for these keyboards.",
      },
      keys: {
        factory: [esc, a, { type: "modifier", bit: 0x02 }, null, null, caps],
        actions: [{ type: "key", usage: 0 }, a, esc, caps, ctrl, { type: "media", usage: 0xcd }],
      },
    },
    buttons: [],
    details: [["Key table", "6 entries"]],
  };

  /** The No warranty box is asked once per device and session: the first test that saves meets it. */
  async function save() {
    await fireEvent.click(screen.getByRole("button", { name: "Save to memory…" }));
    if (screen.queryByRole("checkbox")) {
      expect(api.peripheralChange).not.toHaveBeenCalled();
      await fireEvent.click(screen.getByRole("checkbox"));
      await fireEvent.click(screen.getByRole("button", { name: "Save to memory" }));
    }
    await wait(0);
  }

  it("shows each LED by row and column with the key a source names, and the keys changed since the first reading", () => {
    render(Peripheral, { props: { info: evision, error: null } });
    const first = screen.getByLabelText("Esc (row 1, column 1)") as HTMLInputElement;
    expect(first.value).toBe("#ff0000");
    expect(first.closest("label")?.textContent?.trim()).toBe("Esc");
    expect(screen.getByLabelText("LED 22 (row 2, column 1)")).toBeTruthy();
    expect(document.body.textContent).toContain("Key names from OpenRGB's map for these keyboards.");
    expect(document.body.textContent).toContain("They show when the lighting mode is Custom (per key).");
    expect(document.body.textContent).toContain("Faded dashed squares are positions without a key in the map");
    // Caps Lock sends Esc: named by what it sent first.
    const row = screen.getAllByText("Caps Lock").find((e) => e.tagName === "TH")!.closest("tr")!;
    expect(row.textContent).toContain("→ Esc");
  });

  it("offers neither the Fn key nor the entries no source describes", () => {
    render(Peripheral, { props: { info: evision, error: null } });
    const key = screen.getByRole("combobox", { name: "Key to change" }) as HTMLSelectElement;
    const offered = [...key.options].map((o) => o.textContent);
    expect(offered).toEqual(["Choose a key…", "A", "Esc", "Caps Lock", "Shift"]);
  });

  it("sets every LED and one key, and saves them only after the No warranty box, undone unless kept", async () => {
    render(Peripheral, { props: { info: evision, error: null } });
    const fill = screen.getByLabelText("Colour for every LED") as HTMLInputElement;
    fill.value = "#00ff00";
    await fireEvent.input(fill);
    await fireEvent.click(screen.getByRole("button", { name: "Set every LED" }));
    const key = screen.getByRole("combobox", { name: "Key to change" }) as HTMLSelectElement;
    key.value = "1";
    await fireEvent.change(key);
    const sends = screen.getByRole("combobox", { name: "What A sends" }) as HTMLSelectElement;
    sends.value = JSON.stringify(ctrl);
    await fireEvent.change(sends);
    await fireEvent.click(screen.getByRole("button", { name: "Save to memory…" }));
    expect(api.peripheralChange).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Save to memory" }));
    await wait(0);
    const [deviceKey, settings, saved] = api.peripheralChange.mock.calls[0];
    expect(deviceKey).toBe("320f:5000");
    expect(saved).toBe(false);
    expect(settings.key_colors).toEqual(colors.map(() => "#00ff00"));
    expect(settings.keys).toEqual([esc, ctrl, ...evision.settings.keys!.slice(2)]);
    expect(screen.getByRole("alertdialog").textContent).toContain("try the keys you changed");
    await wait(15_000);
    expect(api.peripheralUndo).toHaveBeenCalledWith("320f:5000");
  });

  it("puts a changed key back to what it sent first", async () => {
    render(Peripheral, { props: { info: evision, error: null } });
    await fireEvent.click(screen.getByRole("button", { name: "Put back" }));
    await save();
    expect(api.peripheralChange.mock.calls[0][1].keys[5]).toEqual(caps);
  });

  it("draws the keyboard with the colour of each key a source names, and changes a colour from its key", async () => {
    render(Peripheral, { props: { info: evision, error: null } });
    // Only Esc has a name in this map: the other keys are drawn without an LED and cannot be picked.
    const escKey = screen.getByRole("button", { name: "Esc, colour #ff0000" });
    expect(screen.getByRole("button", { name: "A, no LED PeriHub knows" }).getAttribute("aria-disabled")).toBe("true");
    expect(document.body.textContent).toContain("(125 not on the drawing)");
    await fireEvent.click(escKey);
    expect(escKey.getAttribute("aria-pressed")).toBe("true");
    const colour = screen.getByLabelText("Colour of Esc") as HTMLInputElement;
    expect(colour.value).toBe("#ff0000");
    colour.value = "#0000ff";
    await fireEvent.change(colour);
    await save();
    expect(api.peripheralChange.mock.calls[0][1].key_colors).toEqual(["#0000ff", ...colors.slice(1)]);
  });

  // Issue #218: the first click on "Every LED, by position" did nothing: the page set `open` from its state and the
  // browser then toggled the details by itself as well. The click's default is cancelled so only the page toggles it
  // (jsdom toggles at another moment than a browser does, so the cancelled default is what the test can check).
  it("opens and closes the every-LED grid at each click, the first one included", async () => {
    render(Peripheral, { props: { info: evision, error: null } });
    const grid = document.querySelector("details.all-leds") as HTMLDetailsElement;
    const summary = grid.querySelector("summary")!;
    expect(await fireEvent.click(summary), "the browser's own toggling is cancelled").toBe(false);
    await wait(0);
    expect(grid.open).toBe(false);
    await fireEvent.click(summary);
    await wait(0);
    expect(grid.open).toBe(true);
    // 125 of the 126 LEDs are not on the drawing here, so it starts open.
    expect(grid.open).toBe(true);
    await fireEvent.click(summary);
    await wait(0);
    expect(grid.open).toBe(false);
    await fireEvent.click(summary);
    await wait(0);
    expect(grid.open).toBe(true);
    await fireEvent.click(summary);
    await wait(0);
    expect(grid.open).toBe(false);
  });

  it("shows the colours and the changed keys without anything to change on a read-only connection", () => {
    render(Peripheral, { props: { info: { ...evision, editable: false }, error: null } });
    expect(screen.queryByLabelText("Esc (row 1, column 1)")).toBeNull();
    expect(screen.getByRole("img", { name: "Esc (row 1, column 1): #ff0000" })).toBeTruthy();
    expect(screen.queryByRole("combobox", { name: "Key to change" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Put back" })).toBeNull();
    // In the key table (the drawn keyboard has a Caps Lock too).
    expect(screen.getAllByText("Caps Lock").some((e) => e.tagName === "TH")).toBe(true);
  });
});

// Issue #218: many keyboards share one EVision id, so the user picks the LED map of theirs, or edits one.
describe("an EVision keyboard with an LED map to pick and edit", () => {
  const esc: KeyAction = { type: "key", usage: 0x29 };
  const a: KeyAction = { type: "key", usage: 0x04 };
  const colors = Array.from({ length: 126 }, () => "#102030");
  const map: LedMap = {
    format: 1,
    family: "evision",
    id: "evision-default",
    name: "Full-size, ANSI and ISO keys named (default)",
    size: "100",
    layout: "mixed",
    controllers: ["320f:505b", "320f:5000", "320f:5064"],
    verified: false,
    notes: "",
    columns: 21,
    keys: Array.from({ length: 6 }, (_, r) => Array.from({ length: 21 }, (_, c) => (r === 0 && c === 0 ? 0x29 : r === 0 && c === 1 ? 0x04 : 0))),
  };
  const choices: LedMapChoices = {
    family: "evision",
    selected: null,
    effective: "evision-default",
    maps: [
      { id: "evision-default", name: map.name, size: "100", layout: "mixed", verified: false, user: false, chosen: false, fits: true },
      { id: "evision-tkl-ansi", name: "TKL ANSI (a guess)", size: "tkl", layout: "ansi", verified: false, user: false, chosen: false, fits: true },
      { id: "my-map", name: "My GMMK", size: "tkl", layout: "ansi", verified: false, user: true, chosen: false, fits: false },
    ],
  };
  const evision: PeripheralInfo = {
    ...info,
    key: "320f:5064",
    vendor_id: 0x320f,
    product_id: 0x5064,
    brand: "EVision",
    model: "RGB keyboard 320f 5064",
    kind: "keyboard",
    source: "OpenRGB, OpenEVision (GPL-2.0, facts only)",
    profiles: 1,
    firmware: null,
    active_profile: null,
    active_dpi: null,
    can_save: false,
    changes_stay: true,
    settings: {
      dpi_levels: [],
      polling_hz: null,
      options: { speed: 3 },
      leds: [{ mode: 6, brightness: 100, color: "#000000" }],
      key_colors: colors,
    },
    limits: {
      dpi: null,
      polling_hz: [],
      options: [{ id: "speed", label: "Speed", values: [[3, "3 (normal)"], [0, "0 (fastest)"]] }],
      leds: [{ name: "Lighting", modes: [[6, "Static"], [20, "Custom (per key)"]], brightness_step: 25, color: true }],
      key_colors: {
        columns: 21,
        keys: colors.map((_, i) => (i === 0 ? esc : i === 1 ? a : null)),
        note: "Key names from OpenRGB's map for these keyboards.",
        map: { id: "evision-default", name: map.name, size: "100", layout: "mixed", verified: false, user: false, chosen: false },
        show_mode: 20,
      },
    },
    buttons: [],
    details: [],
  };

  beforeEach(() => {
    api.ledMaps.mockResolvedValue(choices);
    api.ledMapGet.mockResolvedValue(map);
    api.ledMapSelect.mockResolvedValue(undefined);
    api.ledMapSave.mockImplementation(async (_key: string, saved: LedMap) => ({ ...saved, id: "my-gmmk" }));
    api.ledMapText.mockImplementation(async (m: LedMap) => JSON.stringify(m));
    api.copyText.mockResolvedValue(undefined);
    api.peripheralInfo.mockResolvedValue(evision);
  });

  async function openEditor() {
    render(Peripheral, { props: { info: evision, error: null } });
    await wait(0);
    await fireEvent.click(screen.getByRole("button", { name: "Edit LED map…" }));
    await wait(0);
  }

  it("lists the maps for the keyboard, with the default first, and keeps the one picked for its USB id", async () => {
    render(Peripheral, { props: { info: evision, error: null } });
    await wait(0);
    expect(api.ledMaps).toHaveBeenCalledWith("320f:5064");
    const pick = screen.getByRole("combobox", { name: "Keyboard model (LED map)" }) as HTMLSelectElement;
    expect([...pick.options].map((o) => o.textContent)).toEqual([
      "Default: Full-size, ANSI and ISO keys named (default)",
      "TKL ANSI (a guess)",
      "My GMMK (yours)",
    ]);
    expect(document.body.textContent).toContain("Many keyboards share the USB id 320f:5064");
    pick.value = "evision-tkl-ansi";
    await fireEvent.change(pick);
    await wait(0);
    expect(api.ledMapSelect).toHaveBeenCalledWith("320f:5064", "evision-tkl-ansi");
    // The keyboard is read again to show the new names.
    expect(api.peripheralInfo).toHaveBeenCalledWith("320f:5064");
    pick.value = "";
    await fireEvent.change(pick);
    await wait(0);
    expect(api.ledMapSelect).toHaveBeenLastCalledWith("320f:5064", null);
  });

  it("has no picker on a keyboard whose map is not a guess", () => {
    const plain = { ...evision, limits: { ...evision.limits, key_colors: { ...evision.limits.key_colors!, map: undefined } } };
    render(Peripheral, { props: { info: plain, error: null } });
    expect(screen.queryByRole("combobox", { name: "Keyboard model (LED map)" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Edit LED map…" })).toBeNull();
    expect(api.ledMaps).not.toHaveBeenCalled();
  });

  it("puts the key clicked on the drawing under the LED picked, and keeps the map as the user's own", async () => {
    await openEditor();
    expect(api.ledMapGet).toHaveBeenCalledWith("evision-default");
    expect(document.body.textContent).toContain("2 of 126 LEDs name a key.");
    // LED 3 (row 1, column 3) has no key yet: pick it, then click Q on the drawing.
    await fireEvent.click(screen.getByRole("button", { name: "LED 3 (row 1, column 3)" }));
    const q = screen.getAllByRole("button").find((b) => /^Q,/.test(b.getAttribute("aria-label") ?? ""))!;
    await fireEvent.click(q);
    expect(document.body.textContent).toContain("3 of 126 LEDs name a key.");
    expect(screen.getByRole("button", { name: "Q (row 1, column 3)" })).toBeTruthy();
    // It moved on to the next LED with no key.
    expect(screen.getByRole("button", { name: "LED 4 (row 1, column 4)" }).getAttribute("aria-pressed")).toBe("true");
    // Esc on LED 1 is marked as having no key.
    await fireEvent.click(screen.getByRole("button", { name: "Esc (row 1, column 1)" }));
    await fireEvent.click(screen.getByRole("button", { name: "No key on this LED" }));
    expect(document.body.textContent).toContain("2 of 126 LEDs name a key.");
    const name = screen.getByRole("textbox", { name: "Name" }) as HTMLInputElement;
    name.value = "My GMMK";
    await fireEvent.input(name);
    await fireEvent.click(screen.getByRole("button", { name: "Save as my map" }));
    await wait(0);
    const [deviceKey, saved] = api.ledMapSave.mock.calls[0];
    expect(deviceKey).toBe("320f:5064");
    expect(saved.name).toBe("My GMMK");
    expect(saved.controllers).toEqual(["320f:5064"]);
    expect(saved.keys[0].slice(0, 4)).toEqual([0, 0x04, 0x14, 0]);
    // The editor closed and the keyboard was read again.
    expect(screen.queryByRole("button", { name: "Save as my map" })).toBeNull();
    expect(api.peripheralInfo).toHaveBeenCalledWith("320f:5064");
  });

  it("marks the Fn key and moves a key from another LED", async () => {
    await openEditor();
    await fireEvent.click(screen.getByRole("button", { name: "LED 5 (row 1, column 5)" }));
    await fireEvent.click(screen.getByRole("button", { name: "This LED is the Fn key" }));
    await fireEvent.click(screen.getByRole("button", { name: "LED 7 (row 1, column 7)" }));
    // A, on LED 2, moves to LED 7.
    const key = screen.getAllByRole("button").find((b) => /^A,/.test(b.getAttribute("aria-label") ?? ""))!;
    await fireEvent.click(key);
    await fireEvent.click(screen.getByRole("button", { name: "Save as my map" }));
    await wait(0);
    const saved = api.ledMapSave.mock.calls[0][1] as LedMap;
    expect(saved.keys[0].slice(0, 7)).toEqual([0x29, 0, 0, 0, "fn", 0, 0x04]);
  });

  it("lights the LED picked alone, behind the No warranty box, with one colour for it and black for the rest", async () => {
    await openEditor();
    await fireEvent.click(screen.getByRole("button", { name: "LED 3 (row 1, column 3)" }));
    await fireEvent.click(screen.getByRole("button", { name: "Light this LED alone" }));
    expect(api.peripheralChange).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox"));
    await fireEvent.click(screen.getByRole("button", { name: "Save to memory" }));
    await wait(0);
    const [deviceKey, settings, saved] = api.peripheralChange.mock.calls[0];
    expect(deviceKey).toBe("320f:5064");
    expect(saved).toBe(false);
    expect(settings.leds[0].mode).toBe(20);
    expect(settings.key_colors).toEqual(colors.map((_, i) => (i === 2 ? "#ffffff" : "#000000")));
    // The countdown that undoes it names what to look at.
    expect(screen.getByRole("alertdialog").textContent).toContain("only the LED you picked is lit");
    await wait(15_000);
    expect(api.peripheralUndo).toHaveBeenCalledWith("320f:5064");
  });

  it("cannot light an LED on a read-only connection, but still edits the map", async () => {
    render(Peripheral, { props: { info: { ...evision, editable: false }, error: null } });
    await wait(0);
    await fireEvent.click(screen.getByRole("button", { name: "Edit LED map…" }));
    await wait(0);
    expect((screen.getByRole("button", { name: "Light this LED alone" }) as HTMLButtonElement).disabled).toBe(true);
    expect(document.body.textContent).toContain("Lighting one LED needs changes to be available");
    await fireEvent.click(screen.getByRole("button", { name: "No key on this LED" }));
    expect(document.body.textContent).toContain("1 of 126 LEDs name a key.");
  });

  it("copies the map as text to paste into the issue, and reads a map pasted back", async () => {
    await openEditor();
    await fireEvent.click(screen.getByRole("button", { name: "Copy to send in the issue" }));
    await wait(0);
    const text = api.copyText.mock.calls[0][0] as string;
    expect(text).toContain("LED map for EVision RGB keyboard 320f 5064 (320f:5064)");
    const body = text.split("```json\n")[1].split("\n```")[0];
    expect(JSON.parse(body).name).toBe(map.name);
    expect(document.body.textContent).toContain("Copied: paste it into the issue.");
    api.ledMapParse.mockResolvedValue({ ...map, id: "from-an-issue", name: "From an issue" });
    await fireEvent.click(screen.getByRole("button", { name: "Paste a map…" }));
    const box = screen.getByRole("textbox", { name: "Paste the text of a map here" }) as HTMLTextAreaElement;
    box.value = "Here is my map:\n```json\n{\"name\": \"x\"}\n```\nthanks";
    await fireEvent.input(box);
    await fireEvent.click(screen.getByRole("button", { name: "Load this map" }));
    await wait(0);
    expect(api.ledMapParse).toHaveBeenCalledWith("{\"name\": \"x\"}");
    expect((screen.getByRole("textbox", { name: "Name" }) as HTMLInputElement).value).toBe("From an issue");
    expect(document.body.textContent).toContain("Map loaded. Check it");
  });

  it("shows why a map is refused", async () => {
    await openEditor();
    api.ledMapSave.mockRejectedValue("usage 41 is on LED 1 and on LED 14");
    await fireEvent.click(screen.getByRole("button", { name: "Save as my map" }));
    await wait(0);
    expect(screen.getByRole("alert").textContent).toContain("usage 41 is on LED 1 and on LED 14");
    expect(screen.getByRole("button", { name: "Save as my map" })).toBeTruthy();
  });
});

// Issue #40: the PRO K/DA reads its effects and colours per key, and sends the keys game mode turns off.
describe("a Logitech PRO K/DA", () => {
  const keys = ["A", "Left Alt"];
  const proKda: PeripheralInfo = {
    ...info,
    key: "046d:c339",
    vendor_id: 0x046d,
    product_id: 0xc339,
    brand: "Logitech",
    model: "PRO K/DA",
    kind: "keyboard",
    source: "Logitech's HID++ specifications, g810-led, OpenRGB and Solaar (facts only)",
    profiles: 1,
    firmware: "U1 13.04.0019, BOT 14.00.c4b1",
    active_profile: null,
    active_dpi: null,
    can_save: true,
    settings: {
      dpi_levels: [],
      polling_hz: 1000,
      options: { "fn-swap": 0, "keys-period": 5000 },
      leds: [{ mode: 0xf0, brightness: null, color: "#ffffff" }],
      key_colors: ["#ff0000", "#00ff00"],
    },
    limits: {
      dpi: null,
      polling_hz: [1000, 500, 250, 125],
      options: [
        { id: "fn-swap", label: "Fn inversion", values: [[0, "Off"], [1, "On"]] },
        { id: "keys-period", label: "Keys: time of one cycle", values: [[5000, "5 s"]] },
      ],
      leds: [{ name: "Keys", modes: [[1, "Fixed colour"], [0xf0, "Colours per key"]], brightness_step: null, color: true }],
      key_colors: { columns: 16, keys: [{ type: "key", usage: 4 }, null], note: "Read from the keyboard (0x8080)." },
    },
    buttons: [],
    details: [["Game mode", "turns off up to 16 keys besides the Windows key; the keyboard cannot report which"]],
    blind: [
      { id: "game-mode-off", label: "Game mode: also turn off", kind: { type: "choice", values: keys }, last: null, remembered: false, previous: null },
      { id: "game-mode-on", label: "Game mode: turn back on", kind: { type: "choice", values: keys }, last: null, remembered: false, previous: null },
    ],
  };

  it("shows the colours per key under the keys' own mode, and game mode as settings it cannot read", () => {
    render(Peripheral, { props: { info: proKda, error: null } });
    const text = document.body.textContent!;
    expect(text).toContain("They show when the lighting mode is Colours per key.");
    expect(screen.getByRole("heading", { name: "Game mode" })).toBeTruthy();
    expect(text).toContain("PeriHub cannot read these settings of the Logitech PRO K/DA");
    expect(text).not.toContain("cannot read the lighting effect");
    expect(screen.getByRole("button", { name: "Save to memory…" })).toBeTruthy();
  });
});

describe("the notice and the warnings of an experimental device", () => {
  it("is one line with Send test report, and the whole explanation behind Details", async () => {
    render(Peripheral, { props: { info, error: null } });
    await wait(0);
    const details = screen.getByRole("button", { name: /Details/ });
    const explanation = document.getElementById(details.getAttribute("aria-controls")!)!;
    expect(details.getAttribute("aria-expanded")).toBe("false");
    // Closed, but still in the page with its wording unchanged.
    expect(explanation.hidden).toBe(true);
    expect(explanation.textContent).toContain("Nobody has tried PeriHub on the ASUS ROG Keris yet");
    expect(screen.getByRole("button", { name: "Send test report" })).toBeTruthy();
    await fireEvent.click(details);
    expect(details.getAttribute("aria-expanded")).toBe("true");
    expect(explanation.hidden).toBe(false);
    await fireEvent.click(details);
    expect(explanation.hidden).toBe(true);
  });

  it("keeps the Apply warning as a short line, with the whole warning behind Why?", async () => {
    render(Peripheral, { props: { info, error: null } });
    await wait(0);
    const why = screen.getByRole("button", { name: /Apply does not save to the device's memory/ });
    expect(why.getAttribute("aria-expanded")).toBe("false");
    const warning = document.getElementById(why.getAttribute("aria-controls")!)!;
    expect(warning.hidden).toBe(true);
    expect(warning.textContent!.replace(/\s+/g, " ")).toContain("should last until the device is turned off");
    await fireEvent.click(why);
    expect(warning.hidden).toBe(false);
    // The buttons next to it are the same.
    expect(screen.getByRole("button", { name: "Apply" })).toBeTruthy();
  });
});

describe("a keyboard PeriHub takes over for session lighting (Corsair legacy)", () => {
  const k55: PeripheralInfo = {
    ...g213,
    key: "1b1c:1b3d",
    vendor_id: 0x1b1c,
    product_id: 0x1b3d,
    brand: "Corsair",
    model: "K55 RGB",
    source: "ckb-next and OpenRGB",
    details: [
      ["Bootloader", "0.04"],
      ["Polling interval", "1 ms (1000 Hz)"],
    ],
    blind: [
      { id: "colour", label: "Whole keyboard, one colour", kind: { type: "color" }, last: null, remembered: false, previous: null },
      { id: "zone-1", label: "Left zone", kind: { type: "color" }, last: null, remembered: false, previous: null },
      {
        id: "control",
        label: "Who controls the lighting",
        kind: { type: "choice", values: ["PeriHub, with the colours above", "The keyboard itself"] },
        last: null,
        remembered: false,
        previous: null,
      },
    ],
    takes_over: true,
    taken_over: false,
    on_trial: false,
  };

  it("asks for the No warranty box before taking over, then opens the 15-second confirmation, and keeps or gives back", async () => {
    const taken: PeripheralInfo = {
      ...k55,
      taken_over: true,
      on_trial: true,
      blind: k55.blind.map((b) => (b.id === "colour" ? { ...b, last: { type: "color", value: "#ffffff" } } : b)),
    };
    api.peripheralSetBlind.mockResolvedValueOnce(taken);
    api.peripheralKeepChanges.mockResolvedValueOnce(true);
    api.peripheralUndo.mockResolvedValueOnce(k55);

    render(Peripheral, { props: { info: k55, error: null, sandboxed: true } });
    expect(document.body.textContent).toContain("software lighting for this session only");
    expect(screen.queryByRole("button", { name: "Turn off" })).toBeNull();

    // First send opens the takeover No warranty dialog (not "Save to memory") and sends nothing yet.
    await fireEvent.click(screen.getAllByRole("button", { name: "Send" })[0]);
    expect(api.peripheralSetBlind).not.toHaveBeenCalled();
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).toContain("Take control of the Corsair K55 RGB's lighting?");
    expect(dialog.textContent).toContain("Nothing is written to the keyboard's memory");
    expect(dialog.textContent).toContain("Flatpak");
    const confirm = screen.getByRole("button", { name: "Turn on for this session" }) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);

    await fireEvent.click(screen.getByRole("checkbox"));
    expect(confirm.disabled).toBe(false);
    await fireEvent.click(confirm);
    await wait(0);

    expect(api.peripheralSetBlind).toHaveBeenCalledWith("1b1c:1b3d", "colour", { type: "color", value: "#ffffff" });
    // Now on_trial is true: the 15-second KeepChangesDialog opens and asks to check typing, media keys and volume wheel.
    const keepDialog = screen.getByRole("alertdialog");
    expect(keepDialog.textContent).toContain("type a few keys, try the media keys and volume wheel");
    expect(keepDialog.textContent).toContain("gives the keyboard back to its own settings");

    // Clicking Keep changes stops the countdown and closes the dialog, leaving the active Turn off control.
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(api.peripheralKeepChanges).toHaveBeenCalledWith("1b1c:1b3d");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(document.body.textContent).toContain("PeriHub drives the lighting for this session.");

    // Turn off gives the keyboard back through peripheralUndo.
    await fireEvent.click(screen.getByRole("button", { name: "Turn off" }));
    await wait(0);
    expect(api.peripheralUndo).toHaveBeenCalledWith("1b1c:1b3d");
    expect(screen.queryByRole("button", { name: "Turn off" })).toBeNull();
  });

  it("does not ask for No warranty again once accepted, and gives the keyboard back when the 15-second confirmation expires", async () => {
    const taken: PeripheralInfo = { ...k55, taken_over: true, on_trial: true };
    api.peripheralSetBlind.mockResolvedValueOnce(taken);
    api.peripheralUndo.mockResolvedValueOnce(k55);

    render(Peripheral, { props: { info: k55, error: null } });
    await fireEvent.click(screen.getAllByRole("button", { name: "Send" })[0]);
    await wait(0);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.getByRole("alertdialog")).toBeTruthy();

    await wait(15_000);
    expect(api.peripheralUndo).toHaveBeenCalledWith("1b1c:1b3d");
    expect(document.body.textContent).toContain("The keyboard has its own settings back.");
  });
});
