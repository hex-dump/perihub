import { cleanup, fireEvent, render, screen, within } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  mouseState: vi.fn(),
  mouseLive: vi.fn(),
  factorySettings: vi.fn(),
  previewDpi: vi.fn(),
  previewLed: vi.fn(),
  revertPreview: vi.fn(),
  saveProfile: vi.fn(),
  restoreFactory: vi.fn(),
  setActiveProfile: vi.fn(),
  setProfileEnabled: vi.fn(),
  appSettings: vi.fn(),
  openTestForm: vi.fn(),
  mouseBackups: vi.fn(),
  restoreMouseBackup: vi.fn(),
  keepChanges: vi.fn(),
  undoLastWrite: vi.fn(),
  unifyingAccess: vi.fn(),
  grantUnifyingAccess: vi.fn(),
  revokeUnifyingAccess: vi.fn(),
  keyCatalog: vi.fn(),
  softMacros: vi.fn(),
  profiles: vi.fn(),
  appIcons: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.5.2" }));

import type { LedZone, MouseInfo, MouseState, ProfileSettings } from "../lib/api";
import { acceptNoWarranty } from "../lib/noWarranty";
import Mouse from "./Mouse.svelte";
import { setLayout } from "../lib/prefs.svelte";
import { logitechMouseKey } from "../lib/profileNames.svelte";

const info: MouseInfo = {
  product_id: 0xc08b,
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
  led_zones: [],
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
};

const settings = (): ProfileSettings => ({
  report_rate_ms: 1,
  dpi_levels: [800, 1600],
  default_dpi_index: 0,
  shift_dpi_index: 0,
  buttons: [{ type: "mouse", button: 1 }],
  gshift_buttons: [],
  leds: [],
});

const state = (): MouseState => ({
  active_profile: 1,
  active_dpi_index: 0,
  current_dpi: 800,
  macro_space: 2032,
  profile_list: "own",
  profiles: [
    { number: 1, enabled: true, settings: settings() },
    { number: 2, enabled: true, settings: settings() },
  ],
});

/** Longer than the 150 ms the DPI preview waits for more changes. */
const PREVIEW_WAIT = 300;
const wait = (ms: number) => vi.advanceTimersByTimeAsync(ms);

/** Most of these tests change the DPI: the page opens there, unless they say another section. */
async function open(mouse = info, initialTab: string | undefined = "dpi") {
  const page = render(Mouse, { props: { info: mouse, error: null, asleep: null, initialTab } });
  await wait(0);
  return page;
}

it("opens on the profile the address asks for", async () => {
  await open(info, "dpi-2");
  expect(screen.getByRole("button", { name: /Slot 2/ })).toBeTruthy();
});

const showSection = (name: string) => fireEvent.click(within(screen.getByRole("navigation", { name: "Mouse settings" })).getByRole("button", { name }));
/** Edits a slot of the mouse's memory, and goes back to its DPI. */
const editSlot = async (n: number) => {
  await showSection("Memory");
  await fireEvent.click(screen.getByRole("button", { name: `Edit… Slot ${n}` }));
  await showSection("DPI");
};

function firstLevel() {
  return screen.getAllByRole("spinbutton")[0] as HTMLInputElement;
}

async function changeFirstLevel(value: number) {
  await fireEvent.change(firstLevel(), { target: { value: String(value) } });
}

