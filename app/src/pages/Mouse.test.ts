import { cleanup, fireEvent, render, screen, within } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  profiles: vi.fn(),
  setProfiles: vi.fn(),
  appIcons: vi.fn(),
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
  writeLog: vi.fn(),
  githubStatus: vi.fn(),
  githubSubmitReport: vi.fn(),
  mouseBackups: vi.fn(),
  restoreMouseBackup: vi.fn(),
  keepChanges: vi.fn(),
  undoLastWrite: vi.fn(),
  unifyingAccess: vi.fn(),
  grantUnifyingAccess: vi.fn(),
  revokeUnifyingAccess: vi.fn(),
  keyCatalog: vi.fn(),
  softMacros: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.5.2" }));

import type { LedZone, MouseInfo, MouseState, ProfileSettings } from "../lib/api";
import { resetGithubSendForTest } from "../components/GithubSend.svelte";
import { acceptNoWarranty } from "../lib/noWarranty";
import Mouse from "./Mouse.svelte";
import { readOnly as global } from "../lib/readOnly.svelte";
import { logitechMouseKey, profileName, setProfileName } from "../lib/profileNames.svelte";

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

function firstLevel() {
  return screen.getAllByRole("spinbutton")[0] as HTMLInputElement;
}

async function changeFirstLevel(value: number) {
  await fireEvent.change(firstLevel(), { target: { value: String(value) } });
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.clearAllMocks();
  resetGithubSendForTest();
  api.mouseState.mockImplementation(async () => state());
  api.mouseLive.mockImplementation(async () => ({ active_profile: 1, active_dpi_index: 0, current_dpi: 800, battery: null }));
  api.previewDpi.mockResolvedValue(undefined);
  api.revertPreview.mockResolvedValue(undefined);
  api.saveProfile.mockImplementation(async () => state());
  api.setActiveProfile.mockImplementation(async () => ({ ...state(), active_profile: 2 }));
  api.appSettings.mockResolvedValue({ system: "linux x86_64" });
  api.writeLog.mockResolvedValue([]);
  api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
  api.githubSubmitReport.mockResolvedValue({ number: 42, url: "https://github.com/hex-dump/perihub/issues/42", commented: false });
  api.keepChanges.mockResolvedValue(true);
  api.undoLastWrite.mockImplementation(async () => ({ state: state(), profiles: [1], macros: false, directory: false }));
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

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

describe("pending previews", () => {
  it("are dropped by Make active", async () => {
    await open();
    await changeFirstLevel(1000);

    await showSection("Memory");
    await fireEvent.click(screen.getByRole("button", { name: "Make active: Slot 2" }));
    await wait(PREVIEW_WAIT);

    expect(api.setActiveProfile).toHaveBeenCalledWith(2);
    expect(api.previewDpi).not.toHaveBeenCalled();
  });

  it("are dropped by choosing another profile", async () => {
    await open();
    await changeFirstLevel(1000);

    await editSlot(2);
    await wait(PREVIEW_WAIT);

    expect(api.previewDpi).not.toHaveBeenCalled();
    expect(firstLevel().value).toBe("800");
  });

  it("reads again without repeating a save that may still finish", async () => {
    await open();
    await changeFirstLevel(1000);
    api.saveProfile.mockRejectedValueOnce("the request may still finish on it");
    api.mouseState.mockRejectedValueOnce("still finishing an earlier request");
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(PREVIEW_WAIT);
    expect(screen.queryByRole("button", { name: "Save to mouse" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Read again" }));
    await wait(PREVIEW_WAIT);
    expect(firstLevel().value).toBe("800");
    expect(api.saveProfile).toHaveBeenCalledOnce();
  });

  it("are dropped by saving", async () => {
    await open();
    await changeFirstLevel(1000);

    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(PREVIEW_WAIT);

    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(api.saveProfile.mock.calls[0][1].dpi_levels[0]).toBe(1000);
    expect(api.previewDpi).not.toHaveBeenCalled();
  });
});

describe("the saved message", () => {
  async function save() {
    await open();
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
  }

  it("appears next to the Save button, so the page does not move", async () => {
    await save();
    const message = screen.getByText("Slot 1 saved to the mouse.");
    expect(message.closest("footer")).toBe(screen.getByRole("button", { name: "Save to mouse" }).closest("footer"));
  });

  it("goes away after a few seconds", async () => {
    await save();
    await wait(4000);
    expect(screen.queryByText("Slot 1 saved to the mouse.")).toBeNull();
  });
});

describe("the experimental notice", () => {
  it("offers the test report for a mouse not tested yet, and not for a tested one", async () => {
    const page = await open({ ...info, verified: false, writable: false, writable_format: false });
    await wait(0);
    expect(screen.getByRole("button", { name: "Copy test report" })).toBeTruthy();
    page.unmount();

    await open();
    expect(screen.queryByRole("button", { name: "Copy test report" })).toBeNull();
  });
});

describe("a device on a receiver that PeriHub does not support", () => {
  const bolt = {
    product_id: 0xc548,
    name: "Logi Bolt receiver",
    collections: ["interface 2, usage page ff00, usage 0002"],
    bolt: true,
    unifying: false,
    direct: false,
    reachable: true,
    denied: false,
    open_slots: [1],
    slots: ["slot 1: HID++ 4.5"],
    unsupported: [
      {
        slot: 1,
        name: "MX Master 3S",
        kind: 3,
        protocol: "4.5",
        wireless_id: null,
        device_info: null,
        firmware: [],
        features: [],
        dpi: null,
        report_rates_ms: [],
        onboard: null,
        lighting: null,
        led_zones: [],
        battery: null,
        battery_reply: null,
        read_only: false,
        read_errors: [],
      },
    ],
  };
  const note = "Logi Bolt receiver c548, slot 1: MX Master 3S is not supported yet";
  const access = { rule_installed: false, supported: true, manual_install: "install", manual_remove: "remove" };

  beforeEach(() => {
    api.unifyingAccess.mockResolvedValue(access);
    api.grantUnifyingAccess.mockResolvedValue(undefined);
    api.revokeUnifyingAccess.mockResolvedValue(undefined);
  });

  it("is pointed to its own page instead of an error", async () => {
    render(Mouse, { props: { info: null, error: note, asleep: null, receivers: [bolt] } });
    await wait(0);
    expect(screen.getByText("MX Master 3S is paired with your Logi Bolt receiver.")).toBeTruthy();
    expect(screen.getByText(/Its own page shows what it can do/)).toBeTruthy();
    expect(screen.queryByText(note)).toBeNull();
  });

  it("explains why a Unifying receiver stays closed on Linux", async () => {
    const unifying = {
      ...bolt,
      product_id: 0xc52b,
      name: "Unifying receiver",
      bolt: false,
      unifying: true,
      denied: true,
      slots: ["could not ask: Permission denied"],
      unsupported: [],
    };
    // The core no longer reports the refusal as a connection error: only another mouse's error can be there.
    render(Mouse, { props: { info: null, error: null, asleep: null, receivers: [unifying] } });
    await wait(0);
    expect(screen.queryByText(/install the PeriHub udev rule/)).toBeNull();
    expect(screen.getByText("PeriHub cannot open your Unifying receiver.")).toBeTruthy();
    expect(screen.getByText(/every key you press on the keyboards paired with this receiver/)).toBeTruthy();

    // The rule is installed only after the box is ticked.
    const allow = screen.getByRole("button", { name: "Allow PeriHub to open the receiver" }) as HTMLButtonElement;
    expect(allow.disabled).toBe(true);
    await fireEvent.click(screen.getByRole("checkbox", { name: /I understand that every program/ }));
    await fireEvent.click(allow);
    await wait(0);
    expect(api.grantUnifyingAccess).toHaveBeenCalledOnce();
    expect(screen.getByText(/Permission given/)).toBeTruthy();
  });

  it("offers to remove the rule once PeriHub installed it", async () => {
    api.unifyingAccess.mockResolvedValue({ ...access, rule_installed: true });
    const open = {
      ...bolt,
      product_id: 0xc52b,
      name: "Unifying receiver",
      bolt: false,
      unifying: true,
      unsupported: [],
    };
    render(Mouse, { props: { info: null, error: null, asleep: null, receivers: [open] } });
    await wait(0);
    await fireEvent.click(screen.getByRole("button", { name: "Remove permission" }));
    await wait(0);
    expect(api.revokeUnifyingAccess).toHaveBeenCalledOnce();
    expect(screen.getByText(/Permission removed/)).toBeTruthy();
  });

  it("still offers a report when the Bolt receiver is reached but nothing answered", async () => {
    render(Mouse, {
      props: { info: null, error: null, asleep: null, receivers: [{ ...bolt, slots: [], unsupported: [] }] },
    });
    await wait(0);
    expect(screen.getByText(/nothing paired with it has answered/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Send test report" })).toBeTruthy();
  });

  // Issue #379: the error, one report (the mouse's, not the receiver's), and no "nothing has answered".
  it("offers the report of a mouse that could not be opened, also behind a receiver", async () => {
    const link = { receiver_id: 0xc547, slot: 1, wireless_id: 0x4093 };
    const lightspeed = { ...bolt, product_id: 0xc547, name: "LIGHTSPEED receiver", bolt: false, unsupported: [] };
    const error = "G Pro X Superlight: refused (0x05), while reading the profile list (HID++ 0x8100 function 5)";
    const mouse = {
      product_id: 0xc094, model: "G Pro X Superlight", bluetooth: null, link, error: "refused (0x05)",
      step: "reading the profile list", request: "0x8100 function 5", transcript: "", message: error,
    };
    api.appSettings.mockResolvedValue({ system: "windows x86_64" });
    render(Mouse, { props: { info: null, error, asleep: null, receivers: [lightspeed], unopened: [mouse] } });
    await wait(0);
    expect(screen.getByRole("alert").textContent).toBe(error);
    expect(screen.getByText(/recognized your G Pro X Superlight but could not open it/)).toBeTruthy();
    expect(screen.queryByText(/LIGHTSPEED receiver/)).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Send test report" }));
    await wait(0);
    expect(document.body.textContent).toContain("Mouse: G Pro X Superlight (not opened)");
    await fireEvent.click(screen.getByRole("button", { name: "Send to GitHub" }));
    await wait(0);
    expect(api.githubSubmitReport).toHaveBeenCalledWith(
      expect.stringContaining("G Pro X Superlight"),
      expect.stringContaining("Mouse: G Pro X Superlight (not opened)"),
    );
  });

  // Issue #4: a G502 on a POWERPLAY receiver, and PeriHub showed nothing at all.
  it("offers a report when a LIGHTSPEED receiver is reached but nothing answered", async () => {
    const lightspeed = {
      ...bolt,
      product_id: 0xc53a,
      name: "LIGHTSPEED receiver",
      bolt: false,
      slots: ["slot 1: no answer", "slot 2: no answer"],
      unsupported: [],
    };
    render(Mouse, { props: { info: null, error: null, asleep: null, receivers: [lightspeed] } });
    await wait(0);
    expect(screen.getByText(/PeriHub sees your LIGHTSPEED receiver, but nothing paired with it has answered/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Send test report" })).toBeTruthy();
  });

  it("does not say nothing answered when a mouse answered but could not be opened", async () => {
    const lightspeed = { ...bolt, product_id: 0xc539, name: "LIGHTSPEED receiver", bolt: false, unsupported: [] };
    const error = "LIGHTSPEED receiver c539: onboard profile memory uses an unknown format";
    render(Mouse, { props: { info: null, error, asleep: null, receivers: [lightspeed] } });
    await wait(0);
    expect(screen.getByText(error)).toBeTruthy();
    expect(screen.queryByText(/nothing paired with it has answered/)).toBeNull();
    expect(screen.getByRole("button", { name: "Send test report" })).toBeTruthy();
  });

  it("only says the mouse is asleep when it is", async () => {
    const lightspeed = { ...bolt, product_id: 0xc539, name: "LIGHTSPEED receiver", bolt: false, unsupported: [] };
    render(Mouse, { props: { info: null, error: null, asleep: "G903 HERO", receivers: [lightspeed] } });
    await wait(0);
    expect(screen.getByText(/The G903 HERO is turned off or asleep/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send test report" })).toBeNull();
  });

  it("is not shown while a supported mouse is open", async () => {
    render(Mouse, { props: { info, error: null, asleep: null, receivers: [bolt] } });
    await wait(0);
    expect(screen.queryByText(/is paired with your/)).toBeNull();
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

describe("a new device status", () => {
  it("keeps unsaved changes when it is about another device", async () => {
    const page = await open();
    await changeFirstLevel(1000);
    expect(api.mouseState).toHaveBeenCalledOnce();

    // The keyboard was plugged in, or another program started: the same mouse, in a new status.
    await page.rerender({ info: structuredClone(info), error: null, asleep: null });
    await wait(0);
    expect(api.mouseState).toHaveBeenCalledOnce();
    expect(firstLevel().value).toBe("1000");
  });

  it("reads the mouse again when the mouse itself was opened again", async () => {
    const page = await open({ ...info, verified: false, experimental: true });
    await page.rerender({ info: { ...info, verified: false, experimental: false, writable: false }, error: null, asleep: null });
    await wait(0);
    expect(api.mouseState).toHaveBeenCalledTimes(2);

    // Unplugged and plugged back in.
    await page.rerender({ info: null, error: null, asleep: null });
    await page.rerender({ info: structuredClone(info), error: null, asleep: null });
    await wait(0);
    expect(api.mouseState).toHaveBeenCalledTimes(3);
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

  it("puts back only the profile that is undone after the first is kept", async () => {
    acceptNoWarranty(`${info.product_id}-radio`);
    await start({ ...info, verified: true, experimental: true, receiver: true });
    await menu(1);
    await choose("Copy function");
    await menu(2);
    await choose(/^Paste function/);
    await menu(2);
    await choose("Use also in");
    await choose("PEAK");
    await save();
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    await fireEvent.click(screen.getByRole("button", { name: "Undo now" }));
    await wait(0);
    expect(api.keepChanges).toHaveBeenCalledOnce();
    expect(api.undoLastWrite).toHaveBeenCalledOnce();
    expect(api.saveProfile.mock.calls.map(([n]) => n)).toEqual([1, 2]);
    // Nothing is left waiting to be saved by itself later.
    expect((screen.getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it.each([
    ["undone", "Undo now", () => {}],
    ["put back by itself", "Keep changes", () => api.keepChanges.mockResolvedValueOnce(false)],
    ["not confirmed", "Keep changes", () => api.keepChanges.mockRejectedValueOnce("the mouse did not answer")],
  ])("saves no other profile after a later reset when the first was %s", async (_, answer, prepare) => {
    acceptNoWarranty(`${info.product_id}-radio`);
    await start({ ...info, verified: true, experimental: true, receiver: true });
    api.restoreFactory.mockImplementation(async () => three());
    await menu(2);
    await choose("Disable");
    await menu(2);
    await choose("Use also in");
    await choose("PEAK");
    await save();
    prepare();
    await fireEvent.click(screen.getByRole("button", { name: answer }));
    await wait(0);
    await showSection("Memory");
    await fireEvent.click(screen.getByRole("button", { name: "Factory settings: Slot 1" }));
    await fireEvent.click(screen.getByRole("button", { name: "Reset this slot?" }));
    await wait(0);
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
    await wait(0);
    expect(api.restoreFactory).toHaveBeenCalledOnce();
    expect(api.saveProfile.mock.calls.map(([n]) => n)).toEqual([1]);
    // The other profile still has its change, for the next Save.
    await save();
    expect(api.saveProfile.mock.calls.map(([n]) => n)).toEqual([1, 2]);
  });

  it("replaces the browser's menu on the mouse only", async () => {
    await start();
    expect(await fireEvent.contextMenu(document.querySelector(".labels ~ svg, svg:has(~ .labels)")!)).toBe(false);
    expect(await fireEvent.contextMenu(document.body)).toBe(true);
    expect(await fireEvent.keyDown(window, { key: "F5" })).toBe(true);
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

describe("a mouse nothing was saved to", () => {
  const blank = async (): Promise<MouseState> => ({ ...state(), profile_list: "factory" });

  it("says that the factory profiles are shown and that the first save creates the list", async () => {
    api.mouseState.mockImplementation(blank);
    await open();
    expect(screen.getByText(/Nothing has been saved to this mouse yet/)).toBeTruthy();
    expect(screen.getByText(/Your first save also creates the mouse's own profile list/)).toBeTruthy();
  });

  it("tells the owner of an untested mouse how to get a profile list first", async () => {
    api.mouseState.mockImplementation(blank);
    await open({ ...info, verified: false, experimental: true });
    expect(screen.getByText(/save a profile once with Logitech G HUB/)).toBeTruthy();
  });

  it("says that a damaged profile list is not saved over", async () => {
    api.mouseState.mockImplementation(async (): Promise<MouseState> => ({ ...state(), profile_list: "damaged" }));
    await open();
    expect(screen.getByText(/The profile list in this mouse's memory is damaged/)).toBeTruthy();
    expect(screen.queryByText(/Nothing has been saved to this mouse yet/)).toBeNull();
  });

  it("says nothing for a mouse with its own profile list", async () => {
    await open();
    expect(screen.queryByText(/Nothing has been saved to this mouse yet/)).toBeNull();
  });
});

describe("a memory format nobody has tested", () => {
  const onboard = { ...info.onboard, sector_size: 255 };
  const experimental = {
    ...info,
    model: "G403 HERO",
    product_id: 0xc08f,
    onboard,
    verified: false,
    experimental: true,
    writable: true,
  };

  /** A mouse nobody has saved to with PeriHub yet, so that the "No warranty" box was never ticked. */
  const firstTime = (productId: number) => ({ ...experimental, model: "G402", product_id: productId });

  async function clickSave() {
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
  }

  it("can be edited straight away, with a notice that asks for feedback", async () => {
    await open(experimental);
    expect(firstLevel().matches(":disabled")).toBe(false);
    expect(screen.queryByRole("button", { name: "Edit anyway…" })).toBeNull();
    expect(screen.getByText(/Experimental: not tested yet/)).toBeTruthy();
    expect(screen.getByText(/profile\s+format 2, 255-byte sectors/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Copy test report" })).toBeTruthy();
  });

  it("asks for the No warranty box before the first save only", async () => {
    await open(firstTime(0xc07e));
    await changeFirstLevel(1000);
    await clickSave();
    // The dialog is loaded when first opened.
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("Save to the G402?");
    expect(screen.getByRole("note").textContent).toContain("accepts no responsibility for any damage");
    expect(api.saveProfile).not.toHaveBeenCalled();
    const confirm = within(dialog).getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    expect(confirm.disabled).toBe(false);
    await fireEvent.click(confirm);
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(screen.queryByRole("dialog")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));

    // The second save goes straight to the mouse.
    await changeFirstLevel(1200);
    await clickSave();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.saveProfile).toHaveBeenCalledTimes(2);
  });

  it("saves nothing when the box is cancelled", async () => {
    await open(firstTime(0xc07f));
    await changeFirstLevel(1000);
    await clickSave();
    await fireEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    await wait(0);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.saveProfile).not.toHaveBeenCalled();
  });

  it("asks before a factory reset too", async () => {
    await open(firstTime(0xc080));
    await showSection("Memory");
    await fireEvent.click(screen.getByRole("button", { name: "Factory settings: Slot 1" }));
    await fireEvent.click(screen.getByRole("button", { name: "Reset this slot?" }));
    await wait(0);
    const dialog = screen.getByRole("dialog");
    expect(within(dialog).getByRole("button", { name: "Reset this slot" })).toBeTruthy();
    expect(api.restoreFactory).not.toHaveBeenCalled();
  });

  it("does not enable or disable profiles", async () => {
    await open(experimental);
    await showSection("Memory");
    const enabled = screen.getAllByRole("checkbox", { name: /^Enabled/ }) as HTMLInputElement[];
    expect(enabled.every((c) => c.disabled)).toBe(true);
  });

  describe("after the No warranty box", () => {
    beforeEach(() => acceptNoWarranty(experimental.product_id));

    it("asks to keep a save, and undoes it after 15 seconds without an answer", async () => {
      await open(experimental);
      await changeFirstLevel(1000);
      await clickSave();
      expect(screen.getByRole("alertdialog").textContent).toContain("Keep these changes?");
      await wait(15_000);
      expect(api.undoLastWrite).toHaveBeenCalledOnce();
      expect(screen.queryByRole("alertdialog")).toBeNull();
      expect(screen.getByText("Changes undone: the backup is back on the mouse.")).toBeTruthy();
    });

    it("keeps a save when asked", async () => {
      await open(experimental);
      await changeFirstLevel(1000);
      await clickSave();
      await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
      await wait(20_000);
      expect(api.keepChanges).toHaveBeenCalledOnce();
      expect(api.undoLastWrite).not.toHaveBeenCalled();
    });

    it("reads the mouse again and says so when the save was undone before it was kept", async () => {
      api.keepChanges.mockResolvedValue(false);
      const saved = { ...state() };
      saved.profiles[0].settings.dpi_levels = [1000, 1600];
      api.saveProfile.mockResolvedValue(saved);
      await open(experimental);
      await changeFirstLevel(1000);
      await clickSave();
      expect(firstLevel().value).toBe("1000");
      await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
      await wait(0);
      expect(api.mouseState).toHaveBeenCalledTimes(2);
      expect(firstLevel().value).toBe("800");
      expect(screen.getByRole("alert").textContent).toMatch(/PeriHub had already started to undo it/);
    });

    it("says so when keeping the save fails, instead of staying silent", async () => {
      api.keepChanges.mockRejectedValue("the device did not respond in time");
      await open(experimental);
      await changeFirstLevel(1000);
      await clickSave();
      await fireEvent.click(screen.getByRole("button", { name: "Keep changes" }));
      await wait(0);
      expect(screen.getByText(/The save could not be kept: The device did not answer in time/)).toBeTruthy();
      expect(screen.getByText(/PeriHub puts the backup back/)).toBeTruthy();
    });
  });

  it("is read-only over Bluetooth on a memory format nobody saved to, and says to use the receiver", async () => {
    await open({
      ...info,
      product_id: 0x4085,
      model: "G604",
      verified: false,
      experimental: false,
      writable: false,
      bluetooth: 0xb024,
    });
    expect(screen.getByText("Read-only over Bluetooth.")).toBeTruthy();
    expect(screen.getByText(/connect it through its LIGHTSPEED receiver/)).toBeTruthy();
    expect(screen.queryByText(/Experimental: saving over Bluetooth/)).toBeNull();
    expect(screen.queryByText(/memory format PeriHub cannot write yet/)).toBeNull();
    expect(firstLevel().matches(":disabled")).toBe(true);
    expect((screen.getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("is read-only through a receiver, and says to use the cable", async () => {
    await open({ ...experimental, experimental: false, writable: false, receiver: true });
    expect(screen.getByText(/Read-only through the receiver/)).toBeTruthy();
    expect(firstLevel().matches(":disabled")).toBe(true);
  });

  it("stays read-only when PeriHub cannot write the format", async () => {
    await open({
      ...experimental,
      experimental: false,
      writable: false,
      writable_format: false,
      onboard: { ...onboard, profile_format: 4 },
    });
    expect(screen.getByText(/memory format PeriHub cannot write yet/)).toBeTruthy();
    expect(firstLevel().matches(":disabled")).toBe(true);
    expect((screen.getByRole("button", { name: "Save to mouse" }) as HTMLButtonElement).disabled).toBe(true);
  });
});

describe("another program in control of the mouse", () => {
  it("is said to give the mouse back only on a model tested as a whole", async () => {
    const page = await open({ ...info, host_mode: true });
    expect(screen.getByText(/PeriHub gives the mouse back its profiles within a few\s+seconds/)).toBeTruthy();
    page.unmount();

    // Another model with the G502 HERO's memory format: tested, but PeriHub leaves its mode alone.
    await open({ ...info, model: "G403", product_id: 0xc083, host_mode: true, switches_back: false });
    expect(screen.queryByText(/gives the mouse back/)).toBeNull();
    expect(screen.getByText(/PeriHub does not take the mouse back by itself/)).toBeTruthy();
  });

  it("is also said on a mouse with experimental saves", async () => {
    await open({ ...info, verified: false, experimental: true, switches_back: false, host_mode: true });
    expect(screen.getByText(/what you save may seem to do nothing/)).toBeTruthy();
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

describe("Backups", () => {
  const backups = [
    { id: "1794000200-profile1", created: 1794000200, label: "profile1" },
    { id: "1794000100-factory2", created: 1794000100, label: "factory2" },
  ];

  async function openBackups() {
    api.mouseBackups.mockResolvedValue(backups);
    await open();
    await fireEvent.click(screen.getByRole("button", { name: "Backups…" }));
    await wait(0);
  }

  it("lists the backups, newest first, with what they were taken before", async () => {
    await openBackups();
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("Backups of the G502 HERO");
    const items = screen.getAllByRole("listitem").map((li) => li.textContent);
    expect(items[0]).toContain("Before saving profile 1");
    expect(items[1]).toContain("Before resetting profile 2 to factory settings");
  });

  it("restores only after a second click, then shows the saved settings and what changed", async () => {
    await openBackups();
    await changeFirstLevel(1000);
    const restored = state();
    restored.profiles[0].settings.dpi_levels = [400, 1600];
    api.restoreMouseBackup.mockResolvedValue({ state: restored, profiles: [1], macros: false, directory: false });

    const [newest] = screen.getAllByRole("button", { name: "Restore" });
    await fireEvent.click(newest);
    expect(api.restoreMouseBackup).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("button", { name: "Restore this backup?" }));
    await wait(0);

    expect(api.restoreMouseBackup).toHaveBeenCalledWith("1794000200-profile1");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(firstLevel().value).toBe("400");
    expect(screen.getByText("Backup restored: profile 1 changed.")).toBeTruthy();
  });

  it("keeps the dialog open with the error when the restore fails", async () => {
    await openBackups();
    api.restoreMouseBackup.mockRejectedValue("this backup does not match the memory of this mouse");

    await fireEvent.click(screen.getAllByRole("button", { name: "Restore" })[0]);
    await fireEvent.click(screen.getByRole("button", { name: "Restore this backup?" }));
    await wait(0);

    expect(screen.getByRole("dialog").textContent).toContain("this backup does not match the memory of this mouse");
    expect(screen.getByRole("button", { name: "Backups…" })).toBeTruthy();
  });
});

describe("Lighting", () => {
  const RED = { mode: "fixed", color: "#ff0000" } as const;
  const BLUE = { mode: "fixed", color: "#0000ff" } as const;
  const ALL_EFFECTS = [0, 1, 10, 3];
  // The G502 HERO: zone 0 is the DPI indicator, zone 1 the G logo.
  const zones: LedZone[] = [
    { index: 0, location: 1, effects: ALL_EFFECTS, feature: 0x8070, slot: 0 },
    { index: 1, location: 2, effects: ALL_EFFECTS, feature: 0x8070, slot: 1 },
  ];

  async function openLighting(leds: ProfileSettings["leds"], ledZones = zones, product_id = info.product_id) {
    api.mouseState.mockImplementation(async () => {
      const s = state();
      for (const p of s.profiles) p.settings.leds = structuredClone(leds);
      return s;
    });
    render(Mouse, { props: { info: { ...info, product_id, led_zones: ledZones }, error: null, asleep: null, initialTab: "lighting" } });
    await wait(0);
  }

  const syncBox = () => screen.getByRole("checkbox", { name: /Same effect on all zones/ }) as HTMLInputElement;
  const cardOf = (title: string) => screen.getByRole("heading", { name: title }).closest(".card") as HTMLElement;
  const previews = () => api.previewLed.mock.calls.map(([zone, effect]) => [zone, effect.mode]);

  beforeEach(() => api.previewLed.mockResolvedValue(undefined));

  it("shows the lights without colour of a mouse with no coloured zone, read only (issue #159)", async () => {
    const sw_leds = [
      { index: 0, kind: 2, count: 3, modes: 0x03, mode: 0x02 },
      { index: 2, kind: 4, count: 1, modes: 0x80, mode: 0x80 },
    ];
    api.mouseState.mockImplementation(async () => state());
    render(Mouse, { props: { info: { ...info, led_zones: [], sw_leds }, error: null, asleep: null, initialTab: "lighting" } });
    await wait(0);
    expect(screen.getByRole("heading", { name: "Lights without colour" })).toBeTruthy();
    expect(screen.getByText(/DPI indicators/).closest("li")?.textContent).toContain("shows on, can show off, on");
    expect(screen.getByText(/Logo/).closest("li")?.textContent).toContain("shows breathing, can show breathing");
    expect(screen.queryByRole("checkbox", { name: /Same effect on all zones/ })).toBeNull();
    expect(api.previewLed).not.toHaveBeenCalled();
  });

  it("opens in sync when every zone shows the same effect, and out of sync otherwise", async () => {
    await openLighting([RED, RED]);
    expect(syncBox().checked).toBe(true);
    expect(screen.getByRole("heading", { name: "All zones" })).toBeTruthy();
    cleanup();

    await openLighting([RED, BLUE]);
    expect(syncBox().checked).toBe(false);
    expect(screen.getByRole("heading", { name: "DPI indicator" })).toBeTruthy();
    expect(screen.getByRole("heading", { name: "G logo" })).toBeTruthy();
  });

  it("out of sync, breathing on one zone leaves the other zone's color alone", async () => {
    await openLighting([RED, BLUE]);
    await fireEvent.click(within(cardOf("G logo")).getByRole("button", { name: "Breathing" }));
    await wait(PREVIEW_WAIT);
    expect(previews()).toEqual([[1, "breathing"]]);
    expect(within(cardOf("DPI indicator")).getByRole("button", { name: "Fixed" }).classList).toContain("active");
  });

  it("in sync, one change goes to every zone", async () => {
    await openLighting([RED, RED]);
    await fireEvent.click(within(cardOf("All zones")).getByRole("button", { name: "Color cycle" }));
    await wait(PREVIEW_WAIT);
    expect(previews()).toEqual([[0, "cycle"], [1, "cycle"]]);
  });

  it("turning sync on gives every zone the first zone's effect, restarted together", async () => {
    const green = { mode: "breathing", color: "#00ff00", period_ms: 3000, brightness: 80 } as const;
    await openLighting([green, BLUE]);
    await fireEvent.click(syncBox());
    await wait(PREVIEW_WAIT);
    expect(api.previewLed.mock.calls).toEqual([[0, green], [1, green]]);

    api.previewLed.mockClear();
    await fireEvent.click(syncBox());
    await wait(PREVIEW_WAIT);
    expect(api.previewLed).not.toHaveBeenCalled();
  });

  it("shows the 0x8071 zones of a G903 HERO, with what each profile slot holds, and changes nothing (issue #115)", async () => {
    const rgb = zones.map((z) => ({ ...z, effects: [0, 1, 3, 10], feature: 0x8071, slot: null }));
    await openLighting([RED, { mode: "cycle", period_ms: 5000, brightness: 50 }], rgb);
    const card = cardOf("Lighting zones the mouse reports");
    expect(within(card).getByText(/DPI indicator/).closest("li")?.textContent).toBe(
      "DPI indicator (location 1): Off, Fixed colour, Colour cycle, Breathing",
    );
    expect(within(card).getByText(/G logo/)).toBeTruthy();
    expect(within(card).getByText(/slot 1, fixed #ff0000; slot 2, colour cycle, 5.0 s, 50%/)).toBeTruthy();
    expect(screen.getByText("PeriHub cannot control the lighting of this mouse.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Breathing" })).toBeNull();
    expect(api.previewLed).not.toHaveBeenCalled();
  });

  // The G502 X PLUS in profile format 10: the mouse lists four effects, its profile holds three more.
  const plusZone: LedZone = { index: 0, location: 1, effects: [0, 1, 10, 3], feature: 0x8071, slot: 1, saved_effects: [4, 15, 16] };
  const buttonsOf = (card: HTMLElement) => within(card).getAllByRole("button").map((b) => b.textContent?.trim());

  it("offers every effect a G502 X PLUS profile holds, and saves the one picked (issue #490)", async () => {
    api.saveProfile.mockImplementation(async () => state());
    await openLighting([{ mode: "pulsar_point" }, { mode: "pulsar_point" }], [plusZone], 0xc095);
    const card = cardOf("Main lighting");
    expect(buttonsOf(card)).toEqual([
      "Off", "Fixed", "Breathing", "Color cycle", "Color wave", "Pulsar Point", "Neutron Null",
    ]);
    expect(within(card).getByRole("button", { name: "Pulsar Point" }).classList).toContain("active");
    expect(screen.queryByText(/previewed on the mouse/)).toBeNull();
    expect(screen.getByText(/once you press “Save to mouse”/)).toBeTruthy();

    await fireEvent.click(within(card).getByRole("button", { name: "Color wave" }));
    expect(within(card).queryAllByRole("slider")).toEqual([]);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(PREVIEW_WAIT);
    expect(api.saveProfile.mock.calls.at(-1)?.[1].leds[1]).toEqual({ mode: "wave" });
    expect(api.previewLed).not.toHaveBeenCalled();
  });

  it("starts breathing and the colour cycle of that light at the 5 seconds Logitech's tool saves", async () => {
    await openLighting([{ mode: "neutron_null" }, { mode: "neutron_null" }], [plusZone], 0xc095);
    const card = cardOf("Main lighting");
    for (const name of ["Breathing", "Color cycle"]) {
      await fireEvent.click(within(card).getByRole("button", { name }));
      expect(within(card).getByText("Cycle duration: 5.0 s")).toBeTruthy();
    }
  });

  it("offers no colour wave where a profile is not known to hold one, even if the mouse lists it", async () => {
    await openLighting([RED, RED], [{ ...zones[0], effects: [0, 1, 4] }]);
    expect(buttonsOf(cardOf("DPI indicator"))).toEqual(["Off", "Fixed"]);
    expect(screen.getByText(/previewed on the mouse/)).toBeTruthy();
    expect(screen.queryByText(/once you press “Save to mouse”/)).toBeNull();
  });

  it("lists a zone whose profile slot PeriHub does not know, next to the editors of the others", async () => {
    await openLighting([RED, BLUE], [zones[0], { index: 2, location: 3, effects: [0, 1], feature: 0x8071, slot: null }]);
    expect(within(cardOf("Lighting zones the mouse reports")).getByText(/Zone 3/)).toBeTruthy();
    expect(screen.queryByRole("heading", { name: "Zone 3" })).toBeNull();
    expect(screen.getByRole("heading", { name: "DPI indicator" })).toBeTruthy();
  });

  it("in sync, offers only the effects every zone can show", async () => {
    await openLighting([RED, RED], [zones[0], { index: 1, location: 2, effects: [0, 1, 3], feature: 0x8070, slot: 1 }]);
    const card = cardOf("All zones");
    expect(within(card).queryByRole("button", { name: "Breathing" })).toBeNull();
    expect(within(card).getByRole("button", { name: "Color cycle" })).toBeTruthy();
  });

  it("turning sync on skips an effect another program set", async () => {
    await openLighting([{ mode: "raw", bytes: [0x0b, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0] }, BLUE]);
    await fireEvent.click(syncBox());
    await wait(PREVIEW_WAIT);
    expect(api.previewLed.mock.calls).toEqual([[0, BLUE], [1, BLUE]]);
  });

  it("sends two quick changes on different zones, not only the last one", async () => {
    await openLighting([RED, BLUE]);
    await fireEvent.click(within(cardOf("DPI indicator")).getByRole("button", { name: "Off" }));
    await fireEvent.click(within(cardOf("G logo")).getByRole("button", { name: "Color cycle" }));
    await wait(PREVIEW_WAIT);
    expect(previews()).toEqual([[0, "off"], [1, "cycle"]]);
  });
});

describe("a read-only mouse without lights (G502 X)", () => {
  const readOnly = {
    ...info,
    verified: false,
    writable: false,
    writable_format: false,
    led_zones: [],
    onboard: { ...info.onboard, profile_format: 4, sector_size: 255, has_gshift: false },
  };
  const withGShift = () => {
    api.keyCatalog.mockResolvedValue({ targets: [] });
    api.softMacros.mockResolvedValue(null);
    api.mouseState.mockImplementation(async () => {
      const s = state();
      for (const p of s.profiles) {
        p.settings.buttons = [{ type: "mouse", button: 1 }, { type: "special", function: "g_shift" }];
        p.settings.gshift_buttons = [{ type: "mouse", button: 3 }, { type: "disabled" }];
      }
      return s;
    });
  };

  it("has no Lighting section, and still shows DPI when asked for Lighting", async () => {
    await open(readOnly);
    expect(screen.queryByRole("heading", { name: "Lighting" })).toBeNull();
    cleanup();
    render(Mouse, { props: { info: readOnly, error: null, asleep: null, initialTab: "lighting" } });
    await wait(0);
    expect(firstLevel()).toBeTruthy();
  });

  it("shows the Lighting section on a mouse with LED zones", async () => {
    await open({ ...readOnly, led_zones: [{ index: 0, location: 1, effects: [0, 1], feature: 0x8070, slot: 0 }] });
    await showSection("Lighting");
    expect(screen.getByRole("heading", { name: "Lighting" })).toBeTruthy();
  });

  it("lets you look at the G-Shift layer even though the controls are disabled", async () => {
    withGShift();
    await open(readOnly, "buttons");
    // The layer, not the function of the same name in the list.
    const gshift = screen.getAllByRole("button", { name: "G-Shift" }).find((b) => b.closest(".switches")) as HTMLButtonElement;
    expect(gshift.disabled).toBe(false);
    await fireEvent.click(gshift);
    expect(screen.getByText(/Functions used while you hold/)).toBeTruthy();
    expect(screen.queryByText(/No button has the G-Shift function/)).toBeNull();
    // The editors stay disabled.
    const editors = [screen.getByRole("searchbox"), ...screen.getAllByRole("button", { name: /^(Commands|Keys|Macros|System|Left click)$/ }).filter((b) => b.closest(".side"))];
    expect(editors.length).toBeGreaterThan(3);
    expect(editors.every((e) => e.matches(":disabled"))).toBe(true);
  });

  it("lets you set an in-app profile name without writing to the mouse", async () => {
    localStorage.clear();
    await open(readOnly, "memory");
    const input = screen.getByRole("textbox", { name: "Name for slot 1" });
    await fireEvent.input(input, { target: { value: "FPS" } });
    expect(profileName(logitechMouseKey(readOnly.product_id), 1)).toBe("FPS");
    expect(api.saveProfile).not.toHaveBeenCalled();
    setProfileName(logitechMouseKey(readOnly.product_id), 1, "");
  });

  it("keeps a slot from being turned on or off, and still opens it", async () => {
    await open({ ...info, writable: false }, "memory");
    expect(screen.getByRole("checkbox", { name: "Enabled: Slot 2" }).matches(":disabled")).toBe(true);
    expect(screen.getByRole("textbox", { name: "Name for slot 2" }).matches(":disabled")).toBe(false);
    await fireEvent.click(screen.getByRole("button", { name: "Edit… Slot 2" }));
    expect(api.setProfileEnabled).not.toHaveBeenCalled();
  });

  it("keeps a slot from being turned on or off in read-only mode", async () => {
    global.on = true;
    try {
      await open(info, "memory");
      expect(screen.getByRole("checkbox", { name: "Enabled: Slot 2" }).matches(":disabled")).toBe(true);
    } finally {
      global.on = false;
    }
  });
});

describe("DPI levels", () => {
  it("picks the default level by its value and saves it", async () => {
    await open({ ...info });
    const other = state().profiles[0].settings.default_dpi_index === 0 ? 1 : 0;
    await fireEvent.focus(screen.getByRole("slider", { name: `DPI ${other + 1}` }));
    await fireEvent.click(screen.getByRole("button", { name: "Default" }));
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledWith(1, expect.objectContaining({ default_dpi_index: Number(other) }));
  });
});

describe("Mouse polling rate when 0x8060 omits the profile's saved rate (issue #363)", () => {
  it("keeps the profile's 1000 Hz rate shown and selectable alongside the 125 Hz rate from 0x8060", async () => {
    await open({ ...info, product_id: 0x4074, model: "G305", receiver: true, report_rates_ms: [8] });
    const rate1000 = screen.getByRole("button", { name: "1000 Hz" });
    const rate125 = screen.getByRole("button", { name: "125 Hz" });
    expect(rate1000.classList.contains("active")).toBe(true);
    expect(rate125.classList.contains("active")).toBe(false);
    expect(screen.queryByRole("button", { name: "500 Hz" })).toBeNull();
    expect(screen.queryByRole("button", { name: "250 Hz" })).toBeNull();

    // Switching to 125 Hz and back to 1000 Hz stays possible, and saving preserves 1 ms.
    await fireEvent.click(rate125);
    expect(rate125.classList.contains("active")).toBe(true);
    await fireEvent.click(rate1000);
    expect(rate1000.classList.contains("active")).toBe(true);
    await changeFirstLevel(850);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledWith(1, expect.objectContaining({ report_rate_ms: 1, dpi_levels: [850, 1600] }));
  });
});

describe("DPI values that are not evenly spaced (0x2202, issue #490)", () => {
  it("takes the nearest value the mouse offers and shows the range", async () => {
    const list = [100, 101, 102, 1000, 1010, 1020, 43800, 44000];
    await open({ ...info, dpi: { min: 100, max: 44000, step: 0, list } });
    expect([screen.getByText("100"), screen.getByText("44000")]).toHaveLength(2);
    const level = screen.getAllByRole("spinbutton")[0] as HTMLInputElement;
    for (const [typed, taken] of [[1013, 1010], [50000, 44000], [1018, 1020], [20, 100]]) {
      await fireEvent.change(level, { target: { value: String(typed) } });
      expect(level.value).toBe(String(taken));
    }
  });
});

describe("Profile format 10 (issue #490)", () => {
  it("keeps the number of DPI levels and says that a rate is saved for both connections", async () => {
    await open({ ...info, onboard: { ...info.onboard, profile_format: 10, sector_size: 255 } });
    expect(screen.queryByRole("button", { name: "+ Add level" })).toBeNull();
    expect((screen.getByRole("button", { name: "Remove level" }) as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByTestId("levels-fixed")).toBeTruthy();
    expect(screen.getByTestId("polling-both")).toBeTruthy();
  });

  it("calls a model confirmed with its cable supported, and keeps the box and the undo", async () => {
    const plus = { ...info, product_id: 0xc095, model: "G502 X PLUS", verified: false, experimental: true, cable_confirmed: true };
    await open({ ...plus, onboard: { ...info.onboard, profile_format: 10, sector_size: 255 } });
    expect(screen.getByText("Confirmed with the USB cable.")).toBeTruthy();
    expect(screen.getByText(/all seven lighting effects/)).toBeTruthy();
    expect(screen.queryByText(/Nobody has reported on its buttons, macros or lighting/)).toBeNull();
    expect(screen.getByText(/Through its receiver saving is experimental/)).toBeTruthy();
    expect(screen.queryByText(/PeriHub only reads this format/)).toBeNull();
    expect(screen.queryByText("Experimental")).toBeNull();
    expect(screen.queryByText("Read-only")).toBeNull();
    // The profile list stays off, as on a format nobody has tested.
    await showSection("Memory");
    expect((screen.getByRole("checkbox", { name: "Enabled: Slot 1" }) as HTMLInputElement).disabled).toBe(true);
    await showSection("DPI");
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("over its USB cable with PeriHub and it worked");
    expect(dialog.textContent).toContain("single-sector macros and lighting");
    expect(dialog.textContent).toContain("Multi-sector macros, the profile list and other models");
    expect(dialog.textContent).not.toContain("never saved to");
    expect(dialog.textContent).not.toContain("over the radio");
    // Only the profile list stays off, on every connection.
    expect(dialog.textContent).toContain("What stays off: enabling or disabling profiles.");
    expect(dialog.textContent).not.toContain("saving through a LIGHTSPEED receiver");
    expect(api.saveProfile).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(within(dialog).getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Keep changes" })).toBeTruthy();
  });

  it("through the receiver of a model confirmed with its cable, saves as an experimental feature", async () => {
    const plus = { ...info, product_id: 0xc095, model: "G502 X PLUS", verified: false, experimental: true, cable_confirmed: true, receiver: true };
    await open({ ...plus, onboard: { ...info.onboard, profile_format: 10, sector_size: 255 } });
    expect(screen.getByText("Experimental: saving through the receiver.")).toBeTruthy();
    expect(screen.getByText("Experimental")).toBeTruthy();
    expect(screen.queryByText("Read-only")).toBeNull();
    expect(screen.queryByText("Confirmed with the USB cable.")).toBeNull();
    // As with the cable: the number of levels stays, one rate goes to both connections, the profile list stays off.
    expect(screen.getByTestId("levels-fixed")).toBeTruthy();
    expect(screen.getByTestId("polling-both")).toBeTruthy();
    expect((screen.getAllByRole("checkbox", { name: "Enabled" })[0] as HTMLInputElement).disabled).toBe(true);
    await changeFirstLevel(1000);
    await fireEvent.click(screen.getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain("no tester has confirmed a save to this model through a LIGHTSPEED receiver");
    expect(dialog.textContent).toContain("when the battery is below 15%");
    // The cable does not turn the profile list on in this format, so the box does not send anyone to it for that.
    expect(dialog.textContent).toContain(
      "What stays off: enabling or disabling profiles, and new macros longer than 253 bytes, which need the USB cable.",
    );
    expect(dialog.textContent).not.toContain("Use the USB cable");
    expect(api.saveProfile).not.toHaveBeenCalled();
    await fireEvent.click(screen.getByRole("checkbox", { name: /I have read this/ }));
    await fireEvent.click(within(dialog).getByRole("button", { name: "Save to mouse" }));
    await wait(0);
    expect(api.saveProfile).toHaveBeenCalledOnce();
    expect(screen.getByRole("button", { name: "Keep changes" })).toBeTruthy();
  });

  it("through the receiver of a model nobody has tried, is read-only and asks for the cable", async () => {
    const wireless = { ...info, product_id: 0xc098, model: "G502 X Wireless", verified: false, experimental: false, receiver: true, writable: false };
    await open({ ...wireless, onboard: { ...info.onboard, profile_format: 10, sector_size: 255 } });
    expect(screen.getByText("Read-only through the receiver.")).toBeTruthy();
    expect(screen.getByText(/Connect the G502 X Wireless with its USB cable/)).toBeTruthy();
    expect(screen.getByText("Read-only")).toBeTruthy();
  });

  it("leaves the other formats as they are", async () => {
    await open(info);
    expect(screen.getByRole("button", { name: "+ Add level" })).toBeTruthy();
    expect(screen.queryByTestId("levels-fixed")).toBeNull();
    expect(screen.queryByTestId("polling-both")).toBeNull();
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

  it("keeps the mouse on the profile shown with the lock, and lets it go", async () => {
    const rules = [{ lighting: null, name: "PEAK", app: "peak.exe", mouse_profile: 2 }];
    let profiles: object = { enabled: true, rules, other_mouse_profile: null };
    api.profiles.mockImplementation(async () => ({ ...support, profiles }));
    api.setProfiles.mockImplementation(async (p) => void (profiles = p));
    api.appIcons.mockResolvedValue({});
    render(Mouse, { props: { info, error: null, asleep: null } });
    await wait(0);
    const lock = () => screen.getByRole<HTMLButtonElement>("button", { name: "Keep it on" });
    const press = async () => { await fireEvent.click(lock()); await wait(0); };
    expect(lock().getAttribute("aria-pressed")).toBe("false");
    await press();
    expect(profiles).toEqual({ enabled: true, rules, other_mouse_profile: 1, pinned: null, pinned_slot: 1 });
    expect(lock().getAttribute("aria-pressed")).toBe("true");
    // Another profile: it says which one is kept, and the lock moves to it.
    await fireEvent.click((await list())[1]);
    await wait(0);
    expect(lock().title).toBe("The mouse stays on the profile of Desktop.");
    await press();
    expect(profiles).toMatchObject({ pinned: "peak.exe", pinned_slot: null });
    expect(lock().title).toBe("Stays on: PEAK");
    await press();
    expect(profiles).toMatchObject({ pinned: null, pinned_slot: null, other_mouse_profile: 1 });
    api.setProfiles.mockRejectedValue("no room left");
    await press();
    expect(lock().getAttribute("aria-pressed")).toBe("false");
    expect(screen.getByText(/no room left/)).toBeTruthy();
    cleanup();
    // The mouse is still on the profile of a game: which one is the desktop's is not known yet.
    profiles = { enabled: true, rules: [{ ...rules[0], mouse_profile: 1 }], other_mouse_profile: null };
    render(Mouse, { props: { info, error: null, asleep: null } });
    await wait(0);
    expect(lock().disabled).toBe(true);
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
