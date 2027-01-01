import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

// Every call the test does not set up stays pending, so the pages just wait.
const calls = vi.hoisted(() => ({}) as Record<string, ReturnType<typeof vi.fn>>);
const api = vi.hoisted(
  () => new Proxy({}, { get: (_, name: string) => calls[name] ?? (() => new Promise(() => {})) }),
);
const appVersion = vi.hoisted(() => ({ value: "0.8.0" }));
const releaseNotes = vi.hoisted(() => ({
  version: "0.8.0",
  date: "2026-11-12",
  summary: "A new look.",
  sections: [{ name: "Fixed", titles: ["Something fixed"] }],
}));
vi.mock("./lib/api", async (original) => ({ ...(await original<typeof import("./lib/api")>()), api }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => appVersion.value }));
vi.mock("virtual:perihub-release-notes", () => ({ default: releaseNotes }));
vi.mock("./components/NewYearLetter.svelte", async () => {
  const { onDestroy } = await import("svelte");
  return {
    default: (anchor: Comment, props: { onclose?: () => void }) => {
      const dialog = document.createElement("div");
      dialog.setAttribute("role", "dialog");
      dialog.setAttribute("aria-modal", "true");
      dialog.setAttribute("aria-label", "New Year Letter 2027");
      const close = document.createElement("button");
      close.textContent = "Close letter";
      close.addEventListener("click", () => props.onclose?.());
      dialog.append(close);
      anchor.parentNode?.insertBefore(dialog, anchor);
      onDestroy(() => dialog.remove());
    },
  };
});
// jsdom has no matchMedia, which svelte/motion reads when the keyboard page is imported.
vi.hoisted(() => {
  window.matchMedia ??= ((query: string) =>
    ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as unknown as MediaQueryList);
});

import type { DeviceStatus, ReportDevice } from "./lib/api";
import { deviceRequestUrl } from "./lib/testReport";
import App from "./App.svelte";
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
  vi.useFakeTimers();
  appVersion.value = "0.8.0";
  releaseNotes.version = "0.8.0";
  for (const name of Object.keys(calls)) delete calls[name];
  calls.devicesForReport = vi.fn(async () => [ite]);
  calls.appSettings = vi.fn(async () => ({ system: "linux x86_64", package_manager: null }));
  calls.githubSubmitReport = vi.fn(async () => ({ number: 1, url: "https://github.com/hex-dump/perihub/issues/1", commented: false }));
  location.hash = "";
});

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.useRealTimers();
});