beforeEach(() => {
  setLayout("topbar");
  vi.useFakeTimers();
  vi.clearAllMocks();
  api.mouseState.mockImplementation(async () => state());
  api.mouseLive.mockImplementation(async () => ({ active_profile: 1, active_dpi_index: 0, current_dpi: 800, battery: null }));
  api.previewDpi.mockResolvedValue(undefined);
  api.revertPreview.mockResolvedValue(undefined);
  api.saveProfile.mockImplementation(async () => state());
  api.setActiveProfile.mockImplementation(async () => ({ ...state(), active_profile: 2 }));
  api.appSettings.mockResolvedValue({ system: "linux x86_64" });
  api.keepChanges.mockResolvedValue(true);
  api.undoLastWrite.mockImplementation(async () => ({ state: state(), profiles: [1], macros: false, directory: false }));
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("Discard", () => {
  it("goes back to the saved values and drops a preview that was not sent", async () => {
    await open();
    await changeFirstLevel(1000);
    expect(firstLevel().value).toBe("1000");

    await fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    await wait(PREVIEW_WAIT);

    expect(firstLevel().value).toBe("800");
    expect(api.previewDpi).not.toHaveBeenCalled();
    expect(api.revertPreview).not.toHaveBeenCalled();
  });

  it("takes back a preview that is already on the mouse", async () => {
    await open();
    await changeFirstLevel(1000);
    await wait(PREVIEW_WAIT);
    expect(api.previewDpi).toHaveBeenCalledWith(1000);

    await fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    await wait(0);

    expect(api.revertPreview).toHaveBeenCalledOnce();
  });

  it("goes back at once even when the mouse does not answer", async () => {
    await open();
    await changeFirstLevel(1000);
    await wait(PREVIEW_WAIT);
    api.revertPreview.mockReturnValue(new Promise(() => {}));

    await fireEvent.click(screen.getByRole("button", { name: "Discard" }));

    expect(firstLevel().value).toBe("800");
  });
});

describe("unsaved changes", () => {
  const unsaved = async () => {
    await showSection("Memory");
    return screen.queryAllByRole("img", { name: /^Unsaved changes/ }).map((i) => i.getAttribute("aria-label"));
  };

  it("are there again after looking at another slot, and only that one is saved", async () => {
    await open();
    await changeFirstLevel(1000);
    await editSlot(2);
    await wait(0);
    expect(firstLevel().value).toBe("800");
    expect(await unsaved()).toEqual(["Unsaved changes: Slot 1"]);
    expect(api.saveProfile).not.toHaveBeenCalled();

    await showSection("DPI");
    await changeFirstLevel(1200);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledExactlyOnceWith(2, expect.objectContaining({ dpi_levels: [1200, 1600] }));

    await editSlot(1);
    await wait(0);
    expect(firstLevel().value).toBe("1000");
    await fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    await editSlot(2);
    await editSlot(1);
    await wait(0);
    expect(firstLevel().value).toBe("800");
  });

  it("are not carried over to a mouse that was opened again", async () => {
    const page = await open();
    await changeFirstLevel(1000);
    await editSlot(2);
    await wait(0);
    await page.rerender({ info: null, error: null, asleep: null });
    await page.rerender({ info: structuredClone(info), error: null, asleep: null });
    await wait(0);
    expect(await unsaved()).toEqual([]);
  });
});

describe("the list of profiles", () => {
  const support = { support: { kind: "supported", desktop: "Windows" }, focused: null, recent: ["other.exe"], presets: [] };
  const list = async () => {
    await fireEvent.click(screen.getByRole("button", { name: /^Profiles:/ }));
    return within(screen.getByRole("group", { name: "Profiles" })).getAllByRole("button");
  };

  it("has the desktop's and one for each app the user gave one, never the slots", async () => {
    const rules = [
      { lighting: null, name: "Marvel Rivals", app: "marvel.exe", mouse_profile: 2 },
      { lighting: null, name: "PEAK", app: "peak.exe", mouse_profile: 2 },
      { lighting: "Work", name: "Code", app: "code.exe", mouse_profile: null },
    ];
    api.profiles.mockResolvedValue({ ...support, profiles: { enabled: true, rules, other_mouse_profile: null } });
    api.appIcons.mockResolvedValue({});
    const onapps = vi.fn();
    render(Mouse, { props: { info, error: null, asleep: null, onapps } });
    await wait(0);
    expect(screen.getByRole("button", { name: "Profiles: Desktop" })).toBeTruthy();
    const items = await list();
    expect(items.map((b) => b.textContent!.trim())).toEqual(["Desktop", "Marvel Rivals", "PEAK"]);
    // Two apps may share a slot: the one clicked is the one shown.
    await fireEvent.click(items[2]);
    await wait(0);
    expect(screen.getByRole("button", { name: "Profiles: PEAK" })).toBeTruthy();
    expect((await list()).map((b) => b.getAttribute("aria-pressed"))).toEqual(["false", "false", "true"]);
    expect(api.setActiveProfile).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("button", { name: "Choose a game or app" }));
    expect(onapps).toHaveBeenCalledOnce();
    cleanup();
    // Opened from the list of apps: the one chosen there.
    render(Mouse, { props: { info, error: null, asleep: null, initialTab: "buttons-2", openedApp: "peak.exe" } });
    await wait(0);
    expect(screen.getByRole("button", { name: "Profiles: PEAK" })).toBeTruthy();
    api.profiles.mockReset();
  });

  it("opens the slot chosen for the desktop", async () => {
    api.profiles.mockResolvedValue({ ...support, profiles: { enabled: true, rules: [], other_mouse_profile: 2 } });
    render(Mouse, { props: { info, error: null, asleep: null } });
    await wait(0);
    expect(screen.getByRole("button", { name: "Profiles: Slot 1" })).toBeTruthy();
    await fireEvent.click((await list())[0]);
    await wait(0);
    expect(screen.getByRole("button", { name: "Profiles: Desktop" })).toBeTruthy();
    api.profiles.mockReset();
  });
});

describe("the menu of a button", () => {
  const click = (button: number) => ({ type: "mouse" as const, button });
  const off = { type: "disabled" as const };
  const three = (): MouseState => {
    const s = state();
    for (const p of s.profiles) p.settings.buttons = [click(1), click(2), click(4)];
    return s;
  };
  const start = async (mouse = info) => {
    api.mouseState.mockImplementation(async () => three());
    api.saveProfile.mockImplementation(async (n: number, saved: ProfileSettings) => {
      const s = three();
      s.profiles[n - 1].settings = saved;
      return s;
    });
    api.factorySettings.mockResolvedValue({ ...settings(), buttons: [click(1), click(2), click(5)] });
    const rules = [{ lighting: null, name: "PEAK", app: "peak.exe", mouse_profile: 2 }];
    api.profiles.mockResolvedValue({ support: { kind: "supported", desktop: "Windows" }, focused: null, recent: [], presets: [], profiles: { enabled: true, rules, other_mouse_profile: 1 } });
    api.appIcons.mockResolvedValue({});
    await open(mouse, "buttons-1");
  };
  afterEach(() => api.profiles.mockReset());
  const label = (i: number) => [...document.querySelectorAll<HTMLElement>(".labels .label")].find((l) => l.querySelector("[aria-hidden]")!.textContent === `G${i + 1}`)!;
  const menu = async (i: number) => {
    const allowed = await fireEvent.contextMenu(label(i));
    await wait(0);
    expect(allowed).toBe(false);
  };
  const item = (name: string | RegExp) => screen.getByRole("menuitem", { name });
  const choose = async (name: string | RegExp) => { await fireEvent.click(item(name)); await wait(50); };
  const does = () => [0, 1, 2].map((i) => label(i).querySelector("strong")!.textContent);
  const save = async () => { await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" })); await wait(0); };

  it("disables, undoes and goes back to the original without writing to the mouse", async () => {
    await start();
    const before = does();
    await menu(2);
    expect(api.factorySettings).toHaveBeenCalledExactlyOnceWith(1);
    await choose("Disable");
    expect(does()[2]).toBe("Disabled");
    expect(screen.queryByRole("menu")).toBeNull();
    await menu(2);
    await choose(/^Undo change/);
    expect(does()).toEqual(before);
    await menu(2);
    expect(screen.queryByRole("menuitem", { name: /^Undo change/ })).toBeNull();
    await choose("Back to original Forward");
    expect(does()[2]).toBe("Forward");
    expect(api.saveProfile).not.toHaveBeenCalled();
  });

  it("copies, pastes and swaps", async () => {
    await start();
    const [left, right, back] = does();
    await menu(1);
    expect(item("Paste function").getAttribute("aria-disabled")).toBe("true");
    await choose("Copy function");
    await menu(2);
    await choose(`Paste function ${right}`);
    expect(does()).toEqual([left, right, right]);
    await menu(2);
    await choose(/^Undo change/);
    await menu(0);
    await choose("Swap with");
    await choose(`G3 ${back}`);
    expect(does()).toEqual([back, right, left]);
  });

  it("never leaves the mouse without its left click", async () => {
    await start();
    await menu(0);
    expect(item("Disable Only left click").getAttribute("aria-disabled")).toBe("true");
    await choose("Disable Only left click");
    expect(screen.getByRole("menu")).toBeTruthy();
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("menu")).toBeNull();
    // Swapped here, the other profile would lose its own.
    await menu(0);
    await choose("Swap with");
    await choose(/^G3/);
    await menu(0);
    await choose("Use also in");
    expect(item(/^PEAK/).getAttribute("aria-disabled")).toBe("true");
  });

  it("gives the button to another profile, saved with the same Save", async () => {
    await start();
    await menu(2);
    await choose("Disable");
    await menu(2);
    await choose("Use also in");
    await choose("PEAK");
    expect(screen.getByText("G3 also in PEAK. Not saved yet.")).toBeTruthy();
    expect(api.saveProfile).not.toHaveBeenCalled();
    await save();
    expect(api.saveProfile.mock.calls.map(([n, s]) => [n, s.buttons])).toEqual([[1, [click(1), click(2), off]], [2, [click(1), click(2), off]]]);
    expect((screen.getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("asks to keep each profile before saving the next where a save can be undone", async () => {
    acceptNoWarranty(`${info.product_id}-radio`);
    await start({ ...info, verified: true, experimental: true, receiver: true });
    await menu(2);
    await choose("Disable");
    await menu(2);
    await choose("Use also in");
    await choose("PEAK");
    await save();
    expect(api.saveProfile.mock.calls.map(([n]) => n)).toEqual([1]);
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(api.saveProfile.mock.calls.map(([n]) => n)).toEqual([1, 2]);
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole("button", { name: "Keep changes" })).toBeNull();
  });

  it("saves no other profile when the first is undone", async () => {
    acceptNoWarranty(`${info.product_id}-radio`);
    await start({ ...info, verified: true, experimental: true, receiver: true });
    await menu(2);
    await choose("Disable");
    await menu(2);
    await choose("Use also in");
    await choose("PEAK");
    await save();
    await fireEvent.click(screen.getByRole("button", { name: "Undo now" }));
    await wait(0);
    expect(api.undoLastWrite).toHaveBeenCalledOnce();
    expect(api.saveProfile).toHaveBeenCalledOnce();
  });

  it("keeps the profile that could not be saved, and Discard drops it", async () => {
    await start();
    await menu(1);
    await choose("Copy function");
    await menu(1);
    await choose("Use also in");
    await choose("PEAK");
    api.saveProfile.mockRejectedValue("the mouse did not answer");
    await save();
    const discard = screen.getByRole("button", { name: "Discard" }) as HTMLButtonElement;
    expect(discard.disabled).toBe(false);
    await fireEvent.click(discard);
    await wait(0);
    expect(discard.disabled).toBe(true);
  });

  it("does not open where nothing can be changed", async () => {
    await start({ ...info, verified: false, writable: false });
    await menu(1);
    expect(screen.queryByRole("menu")).toBeNull();
  });
});

describe("enabling and disabling profiles", () => {
  it("puts the box back when the mouse refuses the change", async () => {
    api.setProfileEnabled.mockRejectedValue("at least one profile must stay enabled");
    await open(info, "memory");
    const box = screen.getByRole("checkbox", { name: "Enabled: Slot 2" }) as HTMLInputElement;
    expect(box.checked).toBe(true);
    await fireEvent.click(box);
    await wait(0);
    expect(api.setProfileEnabled).toHaveBeenCalledWith(2, false);
    expect(screen.getByText(/at least one profile must stay enabled/)).toBeTruthy();
    expect(box.checked).toBe(true);
  });

  it("shows the new state when the mouse takes it", async () => {
    api.setProfileEnabled.mockImplementation(async () => {
      const next = state();
      next.profiles[1].enabled = false;
      return next;
    });
    await open(info, "memory");
    const box = screen.getByRole("checkbox", { name: "Enabled: Slot 2" }) as HTMLInputElement;
    await fireEvent.click(box);
    await wait(0);
    expect((screen.getByRole("checkbox", { name: "Enabled: Slot 2" }) as HTMLInputElement).checked).toBe(false);
  });
});

describe("a tested mouse", () => {
  it("saves without asking anything", async () => {
    await open();
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(api.saveProfile).toHaveBeenCalledOnce();
  });

  it("calls a model confirmed through its receiver supported, and keeps the box and the undo (issue #363)", async () => {
    await open({ ...info, product_id: 0x4074, model: "G305", receiver: true, experimental: true, receiver_confirmed: true });
    expect(screen.getByText("Tested")).toBeTruthy();
    await showSection("Memory");
    expect(screen.getByText("Confirmed through the receiver.")).toBeTruthy();
    await showSection("DPI");
    expect(screen.queryByText("Experimental")).toBeNull();
    expect(screen.queryByText(/Experimental: saving through the receiver/)).toBeNull();
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("A tester has saved to the G305 through a LIGHTSPEED receiver");
    expect(dialog.textContent).not.toContain("never been tested");
    expect(api.saveProfile).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(within(dialog).getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Keep changes" })).toBeTruthy();
  });

  // Issue #4: saves over the radio, as G HUB does, experimental on a tested memory format.
  it("saves through its receiver after the No warranty box, with the undo", async () => {
    await open({ ...info, product_id: 0xc08d, model: "G502 HERO Wireless", receiver: true, experimental: true });
    expect(screen.getByText(/Experimental: saving through the receiver/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Send test report" })).toBeTruthy();
    await showSection("Memory");
    expect((screen.getAllByRole("checkbox", { name: /^Enabled/ })[0] as HTMLInputElement).disabled).toBe(true);
    await showSection("DPI");
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    const dialog = screen.getByRole("dialog");
    expect(dialog.textContent).toContain("no tester has confirmed a save to this model through a LIGHTSPEED receiver");
    expect(dialog.textContent).not.toContain("saving through a LIGHTSPEED receiver");
    expect(api.saveProfile).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(within(dialog).getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Keep changes" })).toBeTruthy();
  });

  it("saves over Bluetooth after its own No warranty box, with the undo (issue #43)", async () => {
    const g604 = {
      ...info,
      product_id: 0x4085,
      model: "G604",
      onboard: { ...info.onboard, profile_format: 3, sector_size: 255 },
      bluetooth: 0xb024,
      experimental: true,
    };
    // The box ticked for its receiver does not count over Bluetooth.
    acceptNoWarranty("16517-radio");
    await open(g604);
    expect(screen.getByText(/Experimental: saving over Bluetooth/)).toBeTruthy();
    expect(screen.queryByText(/Read-only over Bluetooth/)).toBeNull();
    expect(screen.getByRole("button", { name: "Send test report" })).toBeTruthy();
    await showSection("Memory");
    expect((screen.getAllByRole("checkbox", { name: /^Enabled/ })[0] as HTMLInputElement).disabled).toBe(true);
    await showSection("DPI");
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("but never over Bluetooth yet");
    expect(dialog.textContent?.replace(/\s+/g, " ")).toContain("loses its Bluetooth connection while saving");
    expect(dialog.textContent).toMatch(/Over Bluetooth it does not save when the battery is below 15%/);
    expect(api.saveProfile).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(within(dialog).getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Keep changes" })).toBeTruthy();
  });

  it("says a tester confirmed saving over Bluetooth, and keeps the box and the undo (issue #43)", async () => {
    await open({
      ...info,
      product_id: 0x4086, // its own No warranty key: the box of the test above is already ticked
      model: "G604",
      onboard: { ...info.onboard, profile_format: 3, sector_size: 255 },
      bluetooth: 0xb024,
      bluetooth_confirmed: true,
      experimental: true,
    });
    expect(screen.getByText("Confirmed over Bluetooth.")).toBeTruthy();
    expect(screen.queryByText(/Experimental: saving over Bluetooth/)).toBeNull();
    expect(screen.queryByText(/but never over Bluetooth yet/)).toBeNull();
    // The polling rate is the link's over Bluetooth.
    expect(screen.getByTestId("polling-bluetooth").textContent).toMatch(/about 133 Hz/);
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("A tester has saved to the G604 over Bluetooth");
    expect(dialog.textContent).not.toContain("never over Bluetooth yet");
    expect(api.saveProfile).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(within(dialog).getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Keep changes" })).toBeTruthy();
  });

  it("shows no Bluetooth note on the polling rate with the cable or a receiver", async () => {
    await open();
    expect(screen.queryByTestId("polling-bluetooth")).toBeNull();
  });

  it("switches profiles through its receiver but does not save there", async () => {
    await open({ ...info, receiver: true, writable: false });
    expect(screen.getByText(/but it does not save here/)).toBeTruthy();
    expect(firstLevel().matches(":disabled")).toBe(false);
    expect((screen.getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement).disabled).toBe(true);
    // Issue #4: the tester was asked for a report from this page.
    expect(screen.getByRole("button", { name: "Send test report" })).toBeTruthy();
  });
});

describe("the sections of the page", () => {
  const catalog = () => {
    api.keyCatalog.mockResolvedValue({ targets: [{ usage: 0x06, name: "C" }, { usage: 0x28, name: "Enter" }] });
    api.softMacros.mockResolvedValue(null);
  };

  it("opens on the buttons, and a change stays when another section is shown", async () => {
    catalog();
    await open(info, "");
    expect(screen.queryByRole("spinbutton")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Right click" }));
    await showSection("DPI");
    await changeFirstLevel(1000);
    await showSection("Buttons");
    await fireEvent.click(screen.getByRole("button", { name: "Discard" }));
    // Its label beside the drawing, and the choice in the list.
    expect(screen.getAllByRole("button", { name: "Left click" }).map((b) => b.getAttribute("aria-pressed"))).toEqual(["true", "true"]);
  });

  it("looking at a group of functions changes nothing, and a command is saved as its keys", async () => {
    catalog();
    api.mouseState.mockImplementation(async () => {
      const s = state();
      for (const p of s.profiles) p.settings.buttons = [{ type: "mouse", button: 1 }, { type: "mouse", button: 1 }];
      return s;
    });
    await open(info, "buttons");
    const save = screen.getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement;
    await fireEvent.click(screen.getByRole("button", { name: "Keys" }));
    expect(save.disabled).toBe(true);
    await fireEvent.click(screen.getByRole("button", { name: "Commands" }));
    await fireEvent.click(screen.getByRole("button", { name: "Copy" }));
    await fireEvent.click(save);
    await wait(0);
    expect(api.saveProfile.mock.calls[0][1].buttons).toEqual([{ type: "key", modifiers: 1, key: 6 }, { type: "mouse", button: 1 }]);
  });

  const saved = async () => {
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    return api.saveProfile.mock.calls[0][1].buttons;
  };

  it("assigns the combination pressed, and a modifier alone only waits", async () => {
    catalog();
    await open(info, "buttons");
    await fireEvent.click(screen.getByRole("button", { name: "Keys" }));
    const capture = screen.getByRole("button", { name: /press a key/ });
    await fireEvent.keyDown(capture, { code: "KeyC", key: "c" });
    expect((screen.getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(capture);
    await fireEvent.keyDown(capture, { code: "ShiftLeft", key: "Shift", shiftKey: true });
    expect(capture.getAttribute("aria-pressed")).toBe("true");
    await fireEvent.keyDown(capture, { code: "Enter", key: "Enter", shiftKey: true });
    expect((await saved())[0]).toEqual({ type: "key", modifiers: 2, key: 0x28 });
  });

  it("moves a DPI level along the scale, and by the mouse's own step with the arrow keys", async () => {
    await open(info, "dpi");
    const knob = screen.getByRole("slider", { name: "DPI 1" }) as HTMLInputElement;
    expect(knob.getAttribute("aria-valuetext")).toBe("800");
    await fireEvent.keyDown(knob, { key: "ArrowRight" });
    expect(firstLevel().value).toBe(String(800 + info.dpi.step));
    await fireEvent.input(knob, { target: { value: "0" } });
    expect(firstLevel().value).toBe(String(info.dpi.min));
    await fireEvent.input(knob, { target: { value: "1" } });
    expect(firstLevel().value).toBe(String(info.dpi.max));
  });

  it("keeps to the values the mouse lists and, on profile format 10, to its number of levels (issue #490)", async () => {
    const list = [100, 790, 800, 1000, 44000];
    await open({ ...info, dpi: { min: 100, max: 44000, step: 0, list }, onboard: { ...info.onboard, profile_format: 10, sector_size: 255 } }, "dpi");
    const knob = screen.getByRole("slider", { name: "DPI 1" }) as HTMLInputElement;
    for (const [key, taken] of [["ArrowRight", 1000], ["ArrowLeft", 800], ["ArrowLeft", 790]] as const) {
      await fireEvent.keyDown(knob, { key });
      expect(firstLevel().value).toBe(String(taken));
    }
    expect(screen.queryByRole("button", { name: "+ Add level" })).toBeNull();
    expect((screen.getByRole("button", { name: "Remove level" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByTestId("levels-fixed")).toBeTruthy();
    expect(screen.getByTestId("polling-both")).toBeTruthy();
  });

  it("finds a function by its name, and a function dragged onto a button is its function", async () => {
    catalog();
    api.mouseState.mockImplementation(async () => {
      const s = state();
      for (const p of s.profiles) p.settings.buttons = [{ type: "mouse", button: 1 }, { type: "mouse", button: 2 }];
      return s;
    });
    await open(info, "buttons");
    await fireEvent.input(screen.getByRole("searchbox"), { target: { value: "MUTE" } });
    const mute = screen.getByRole("button", { name: "Mute" });
    await fireEvent.dragStart(mute);
    const label = screen.getAllByRole("button", { name: "Right click" }).find((b) => b.closest(".labels"))!;
    await fireEvent.dragOver(label);
    await fireEvent.drop(label);
    expect(await saved()).toEqual([{ type: "mouse", button: 1 }, { type: "consumer", usage: 0xe2 }]);
  });
});
