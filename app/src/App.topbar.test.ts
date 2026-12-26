import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Every call the test does not set up stays pending, so the pages just wait.
const calls = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);
const api = vi.hoisted(
  () => new Proxy({}, { get: (_, name: string) => calls[name] ?? (() => new Promise(() => {})) }),
);
vi.mock("./lib/api", async (original) => ({ ...(await original<typeof import("./lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.8.0" }));
vi.mock("virtual:perihub-release-notes", () => ({
  default: {
    version: "0.8.0",
    date: "2026-11-12",
    summary: "A new look.",
    sections: [{ name: "Fixed", titles: ["Something fixed"] }],
  },
}));
// jsdom has no matchMedia, which svelte/motion reads when the keyboard page is imported.
vi.hoisted(() => {
  window.matchMedia ??= ((query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList);
});

import type { DeviceStatus, ReportDevice } from "./lib/api";
import { deviceRequestUrl } from "./lib/testReport";
import App from "./App.svelte";
import { setLayout } from "./lib/prefs.svelte";
import { updates } from "./lib/updates.svelte";

const empty = (): DeviceStatus => ({
  keyboard: null,
  mouse: null,
  keyboard_error: null,
  mouse_error: null,
  mouse_asleep: null,
  unsupported_keyboard: null,
  conflicts: [],
  corsair: [],
  g300: null,
  g300_error: null,
  corsair_error: null,
  peripherals: [],
  peripheral_error: null,
  qmk: [],
  receivers: [],
  logitech_programs: [],
  sandboxed: false,
  scanned: true,
});

const ite: ReportDevice = {
  vendor_id: 0x048d,
  product_id: 0x5702,
  manufacturer: "ITE Tech. Inc.",
  product: "ITE Device",
  bus: "USB",
  collections: [
    { interface: 0, usage_page: 0xff89, usage: 0x10 },
    { interface: 0, usage_page: 0xff89, usage: 0xcc },
  ],
  release: 0x0100,
  usb_interfaces: 1,
  descriptors: [{ interface: 0, hex: null, collections: null }],
  feature_reports: null,
};

const wait = (ms = 0) => vi.advanceTimersByTimeAsync(ms);
/** The first screen, with a card for each device. */
const main = () => screen.getByRole("main");
/** Opens a page from the Tools of the bar. */
const openTool = async (name: string) => {
  await fireEvent.click(screen.getByRole("button", { name: "Tools" }));
  await fireEvent.click(screen.getByRole("button", { name }));
  await wait();
};

beforeEach(() => {
  localStorage.clear();
  setLayout("topbar");
  vi.useFakeTimers();
  for (const name of Object.keys(calls)) delete calls[name];
  calls.devicesForReport = vi.fn(async () => [ite]);
  calls.appSettings = vi.fn(async () => ({ system: "linux x86_64" }));
  calls.openTestForm = vi.fn(async () => {});
  location.hash = "";
});

afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

describe("First screen", () => {
  it("hides what belongs to the kind of device that is off, and says so when nothing is left", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), uses: { mouse: true, keyboard: false } }));
    const first = render(App);
    await wait();
    expect(screen.queryByRole("button", { name: "Game lighting" })).toBeNull();
    expect(screen.getByText("The keyboard is turned off in Settings.")).toBeTruthy();
    first.unmount();
    calls.status = vi.fn(async () => ({ ...empty(), uses: { mouse: false, keyboard: false } }));
    render(App);
    await wait();
    expect(screen.getByText("The mouse and the keyboard are turned off in Settings.")).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Tools" }));
    expect(screen.queryByRole("button", { name: "Mouse tester" })).toBeNull();
  });

  it("says once that an update was installed, until the message is closed", async () => {
    calls.status = vi.fn(async () => empty());
    calls.updateJustInstalled = vi.fn(async () => "0.8.2");
    render(App);
    await wait();
    expect(screen.getByText("PeriHub was updated to 0.8.2.")).toBeTruthy();
    (screen.getByRole("button", { name: "Close" }) as HTMLButtonElement).click();
    await wait();
    expect(screen.queryByText("PeriHub was updated to 0.8.2.")).toBeNull();
  });

  it("tells about a new version on a copy that cannot update itself, with the file to download, until it is closed", async () => {
    calls.status = vi.fn(async () => empty());
    calls.updateAvailable = vi.fn(async () => ({ version: "0.13.0", notice: "deb" }));
    const openReleaseNotes = vi.fn(async () => {});
    calls.openReleaseNotes = openReleaseNotes;
    render(App);
    await wait();
    const notice = screen.getByRole("region", { name: "PeriHub 0.13.0 is available" });
    expect(notice.textContent).toContain("PeriHub_0.13.0_amd64.deb");
    expect(notice.textContent).toContain("udev rules");
    (screen.getByRole("button", { name: "Open the release page" }) as HTMLButtonElement).click();
    expect(openReleaseNotes).toHaveBeenCalledWith("0.13.0");
    // Closing it keeps it closed for this version.
    (notice.querySelector('button[aria-label="Close"]') as HTMLButtonElement).click();
    await wait();
    expect(screen.queryByRole("region", { name: "PeriHub 0.13.0 is available" })).toBeNull();
    expect(localStorage.getItem("perihub.updateNoticeDismissed")).toBe("0.13.0");
    updates.available = null;
    updates.dismissed = null;
  });

  it("shows no notice for an update a Windows copy installs itself", async () => {
    calls.status = vi.fn(async () => empty());
    calls.updateAvailable = vi.fn(async () => ({ version: "0.13.0", notice: null }));
    render(App);
    await wait();
    expect(screen.queryByRole("region", { name: /is available/ })).toBeNull();
    updates.available = null;
  });

  it("tells the tray which language the interface shows", async () => {
    calls.status = vi.fn(async () => empty());
    const setLanguage = vi.fn(async () => {});
    calls.setLanguage = setLanguage;
    render(App);
    await wait();
    expect(setLanguage).toHaveBeenCalledWith("en");
  });

  it("says nothing about updates after a normal start", async () => {
    calls.status = vi.fn(async () => empty());
    calls.updateJustInstalled = vi.fn(async () => null);
    render(App);
    await wait();
    expect(document.body.textContent).not.toContain("was updated to");
  });

  it("lists nothing until PeriHub has looked for devices", async () => {
    calls.status = vi.fn(() => new Promise(() => {}));
    render(App);
    await wait();
    expect(main().textContent).not.toContain("Send a report");
    expect(main().textContent).not.toContain("Apex 3 TKL");
  });

  // The backend answers get_status at once, with empty lists, before its first pass has looked at devices.
  it("offers no report for the empty status sent before the first scan, then lists the device", async () => {
    const early = { ...empty(), scanned: false };
    let send: (s: DeviceStatus) => void = () => {};
    calls.status = vi.fn(async () => early);
    calls.onStatus = vi.fn(async (handler: (s: DeviceStatus) => void) => {
      send = handler;
      return () => {};
    });
    render(App);
    await wait();
    expect(main().textContent).not.toContain("Send a report");
    expect(screen.queryByRole("heading", { name: "Send a report for your device" })).toBeNull();
    expect(document.body.textContent).not.toContain("found no mouse or keyboard");
    send({ ...empty(), mouse_asleep: "G502 X PLUS" });
    await wait();
    expect(main().textContent).toContain("G502 X PLUS");
    location.hash = "";
  });

  it("with no device, offers only the report, and opens it", async () => {
    calls.status = vi.fn(async () => empty());
    render(App);
    await wait();
    expect(main().textContent).toContain("Send a report");
    expect(main().textContent).not.toContain("Apex 3 TKL");
    expect(main().textContent).not.toContain("Logitech mouse");
    expect(screen.getByRole("heading", { name: "Send a report for your device" })).toBeTruthy();
    expect(await screen.findByText("ITE Device")).toBeTruthy();
  });

  it("hides headsets from Send a report even if returned by the backend", async () => {
    const headset: ReportDevice = {
      ...ite,
      vendor_id: 0x046d,
      product_id: 0x0aaa,
      manufacturer: "Logitech",
      product: "Logitech PRO X",
      collections: [{ interface: 3, usage_page: 0x0b, usage: 5 }],
    };
    calls.status = vi.fn(async () => empty());
    calls.devicesForReport = vi.fn(async () => [headset, ite]);
    render(App);
    await wait();
    expect(await screen.findByText("ITE Device")).toBeTruthy();
    expect(screen.queryByText("Logitech PRO X")).toBeNull();
  });

  it("with a device, lists it alone and opens it", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), mouse_asleep: "G502 X PLUS" }));
    render(App);
    await wait();
    expect(main().textContent).toContain("G502 X PLUS");
    expect(main().textContent).toContain("Asleep");
    expect(main().textContent).not.toContain("Apex 3 TKL");
    expect(main().textContent).not.toContain("Send a report");
    await fireEvent.click(screen.getByRole("button", { name: /G502 X PLUS/ }));
    expect(location.hash).toBe("#mouse");
    expect(screen.getByRole("heading", { name: "Logitech G502 X PLUS" })).toBeTruthy();
    expect(screen.getByRole("link", { name: "Devices" }).getAttribute("href")).toBe("#devices");
  });

  it("lists a device that is there but could not be opened, with why on its page", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), keyboard_error: "permission denied" }));
    render(App);
    await wait();
    expect(main().textContent).toContain("Apex 3 TKL");
    expect(main().textContent).toContain("Not opened");
  });

  it("shows each device's state with an icon and a word, never the connected look for experimental support", async () => {
    calls.status = vi.fn(async () => ({
      ...empty(),
      keyboard: { name: "SteelSeries Apex 3 TKL", firmware: "3.0.4" },
      mouse_asleep: "G502 X PLUS",
      corsair: [
        {
          product_id: 0x1b7a,
          model: "M65 RGB ULTRA",
          kind: "mouse" as const,
          receiver: null,
          leds: 3,
          firmware: null,
          mode: null,
          polling_hz: null,
          dpi: null,
          read_errors: [],
          lighting: null,
        },
      ],
    }));
    render(App);
    await wait();
    const states = [...main().querySelectorAll(".status")].map((s) => [s.getAttribute("data-kind"), s.textContent?.trim()]);
    expect(states).toEqual([
      ["ok", "Connected"],
      ["asleep", "Asleep"],
      ["experimental", "Experimental"],
    ]);
    for (const s of main().querySelectorAll(".status")) expect(s.querySelector("svg path")).toBeTruthy();
  });

  // Issue #4: a POWERPLAY receiver whose mouse never answered left only "No device found".
  const receiver = {
    product_id: 0xc53a,
    name: "LIGHTSPEED receiver",
    collections: ["interface 2, usage page ff00, usage 0001", "interface 2, usage page ff00, usage 0002"],
    bolt: false,
    unifying: false,
    direct: false,
    reachable: true,
    denied: false,
    slots: ["slot 1: no answer", "slot 2: no answer"],
    open_slots: [],
    unsupported: [],
  };

  it("lists a receiver nothing answered through, under the mouse", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), receivers: [receiver] }));
    render(App);
    await wait();
    expect(main().textContent).toContain("Logitech mouse");
    expect(main().textContent).not.toContain("Send a report");
  });

  it("does not add a mouse for a Unifying receiver Linux keeps closed", async () => {
    const unifying = { ...receiver, product_id: 0xc52b, name: "Unifying receiver", unifying: true, reachable: false, denied: true };
    calls.status = vi.fn(async () => ({ ...empty(), receivers: [unifying] }));
    render(App);
    await wait();
    expect(main().textContent).not.toContain("Logitech mouse");
    expect(main().textContent).toContain("Send a report");
  });

  it("does not add a mouse for a receiver whose devices have pages of their own", async () => {
    const device = {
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
    };
    const bolt = { ...receiver, product_id: 0xc548, name: "Logi Bolt receiver", bolt: true, unsupported: [device] };
    calls.status = vi.fn(async () => ({ ...empty(), receivers: [bolt] }));
    render(App);
    await wait();
    expect(main().textContent).toContain("Logitech MX Master 3S");
    expect(main().textContent).not.toContain("Logitech mouse");
  });
});