describe("What's new", () => {
  it("opens once after a version change, and replaces the updated notice", async () => {
    localStorage.setItem("perihub.lastSeenVersion", "0.7.0");
    calls.status = vi.fn(async () => empty());
    calls.updateJustInstalled = vi.fn(async () => "0.8.0");
    render(App);
    await wait();
    expect(screen.getByRole("dialog", { name: "What's new in PeriHub 0.8.0" })).toBeTruthy();
    expect(screen.getByText("Something fixed")).toBeTruthy();
    expect(screen.queryByText("PeriHub was updated to 0.8.0.")).toBeNull();
    (screen.getByRole("button", { name: "Close" }) as HTMLButtonElement).click();
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByText("PeriHub was updated to 0.8.0.")).toBeNull();
    cleanup();
    render(App);
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("is not shown on a fresh install", async () => {
    calls.status = vi.fn(async () => empty());
    render(App);
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("closes with Esc", async () => {
    localStorage.setItem("perihub.lastSeenVersion", "0.7.0");
    calls.status = vi.fn(async () => empty());
    render(App);
    await wait();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("New Year 2027 letter", () => {
  const setVisibility = (hidden: boolean) => {
    Object.defineProperty(document, "hidden", { configurable: true, value: hidden });
    Object.defineProperty(document, "visibilityState", {
      configurable: true,
      value: hidden ? "hidden" : "visible",
    });
  };

  afterEach(() => {
    setVisibility(false);
  });

  it("replaces automatic What's New once on update to 0.21.0 during Jan 1–10 2027, hides updated banner, and never repeats", async () => {
    vi.setSystemTime(new Date(2027, 0, 1, 0, 30, 0));
    appVersion.value = "0.21.0";
    releaseNotes.version = "0.21.0";
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.status = vi.fn(async () => empty());
    calls.updateJustInstalled = vi.fn(async () => "0.21.0");

    render(App);
    await wait();

    expect(screen.getAllByRole("dialog")).toHaveLength(1);
    expect(screen.getByRole("dialog", { name: "New Year Letter 2027" })).toBeTruthy();
    expect(screen.queryByRole("dialog", { name: /What's new/ })).toBeNull();
    expect(screen.queryByText("PeriHub was updated to 0.21.0.")).toBeNull();

    (screen.getByRole("button", { name: "Close letter" }) as HTMLButtonElement).click();
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByText("PeriHub was updated to 0.21.0.")).toBeNull();

    // Downgrade to 0.20.0 then upgrade back to 0.21.0 must not repeat the letter
    cleanup();
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    render(App);
    await wait();
    expect(screen.queryByRole("dialog", { name: "New Year Letter 2027" })).toBeNull();
  });

  it("defers during hidden and unfocused startup until visible and focused, then cleans up listeners", async () => {
    vi.setSystemTime(new Date(2027, 0, 5, 10, 0, 0));
    appVersion.value = "0.21.0";
    releaseNotes.version = "0.21.0";
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.status = vi.fn(async () => empty());

    let focused = false;
    setVisibility(true);
    vi.spyOn(document, "hasFocus").mockImplementation(() => focused);
    const removeDocSpy = vi.spyOn(document, "removeEventListener");
    const removeWinSpy = vi.spyOn(window, "removeEventListener");

    render(App);
    await wait();

    // Hidden + unfocused: deferred, once flag not yet persisted
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(localStorage.getItem("perihub.newYearLetter2027Seen")).toBeNull();

    // Visible but still unfocused: still deferred
    setVisibility(false);
    document.dispatchEvent(new Event("visibilitychange"));
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();

    // Focused + visible: shown once and listeners removed
    focused = true;
    window.dispatchEvent(new Event("focus"));
    await wait();
    expect(screen.getByRole("dialog", { name: "New Year Letter 2027" })).toBeTruthy();
    expect(localStorage.getItem("perihub.newYearLetter2027Seen")).toBe("1");
    expect(removeDocSpy).toHaveBeenCalledWith("visibilitychange", expect.any(Function));
    expect(removeWinSpy).toHaveBeenCalledWith("focus", expect.any(Function));
  });

  it("defers while another blocking dialog is open and shows once it closes", async () => {
    vi.setSystemTime(new Date(2027, 0, 10, 23, 0, 0));
    appVersion.value = "0.21.0";
    releaseNotes.version = "0.21.0";
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.status = vi.fn(async () => empty());

    const blocker = document.createElement("div");
    blocker.setAttribute("role", "alertdialog");
    document.body.append(blocker);

    render(App);
    await wait();
    expect(screen.queryByRole("dialog", { name: "New Year Letter 2027" })).toBeNull();
    expect(localStorage.getItem("perihub.newYearLetter2027Seen")).toBeNull();

    blocker.remove();
    await wait();
    expect(screen.getByRole("dialog", { name: "New Year Letter 2027" })).toBeTruthy();
  });

  it("cleans up deferred listeners on unmount without persisting the once flag", async () => {
    vi.setSystemTime(new Date(2027, 0, 2, 12, 0, 0));
    appVersion.value = "0.21.0";
    releaseNotes.version = "0.21.0";
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.status = vi.fn(async () => empty());

    setVisibility(true);
    const removeDocSpy = vi.spyOn(document, "removeEventListener");
    const removeWinSpy = vi.spyOn(window, "removeEventListener");

    const { unmount } = render(App);
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();

    unmount();
    expect(removeDocSpy).toHaveBeenCalledWith("visibilitychange", expect.any(Function));
    expect(removeWinSpy).toHaveBeenCalledWith("focus", expect.any(Function));

    setVisibility(false);
    document.dispatchEvent(new Event("visibilitychange"));
    window.dispatchEvent(new Event("focus"));
    await wait();
    expect(localStorage.getItem("perihub.newYearLetter2027Seen")).toBeNull();
  });

  it("excludes Microsoft Store and fails closed when appSettings rejects or omits package_manager, falling back to What's New", async () => {
    vi.setSystemTime(new Date(2027, 0, 3, 12, 0, 0));
    appVersion.value = "0.21.0";
    releaseNotes.version = "0.21.0";
    calls.status = vi.fn(async () => empty());

    // Microsoft Store install -> fallback to What's New
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.appSettings = vi.fn(async () => ({ system: "windows x86_64", package_manager: "Microsoft Store" }));
    render(App);
    await wait();
    expect(screen.queryByRole("dialog", { name: "New Year Letter 2027" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "What's new in PeriHub 0.21.0" })).toBeTruthy();
    cleanup();

    // Failed appSettings -> fail closed -> fallback to What's New
    localStorage.clear();
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.appSettings = vi.fn(async () => {
      throw new Error("unavailable");
    });
    render(App);
    await wait();
    expect(screen.queryByRole("dialog", { name: "New Year Letter 2027" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "What's new in PeriHub 0.21.0" })).toBeTruthy();
    cleanup();

    // Missing package_manager -> fail closed -> fallback to What's New
    localStorage.clear();
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.appSettings = vi.fn(async () => ({ system: "windows x86_64" }));
    render(App);
    await wait();
    expect(screen.queryByRole("dialog", { name: "New Year Letter 2027" })).toBeNull();
    expect(screen.getByRole("dialog", { name: "What's new in PeriHub 0.21.0" })).toBeTruthy();
  });

  it("skips showing any dialog when storage errors occur", async () => {
    vi.setSystemTime(new Date(2027, 0, 4, 12, 0, 0));
    appVersion.value = "0.21.0";
    releaseNotes.version = "0.21.0";
    localStorage.setItem("perihub.lastSeenVersion", "0.20.0");
    calls.status = vi.fn(async () => empty());
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });

    render(App);
    await wait();
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("First screen", () => {
  it("hides what belongs to the kind of device that is off, and says so when nothing is left", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), uses: { mouse: true, keyboard: false } }));
    const first = render(App);
    await wait();
    expect(screen.queryByRole("button", { name: "Game lighting" })).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Tools" }));
    expect(screen.getByRole("button", { name: "Mouse tester" })).toBeTruthy();
    expect(screen.getByText("The keyboard is turned off in Settings.")).toBeTruthy();
    first.unmount();
    calls.status = vi.fn(async () => ({ ...empty(), uses: { mouse: false, keyboard: false } }));
    render(App);
    await wait();
    await fireEvent.click(screen.getByRole("button", { name: "Tools" }));
    expect(screen.queryByRole("button", { name: "Mouse tester" })).toBeNull();
    location.hash = "report";
    window.dispatchEvent(new HashChangeEvent("hashchange"));
    await wait();
    expect(screen.getByText("The mouse and the keyboard are turned off in Settings.")).toBeTruthy();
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

describe("Device request", () => {
  it("fills in the form with the name, USB id and collections, and nothing else", () => {
    const url = new URL(deviceRequestUrl(ite, "0.8.0", "Windows 11 x86_64"));
    expect(url.searchParams.get("template")).toBe("device_request.yml");
    expect(url.searchParams.get("model")).toBe("ITE Device");
    expect(url.searchParams.get("usb-id")).toBe("048d:5702");
    expect(url.searchParams.get("details")).toContain(
      [
        "PeriHub 0.8.0 on Windows 11 x86_64",
        "Device: ITE Device",
        "Kind: Other",
        "USB ID: 048d:5702 (USB)",
        "Release number (bcdDevice): 0x0100",
        "USB interfaces: 1",
        "HID collections:",
        "  interface 0, usage page ff89, usage 0010",
        "  interface 0, usage page ff89, usage 00cc",
        "Report descriptors (lengths in bytes, with the id byte):",
        "  interface 0: not read",
      ].join("\n"),
    );
    expect([...url.searchParams.keys()]).toEqual(["template", "title", "model", "usb-id", "details"]);
  });

  it("keeps a name that already starts with its maker", () => {
    const device = { ...ite, manufacturer: "Logitech", product: "Logitech G Pro" };
    expect(new URL(deviceRequestUrl(device, "0.8.0", "linux")).searchParams.get("model")).toBe("Logitech G Pro");
  });
});

describe("Test report prompt", () => {
  const mouse = (verified: boolean) =>
    ({ product_id: 0xc08d, model: "G403", name: "G403", verified, experimental: false, receiver: false, link: null,
      firmware: [], onboard: {}, led_zones: [], features: [], report_rates_ms: [], dpi: { list: [800], min: 0, max: 0, step: 0 },
      profile_list: "own" }) as unknown as DeviceStatus["mouse"];
  // The prompt sits above any page: open one that needs no mouse data.
  beforeEach(() => (location.hash = "#profiles"));
  const prompt = () => screen.queryByText(/isn't confirmed yet/);

  it("appears once for an unverified mouse, and not again after it is dismissed and the app restarts", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), mouse: mouse(false), scanned: true }));
    const first = render(App);
    await wait();
    expect(prompt()?.textContent).toContain("Your Logitech G403 isn't confirmed yet. Sending a test report takes a couple of minutes");
    (screen.getByRole("button", { name: "Dismiss" }) as HTMLButtonElement).click();
    await wait();
    expect(prompt()).toBeNull();
    first.unmount();
    render(App);
    await wait();
    expect(prompt()).toBeNull();
  });

  it("is not shown again after a restart even if it was never dismissed", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), mouse: mouse(false), scanned: true }));
    const first = render(App);
    await wait();
    expect(prompt()).not.toBeNull();
    first.unmount();
    render(App);
    await wait();
    expect(prompt()).toBeNull();
  });

  it("starts the Test my device wizard with that device, already read, and hides the notice", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), mouse: mouse(false), scanned: true }));
    render(App);
    await wait();
    (screen.getByRole("button", { name: "Send test report" }) as HTMLButtonElement).click();
    await wait();
    expect(location.hash).toBe("#wizard");
    expect(document.body.textContent).toContain("PeriHub only reads Logitech G403 here");
    expect(prompt()).toBeNull();
    expect(calls.githubSubmitReport).not.toHaveBeenCalled();
  });

  it("asks only for the one check still missing after a report, and not at all once nothing is missing", async () => {
    const writable = { ...mouse(false), experimental: true, writable: true, bluetooth: null } as DeviceStatus["mouse"];
    calls.status = vi.fn(async () => ({ ...empty(), mouse: writable, scanned: true }));
    const record = (kept: string) =>
      localStorage.setItem(
        "perihub.testHistory",
        JSON.stringify({
          "046d:c08d": { at: 1, answers: { name: "yes" }, checks: { write_roundtrip: "passed", restored: "passed", kept_after_replug: kept, undo_restored: "passed" }, texts: {} },
        }),
      );
    record("skipped");
    const first = render(App);
    await wait();
    expect(screen.getByRole("region", { name: /test report/i }).textContent).toContain(
      "One check left for Logitech G403: does a change stay after unplugging? Takes 20 seconds.",
    );
    expect(screen.getByRole("button", { name: "Do it now" })).toBeTruthy();
    first.unmount();
    localStorage.removeItem("perihub.confirmPrompted");
    record("passed");
    render(App);
    await wait();
    expect(screen.queryByText(/One check left/)).toBeNull();
    expect(prompt()).toBeNull();
  });

  it("does not appear for a verified mouse", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), mouse: mouse(true), scanned: true }));
    render(App);
    await wait();
    expect(prompt()).toBeNull();
  });

  it("does not appear before the first scan is over, nor use up the device", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), mouse: mouse(false), scanned: false }));
    render(App);
    await wait();
    expect(prompt()).toBeNull();
    expect(localStorage.getItem("perihub.confirmPrompted")).toBeNull();
  });

  it("opens the wizard from Tools without a device picked", async () => {
    calls.status = vi.fn(async () => ({ ...empty(), mouse: mouse(false), scanned: true }));
    render(App);
    await wait();
    await openTool("Test my device");
    const choices = screen.getAllByRole("radio");
    expect(choices.every((el) => el.getAttribute("aria-checked") === "false")).toBe(true);
    choices[0].focus();
    await fireEvent.keyDown(choices[0], { key: "ArrowDown" });
    expect(document.activeElement).toBe(choices[1]);
    expect(choices[1].getAttribute("aria-checked")).toBe("true");
  });
});

describe("Problems at start-up", () => {
  it("tells the user when the settings file could not be read, until it is closed", async () => {
    calls.status = vi.fn(async () => empty());
    calls.configProblem = vi.fn(async () => "PeriHub could not read its settings file. The old file was kept as /x/config.json.bad-1.");
    render(App);
    await wait();
    expect(screen.getByText(/The old file was kept as \/x\/config.json.bad-1/)).toBeTruthy();
    (screen.getByRole("button", { name: "Close" }) as HTMLButtonElement).click();
    await wait();
    expect(screen.queryByText(/The old file was kept/)).toBeNull();
  });

  it("says nothing about the settings when they were read", async () => {
    calls.status = vi.fn(async () => empty());
    calls.configProblem = vi.fn(async () => null);
    render(App);
    await wait();
    expect(document.querySelector(".config-problem")).toBeNull();
  });

  it("shows why read-only mode could not be turned off", async () => {
    calls.status = vi.fn(async () => empty());
    calls.readOnly = vi.fn(async () => true);
    calls.setReadOnly = vi.fn(async () => {
      throw "file error: disk full";
    });
    render(App);
    await wait();
    (screen.getByRole("button", { name: "Turn off" }) as HTMLButtonElement).click();
    await wait();
    expect(screen.getByText(/Could not turn read-only mode off: Could not access a local file/)).toBeTruthy();
  });
});