it("shows no menu of the browser, and does not reload", async () => {
  render(App);
  expect(await fireEvent.contextMenu(document.body)).toBe(false);
  expect(await fireEvent.keyDown(window, { key: "F5" })).toBe(false);
  expect(await fireEvent.keyDown(window, { key: "r", ctrlKey: true })).toBe(false);
  expect(await fireEvent.keyDown(window, { key: "r" })).toBe(true);
});

describe("Navigation", () => {
  const kda = {
    slot: 0xff,
    name: "PRO K/DA",
    kind: 0,
    protocol: "4.2",
    wireless_id: null,
    device_info: null,
    firmware: ["U1 13.04.0019"],
    features: [0x0001, 0x0003, 0x8070].map((id) => ({ id, kind: 0, version: 0 })),
    dpi: null,
    report_rates_ms: [1, 2, 4, 8],
    onboard: null,
    lighting: null,
    led_zones: [{ index: 0, location: 1, effects: [0, 1, 10, 3], feature: 0x8070, slot: null }],
    battery: null,
    battery_reply: null,
    read_only: true,
    read_errors: [],
  };
  const cable = {
    product_id: 0xc339,
    name: "USB cable",
    collections: ["interface 1, usage page ff43, usage 0602", "interface 1, usage page ff43, usage 0604"],
    bolt: false,
    unifying: false,
    direct: true,
    reachable: true,
    denied: false,
    slots: ["usage page ff43, usage 0602, index ff: HID++ 4.2"],
    open_slots: [0xff],
    unsupported: [kda],
  };
  const settings = {
    start_hidden: false,
    autostart: false,
    check_updates: false,
    battery: { enabled: true, low_percent: 15, full: false },
    updates_supported: false,
    package_manager: null,
    log_dir: "C:/logs",
    config_dir: "C:/config",
    system: "windows x86_64",
    no_tray_reason: null,
    build: null,
  };
  const heading = () => [...document.querySelectorAll("h1")].map((h) => h.textContent);
  const click = (name: RegExp) => (screen.getByRole("button", { name }) as HTMLButtonElement).click();

  it("opens Settings and Test my device from a keyboard on its USB cable, which the wizard lists", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), receivers: [cable] }));
    calls.appSettings = vi.fn(async () => settings);
    calls.logitechLive = vi.fn(async () => ({ battery: null, dpi: null, lighting: null, host: null }));
    render(App);
    await wait();
    click(/PRO K\/DA/);
    await wait();
    expect(heading()).toEqual(["Logitech PRO K/DA"]);
    click(/^Settings/);
    await wait();
    expect(heading()).toEqual(["Settings"]);
    await openTool("Test my device");
    expect(heading()).toEqual(["Test my device"]);
    expect(screen.getByRole("main").textContent).toContain("Logitech PRO K/DA");
    click(/^Devices$/);
    await wait();
    click(/PRO K\/DA/);
    await wait();
    expect(heading()).toEqual(["Logitech PRO K/DA"]);
  });

  // Issue #40 (Linux): the keyboard's HID++ node also carries typing, so PeriHub never opens it. It is listed, and says why:
  // not as a fault.
  it("lists a keyboard that PeriHub keeps closed on Linux, without saying it does not answer", async () => {
    const why = "its HID++ collection shares a device node with the keyboard's typing (Linux): PeriHub does not open it";
    const closed = { ...cable, reachable: false, open_slots: [], slots: [why], unsupported: [{ ...kda, protocol: "not read", read_errors: [why], features: [] }] };
    calls.status = vi.fn(async () => ({ ...empty(), receivers: [closed] }));
    calls.appSettings = vi.fn(async () => ({ ...settings, system: "linux x86_64" }));
    calls.logitechLive = vi.fn(async () => ({ battery: null, dpi: null, lighting: null, host: null }));
    render(App);
    await wait();
    const side = main().textContent ?? "";
    expect(side).toContain("Logitech PRO K/DA");
    expect(side).toContain("Not opened (typing)");
    expect(side).not.toContain("Not answering");
    click(/PRO K\/DA/);
    await wait();
    expect(screen.getByRole("main").textContent).toContain("PeriHub leaves it closed to protect what you type.");
    expect(screen.getByRole("main").textContent).not.toContain("not answering");
  });

  it("says a page hit an error, and the other pages still open", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), receivers: [cable] }));
    // Settings without its battery alerts throws while it is drawn.
    calls.appSettings = vi.fn(async () => ({ ...settings, battery: undefined }));
    calls.logInterfaceError = vi.fn(async () => {});
    render(App);
    await wait();
    click(/^Settings/);
    await wait();
    expect(screen.getByRole("alert").textContent).toContain("This page hit an error");
    expect(calls.logInterfaceError).toHaveBeenCalledWith(expect.stringContaining("page settings: TypeError"));
    await openTool("Mouse tester");
    expect(heading()).toEqual(["Mouse tester"]);
    expect(document.body.textContent).not.toContain("This page hit an error");
  });
});