// Issue #40: a PRO K/DA on its USB cable (Windows), and Settings and Test my device that needed a reload.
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

  it("shows the Logitech brand once when a keyboard already reports it", async () => {
    const keyboard = { ...kda, name: "Logitech G610" };
    calls.status = vi.fn(async () => ({ ...empty(), receivers: [{ ...cable, unsupported: [keyboard] }] }));
    render(App);
    await wait();
    expect(screen.getByText("Logitech G610")).toBeTruthy();
    expect(screen.queryByText(/Logitech Logitech/)).toBeNull();
  });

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

describe("A save test that did not finish", () => {
  const test = { device: "Logitech G300", change: { family: "g300", profile: 1, level: 0 }, from: 500, to: 750, at: 1 };

  it.each(["otherUnit", "expired", "profile", "unconfirmed"])("requires a decision for %s", async (reason) => {
    calls.readOnly = vi.fn(async () => false);
    calls.status = vi.fn(async () => empty());
    calls.saveTestWindowOpen = vi.fn(async () => [{
      kind: "failed", test, error: { why: "device", message: "held" }, held: { reason, value: 750 },
    }]);
    calls.saveTestRestore = vi.fn(async () => ({ kind: "restored", test, value: 500, own: true }));
    calls.saveTestDrop = vi.fn(async () => {});
    render(App);
    await wait();
    expect(calls.saveTestRestore).not.toHaveBeenCalled();
    const restore = screen.queryByText("Restore 500 DPI");
    if (reason === "otherUnit") {
      expect(restore).toBeNull();
      await fireEvent.click(screen.getByText("Discard recovery note"));
      expect(calls.saveTestDrop).toHaveBeenCalledWith(test.change);
    } else {
      await fireEvent.click(restore!);
      await wait();
      expect(calls.saveTestRestore).toHaveBeenCalledExactlyOnceWith(test.change);
      expect(screen.getByText(/now reports its own DPI value of 500 DPI/)).toBeTruthy();
    }
  });

  it("hands the old notes to PeriHub, then says what PeriHub did while there was no window", async () => {
    localStorage.setItem("perihub.saveTestUnfinished", JSON.stringify([{ ...test, family: "g300" }]));
    calls.status = vi.fn(async () => empty());
    calls.saveTestImport = vi.fn(async () => {});
    calls.saveTestWindowOpen = vi.fn(async () => {
      // Asked for after the notes were handed over.
      expect(calls.saveTestImport).toHaveBeenCalled();
      return [{ kind: "restored", test, value: 500 }];
    });
    render(App);
    await wait();
    expect(calls.saveTestImport).toHaveBeenCalledWith([{ ...test, family: "g300" }]);
    expect(localStorage.getItem("perihub.saveTestUnfinished")).toBeNull();
    expect(screen.getByText("Logitech G300: a save test was interrupted. PeriHub put the DPI of level 1 of profile 1 back to 500 DPI.")).toBeTruthy();
  });

  it("shows what PeriHub does while the window is open", async () => {
    let tell = () => {};
    calls.status = vi.fn(async () => empty());
    calls.saveTestWindowOpen = vi.fn(async () => []);
    calls.onSaveTestResults = vi.fn(async (handler: () => void) => {
      tell = handler;
      return () => {};
    });
    calls.saveTestResults = vi.fn(async () => [{ kind: "readOnly", test }]);
    render(App);
    await wait();
    expect(calls.saveTestImport).toBeUndefined();
    expect(document.querySelector(".save-test-unfinished")).toBeNull();
    tell();
    await wait();
    const notice = document.querySelector(".save-test-unfinished.warn")?.textContent ?? "";
    expect(notice).toContain("Read-only mode is on: turn it off and PeriHub puts 500 DPI back.");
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