describe("Leaving a page", () => {
  const button = { type: "mouse", button: 1 } as const;
  const g300 = {
    product_id: 0xc246, model: "G300", active_profile: 1, active_level: 0, active_raw: "", editable: true, pending_undo: false,
    profiles: [{
      number: 1, color: "#ffffff", report_rate_hz: 1000, dpi_levels: [500, 1000], default_level: 0, shift_dpi: null, shift_byte: 0, raw: "",
      buttons: Array.from({ length: 9 }, () => button),
    }],
  };
  const title = () => document.querySelector("h1")?.textContent;
  const press = async (name: string | RegExp) => {
    await fireEvent.click(screen.getByRole("button", { name }));
    await wait();
  };
  // The browser reports a step back through the same event.
  const goTo = async (hash: string) => {
    history.replaceState(null, "", hash);
    window.dispatchEvent(new HashChangeEvent("hashchange"));
    await wait();
  };
  async function edit() {
    calls.status = vi.fn(async () => ({ ...empty(), g300 }));
    render(App);
    await wait();
    await press(/Logitech G300/);
    await press("Edit");
    await fireEvent.change(document.querySelector(".editor select")!, { target: { value: "#ff0000" } });
    await wait();
  }

  it("asks before unsaved changes are lost, and keeps them when the user stays", async () => {
    await edit();
    await openTool("Mouse tester");
    expect(title()).toBe("Logitech G300");
    await press("Keep editing");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect((document.querySelector(".editor select") as HTMLSelectElement).value).toBe("#ff0000");
    await openTool("Mouse tester");
    await press("Discard");
    expect(title()).toBe("Mouse tester");
    // Nothing is unsaved on the next page.
    await press(/App profiles/);
    expect(title()).toBe("App profiles");
  });

  it("makes each page a step of the history", async () => {
    calls.status = vi.fn(async () => empty());
    const before = history.length;
    render(App);
    await wait();
    await openTool("Mouse tester");
    await openTool("Mouse tester");
    await press(/^Settings/);
    expect(history.length).toBe(before + 2);
    await goTo("#tester");
    expect(title()).toBe("Mouse tester");
  });

  it("does not let Back lose changes, nor close the question that counts down to an undo", async () => {
    await edit();
    await goTo("#tester");
    expect(title()).toBe("Logitech G300");
    await press("Keep editing");
    const keep = document.createElement("div");
    keep.setAttribute("role", "alertdialog");
    document.body.append(keep);
    await goTo("#tester");
    expect(title()).toBe("Logitech G300");
    expect(screen.queryByText("Keep editing")).toBeNull();
    keep.remove();
  });
});
