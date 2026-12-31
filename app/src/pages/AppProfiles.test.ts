import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  profiles: vi.fn(),
  setProfiles: vi.fn(),
  setupFocus: vi.fn(),
  installedApps: vi.fn(),
  chooseApp: vi.fn(),
  chooseFolder: vi.fn(),
  appsSeen: vi.fn(),
  appIcons: vi.fn(),
  mouseState: vi.fn(),
  setProfileEnabled: vi.fn(),
  openApps: vi.fn(),
  setAppIcon: vi.fn(),
  onFocus: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({
  ...(await original<typeof import("../lib/api")>()),
  api,
}));

vi.mock("../lib/iconPicture", () => ({ iconPicture: async () => "UE5H" }));

import type { DeviceStatus, FocusSupport, ProfilesInfo } from "../lib/api";
import { logitechMouseKey, setProfileName } from "../lib/profileNames.svelte";
import { reloadAppList } from "../lib/appList.svelte";
import AppProfiles from "./AppProfiles.svelte";

const status = { keyboard: null, mouse: null } as unknown as DeviceStatus;

function info(support: FocusSupport): ProfilesInfo {
  return { support, focused: null, recent: [], profiles: { enabled: false, rules: [] }, presets: [] };
}

const setup: FocusSupport = {
  kind: "setup",
  desktop: "GNOME",
  reason: "On GNOME, PeriHub needs its small GNOME Shell extension.",
  action: "Enable GNOME integration",
};

const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
  vi.clearAllMocks();
  localStorage.clear();
  reloadAppList();
  api.onFocus.mockResolvedValue(() => {});
  api.setProfiles.mockResolvedValue(undefined);
  api.appIcons.mockResolvedValue({});
  api.installedApps.mockResolvedValue([]);
  api.appsSeen.mockResolvedValue([]);
  api.mouseState.mockResolvedValue({ active_profile: 1, profiles: [1, 2, 3].map((number) => ({ number, enabled: true })) });
  api.openApps.mockResolvedValue([]);
});

afterEach(cleanup);

describe("App profiles", () => {
  it("offers one button when a setup step is needed, then shows the rules", async () => {
    api.profiles.mockResolvedValueOnce(info(setup)).mockResolvedValueOnce(info({ kind: "supported", desktop: "GNOME" }));
    api.setupFocus.mockResolvedValue("GNOME integration is on.");
    render(AppProfiles, { status });
    await flush();
    expect(screen.getByText(setup.reason)).toBeTruthy();
    expect(screen.queryByText("With a profile")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Enable GNOME integration" }));
    await flush();
    expect(api.setupFocus).toHaveBeenCalledTimes(1);
    expect(screen.getByText("GNOME integration is on.")).toBeTruthy();
    expect(screen.getByText("With a profile")).toBeTruthy();
  });

  it("says plainly when a sign-in is still needed", async () => {
    const signIn = "Almost done: log out and back in.";
    api.profiles
      .mockResolvedValueOnce(info(setup))
      .mockResolvedValueOnce(info({ kind: "unsupported", reason: "Log out and back in to finish." }));
    api.setupFocus.mockResolvedValue(signIn);
    render(AppProfiles, { status });
    await flush();
    await fireEvent.click(screen.getByRole("button", { name: "Enable GNOME integration" }));
    await flush();
    expect(screen.getByText(signIn)).toBeTruthy();
    expect(screen.queryByText("Log out and back in to finish.")).toBeNull();
    expect(screen.queryByRole("button", { name: "Enable GNOME integration" })).toBeNull();
  });

  it("shows the error when the setup fails", async () => {
    api.profiles.mockResolvedValue(info(setup));
    api.setupFocus.mockRejectedValue("GNOME Shell could not be reached.");
    render(AppProfiles, { status });
    await flush();
    await fireEvent.click(screen.getByRole("button", { name: "Enable GNOME integration" }));
    await flush();
    expect(screen.getByText("GNOME Shell could not be reached.")).toBeTruthy();
  });

  it("in the Flatpak, shows the command to run on the host instead of the button", async () => {
    const command =
      "gnome-extensions install --force ~/.var/app/io.github.hex_dump.perihub/perihub-focus@hex-dump.github.io.shell-extension.zip && gnome-extensions enable perihub-focus@hex-dump.github.io";
    const reason = "The Flatpak cannot install it by itself: run this command in a terminal, then log out and back in.";
    api.profiles.mockResolvedValue(info({ kind: "host_command", desktop: "GNOME", reason, command }));
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", { value: { writeText }, configurable: true });
    render(AppProfiles, { status });
    await flush();
    expect(screen.getByText(reason)).toBeTruthy();
    expect(screen.getByText(command)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Enable GNOME integration" })).toBeNull();
    expect(screen.queryByText("With a profile")).toBeNull();
    await fireEvent.click(screen.getByRole("button", { name: "Copy command" }));
    await flush();
    expect(writeText).toHaveBeenCalledWith(command);
    expect(screen.getByRole("button", { name: "Copied" })).toBeTruthy();
    expect(api.setupFocus).not.toHaveBeenCalled();
  });

  it("says how to copy by hand when the clipboard refuses", async () => {
    api.profiles.mockResolvedValue(info({ kind: "host_command", desktop: "GNOME", reason: "Run this.", command: "gnome-extensions install x" }));
    Object.defineProperty(navigator, "clipboard", { value: { writeText: vi.fn().mockRejectedValue(new Error("denied")) }, configurable: true });
    render(AppProfiles, { status });
    await flush();
    await fireEvent.click(screen.getByRole("button", { name: "Copy command" }));
    await flush();
    expect(screen.getByText("The command could not be copied: select it and copy it by hand.")).toBeTruthy();
  });

  const windows = (over: Partial<ProfilesInfo> = {}) => ({ ...info({ kind: "supported", desktop: "Windows" }), ...over });
  const game = { launcher: "", certain: true, note: null, kind: "game", exe: null, folder: null };
  const rivals = { ...game, name: "Marvel Rivals", launcher: "Steam", app: "Marvel.exe", exe: "C:\\R\\Marvel.exe", folder: "C:\\R" };
  const word = { ...game, name: "Word", app: "WINWORD.EXE", kind: "office" };
  const mouse = { model: "G502", verified: true, bluetooth: null, product_id: 0xc098, onboard: { profile_count: 3 } } as unknown as DeviceStatus["mouse"];
  const button = (name: RegExp | string) => screen.getByRole("button", { name });
  const open = (name: RegExp | string) => fireEvent.click(button(name));
  /** Chooses in the dialog. */

  it("lists what is installed by kind and gives a profile in one step, saved once even on leaving", async () => {
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockResolvedValue([word, rivals, { ...word, name: "PeriHub", app: "perihub.exe" }]);
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    expect(screen.queryByText("PeriHub")).toBeNull();
    expect(screen.queryByText("Word")).toBeNull();
    await open(/^Office 1/);
    expect(screen.queryByText("Marvel Rivals")).toBeNull();
    // A search looks in every category.
    await fireEvent.input(screen.getByLabelText("Search apps and games"), { target: { value: "marvel" } });
    expect(screen.queryByText("Word")).toBeNull();
    await open("Marvel Rivals");
    // The desktop is on slot 1.
    await open("Set up the profile");
    await flush();
    expect(button("Remove profile: Marvel Rivals")).toBeTruthy();
    expect(button(/Marvel Rivals Own profile/)).toBeTruthy();
    page.unmount();
    const rule = { app: "Marvel.exe", name: "Marvel Rivals", kind: "game", path: rivals.exe, folder: rivals.folder, lighting: null, mouse_profile: 2 };
    expect(api.setProfiles).toHaveBeenCalledExactlyOnceWith({ enabled: false, rules: [rule] });
    await new Promise((r) => setTimeout(r, 450));
    expect(api.setProfiles).toHaveBeenCalledOnce();

    // Nothing changed: nothing to save.
    render(AppProfiles, { status }).unmount();
    expect(api.setProfiles).toHaveBeenCalledOnce();
  });

  it("keeps what the user takes off the list and moves to another category", async () => {
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockResolvedValue([rivals, word]);
    const first = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open(/^Office 1/);
    await open("Word");
    await fireEvent.change(screen.getByRole("combobox", { name: "Category" }), { target: { value: "other" } });
    await fireEvent.input(screen.getByLabelText("Name"), { target: { value: "My Word" } });
    await open("Done");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByRole("button", { name: /^Office 1/ })).toBeNull();
    await open(/^Other 1/);
    await open("Take My Word off the list");
    expect(screen.queryByText("My Word")).toBeNull();
    first.unmount();

    // The same after a restart, and it can all be brought back.
    reloadAppList();
    render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open(/^Taken off the list 1/);
    await open("Show again: My Word");
    await open(/^Other 1/);
    expect(screen.getByText("My Word")).toBeTruthy();
    expect(api.setProfiles).not.toHaveBeenCalled();
  });

  it("adds a chosen program to the list, and changes the program of one without a profile", async () => {
    const tool = { ...game, name: "tool", app: "tool.exe", kind: "other", exe: "D:\\tool.exe" };
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockImplementation(async (paths: string[]) => (paths.includes(tool.exe) ? [tool, word] : [word]));
    api.chooseApp.mockResolvedValueOnce(tool).mockResolvedValueOnce({ ...tool, app: "new.exe", exe: "E:\\new.exe" });
    const first = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open("Add an app");
    await open("Choose the program…");
    await flush();
    expect(screen.getByTitle("D:\\tool.exe").textContent).toBe("tool.exe");
    await open("Change…");
    await flush();
    await open("Choose the program…");
    await flush();
    expect(screen.getByTitle("E:\\new.exe").textContent).toBe("new.exe");
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(api.setProfiles).not.toHaveBeenCalled();
    first.unmount();

    // Both are remembered, and a profile is for the new program.
    reloadAppList();
    const again = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open(/^Other 1/);
    await open("tool");
    await open("Set up the profile");
    await flush();
    again.unmount();
    expect(api.setProfiles.mock.calls.at(-1)![0].rules[0]).toMatchObject({ app: "new.exe", name: "tool", path: "E:\\new.exe", mouse_profile: 2 });
  });

  it("goes to the page of the mouse with the profile saved first", async () => {
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockResolvedValue([word]);
    const onslot = vi.fn(() => expect(api.setProfiles.mock.calls.at(-1)![0].rules[0].mouse_profile).toBe(2));
    const page = render(AppProfiles, { status: { ...status, mouse }, onslot });
    await flush();
    await open("Word");
    api.setProfiles.mockRejectedValueOnce("disk full");
    await open("Set up the profile");
    await flush();
    expect(onslot).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog").textContent).toContain("disk full");
    await open("Set up the profile");
    await flush();
    expect(onslot).toHaveBeenCalledWith(2, "WINWORD.EXE");
    page.unmount();
    expect(api.setProfiles).toHaveBeenCalledTimes(2);
  });

  const own = (app: string, n: number | null) => ({ app, lighting: null, mouse_profile: n });
  const lastSaved = () => JSON.parse(JSON.stringify(api.setProfiles.mock.calls.at(-1)![0]));

  it("asks which app gives its profile when the mouse has none left", async () => {
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: true, rules: [own("a.exe", 2), own("b.exe", 3), own("c.exe", 3)] } }));
    api.installedApps.mockResolvedValue([word]);
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open("Word");
    await open("Set up the profile");
    const ask = () => screen.queryByRole("group", { name: /^Every profile of the mouse is in use/ });
    await flush();
    expect(ask()).toBeTruthy();
    await fireEvent.click([...ask()!.querySelectorAll("button")].find((b) => b.textContent!.includes("b.exe"))!);
    await flush();
    expect(screen.queryByRole("dialog")).toBeNull();
    page.unmount();
    expect(lastSaved().rules.map((r: { app: string; mouse_profile: number }) => [r.app, r.mouse_profile])).toEqual([
      ["a.exe", 2], ["b.exe", null], ["c.exe", null], ["WINWORD.EXE", 3],
    ]);
  });

  describe("chosen from the page of the mouse", () => {
    const start = async (rules: unknown[], onslot = vi.fn()) => {
      api.profiles.mockResolvedValue(windows({ profiles: { enabled: true, rules } as ProfilesInfo["profiles"] }));
      api.installedApps.mockResolvedValue([rivals, word]);
      render(AppProfiles, { status: { ...status, mouse }, onslot, choosing: true });
      await flush();
      return onslot;
    };
    const choose = async (name: RegExp | string) => { await open(name); await flush(); await flush(); };

    it("gives the app a new profile, saves it and goes there in one click", async () => {
      const onslot = await start([own("a.exe", 2)]);
      expect(document.activeElement).toBe(screen.getByLabelText("Search apps and games"));
      expect(screen.getByRole("link", { name: "G502" }).getAttribute("href")).toBe("#mouse");
      await choose("Marvel Rivals");
      expect(screen.queryByRole("dialog")).toBeNull();
      expect(lastSaved().rules).toMatchObject([{ app: "a.exe", mouse_profile: 2 }, { app: "Marvel.exe", mouse_profile: 3 }]);
      expect(onslot).toHaveBeenCalledExactlyOnceWith(3, "Marvel.exe");
    });

    it("goes to the profile an app already has", async () => {
      const onslot = await start([{ ...own("Marvel.exe", 2), kind: "game" }]);
      expect(button(/^Games 1/)).toBeTruthy();
      await choose("Marvel Rivals With a profile");
      expect(onslot).toHaveBeenCalledExactlyOnceWith(2, "Marvel.exe");
      expect(lastSaved().rules).toHaveLength(1);
    });

    it("asks only when no profile is left", async () => {
      const onslot = await start([own("a.exe", 2), own("b.exe", 3)]);
      await choose("Marvel Rivals");
      expect(onslot).not.toHaveBeenCalled();
      const ask = screen.getByRole("group", { name: /^Every profile of the mouse is in use/ });
      await fireEvent.click([...ask.querySelectorAll("button")][0]);
      await flush();
      expect(onslot).toHaveBeenCalledExactlyOnceWith(2, "Marvel.exe");
      expect(lastSaved().rules).toMatchObject([{ app: "a.exe", mouse_profile: null }, { app: "b.exe", mouse_profile: 3 }, { app: "Marvel.exe", mouse_profile: 2 }]);
    });

    it("asks to turn on the only one left when it is off", async () => {
      const off = (enabled: boolean) => ({ active_profile: 1, profiles: [1, 2, 3].map((number) => ({ number, enabled: number < 3 || enabled })) });
      api.mouseState.mockResolvedValue(off(false));
      api.setProfileEnabled.mockResolvedValue(off(true));
      const onslot = await start([own("a.exe", 2)]);
      await choose("Marvel Rivals");
      expect(onslot).not.toHaveBeenCalled();
      expect(screen.getByRole("dialog").textContent).toContain("This profile is disabled on the mouse.");
      await choose("Turn on");
      expect(api.setProfileEnabled).toHaveBeenCalledWith(3, true);
      expect(onslot).toHaveBeenCalledExactlyOnceWith(3, "Marvel.exe");
    });
  });

  it("goes from the tile of an app straight to its profile", async () => {
    const onslot = vi.fn();
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: true, rules: [own("a.exe", 2), { ...own("b.exe", 2), mouse_profile: null }] } as ProfilesInfo["profiles"] }));
    render(AppProfiles, { status: { ...status, mouse }, onslot });
    await flush();
    expect(screen.getAllByRole("button", { name: /^Set up the profile/ })).toHaveLength(1);
    await open("Set up the profile: a.exe");
    await flush();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(onslot).toHaveBeenCalledExactlyOnceWith(2, "a.exe");
  });

  it("uses one profile in several apps", async () => {
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: true, rules: [own("a.exe", 2), own("b.exe", 3)] } }));
    api.installedApps.mockResolvedValue([word, rivals]);
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open(/^b\.exe/);
    const add = screen.getByRole("combobox", { name: "Also use it in" }) as HTMLSelectElement;
    const id = (name: string) => [...add.options].find((o) => o.text === name)!.value;
    await fireEvent.change(add, { target: { value: id("Word") } });
    await fireEvent.change(add, { target: { value: id("Marvel Rivals") } });
    await open("Remove Word");
    expect(screen.getByRole("dialog", { name: "Edit b.exe" })).toBeTruthy();
    page.unmount();
    expect(lastSaved().rules.map((r: { app: string; mouse_profile: number }) => [r.app, r.mouse_profile])).toEqual([["a.exe", 2], ["b.exe", 3], ["Marvel.exe", 3]]);
  });

  it("keeps a profile on, follows its program and lets go with it", async () => {
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: false, rules: [own("a.exe", 2)] } }));
    api.openApps.mockResolvedValue([{ ...rivals, name: "PeriHub", app: "perihub.exe", exe: "C:\\perihub.exe" }, rivals]);
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open(/^a\.exe/);
    const off = () => screen.queryByText("Automatic switching is off: this profile will not be used.");
    expect(off()).toBeTruthy();
    await fireEvent.click(screen.getByRole("checkbox", { name: "Keep it on" }));
    expect(off()).toBeNull();
    expect(button(/^a\.exe Stays on/)).toBeTruthy();
    await open("Change…");
    await flush();
    const running = screen.getByRole("group", { name: "Open now" });
    expect([...running.querySelectorAll("button")].map((b) => b.title)).toEqual([rivals.exe]);
    await fireEvent.click(screen.getByTitle(rivals.exe));
    await new Promise((r) => setTimeout(r, 450));
    expect(lastSaved()).toMatchObject({ pinned: "Marvel.exe", rules: [{ app: "Marvel.exe", path: rivals.exe, mouse_profile: 2 }] });
    await open("Remove profile");
    const choices = () => [...screen.getByRole("alertdialog").querySelectorAll("button")].map((b) => b.textContent);
    expect(choices()).toEqual(["Cancel", "Remove"]);
    await open("Remove");
    // The buttons trade places, and nothing is removed yet.
    expect(choices()).toEqual(["Yes, remove", "Cancel"]);
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("alertdialog")).toBeNull();
    await open("Remove profile");
    await open("Remove");
    await open("Yes, remove");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    page.unmount();
    expect(lastSaved()).toMatchObject({ pinned: null, rules: [] });
  });

  it("says that the desktop's profile stays on, and lets it go", async () => {
    api.installedApps.mockResolvedValue([]);
    api.mouseState.mockResolvedValue({ active_profile: 1, profiles: [{ number: 1, enabled: true }, { number: 2, enabled: true }] });
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: true, rules: [own("A.exe", 2)], other_mouse_profile: 1, pinned_slot: 1 } }));
    render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    expect(button(/^Desktop Stays on/)).toBeTruthy();
    await open(/^A\.exe/);
    expect(screen.getByText("The mouse stays on the profile of Desktop.")).toBeTruthy();
    await open("Let go");
    await new Promise((r) => setTimeout(r, 450));
    expect(lastSaved()).toMatchObject({ pinned: null, pinned_slot: null, other_mouse_profile: 1 });
  });

  it("says when the profile was used and turns on what keeps it from working", async () => {
    api.mouseState.mockResolvedValue({ active_profile: 1, profiles: [{ number: 1, enabled: true }, { number: 2, enabled: false }] });
    api.setProfileEnabled.mockResolvedValue({ active_profile: 1, profiles: [{ number: 1, enabled: true }, { number: 2, enabled: true }] });
    const rules = [own("A.exe", 2)];
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: false, rules } }));
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open(/^A\.exe/);
    expect(screen.getByText("Not used since you opened PeriHub")).toBeTruthy();
    expect(screen.getByText("This profile is disabled on the mouse.")).toBeTruthy();
    await open("Turn on");
    await flush();
    expect(api.setProfileEnabled).toHaveBeenCalledWith(2, true);
    await open("Turn on");
    expect(screen.queryByRole("button", { name: "Turn on" })).toBeNull();
    api.profiles.mockResolvedValue(windows({ activated: { "a.exe": new Date(2026, 0, 1, 14, 20).getTime() } }));
    api.onFocus.mock.calls[0][0]("perihub.exe");
    await flush();
    expect(screen.getByText(/^Last used at (14:20|02:20)/)).toBeTruthy();
    page.unmount();
    expect(lastSaved()).toEqual({ enabled: true, rules });
  });

  it("changes the icon of an app and brings the original back", async () => {
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockResolvedValue([rivals]);
    const { container } = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open("Marvel Rivals");
    await fireEvent.input(screen.getByLabelText("Name"), { target: { value: "Mine" } });
    expect(screen.queryByRole("button", { name: "Back to the original" })).toBeNull();
    api.appIcons.mockResolvedValueOnce({ "Marvel.exe": "data:image/x-icon;base64,NEW" });
    const file = new File(["x"], "a.png", { type: "image/png" });
    await fireEvent.change(screen.getByLabelText(/^Change icon/), { target: { files: [file] } });
    await flush();
    await flush();
    expect(api.setAppIcon).toHaveBeenCalledWith("Marvel.exe", "UE5H");
    expect(container.querySelectorAll('img[src$="NEW"]')).toHaveLength(2);
    await open("Back to the original");
    await flush();
    expect(api.setAppIcon).toHaveBeenLastCalledWith("Marvel.exe", null);
    expect(screen.queryByRole("button", { name: "Back to the original" })).toBeNull();
    expect(api.setProfiles).not.toHaveBeenCalled();
  });

  it("offers the programs used lately by their name, never PeriHub itself", async () => {
    api.profiles.mockResolvedValue(windows({ recent: ["perihub prueba.exe", "snippingtool.exe", "winword.exe"] }));
    api.installedApps.mockResolvedValue([word]);
    api.appsSeen.mockResolvedValue([{ ...game, name: "SnippingTool", app: "SnippingTool.exe", kind: "other", exe: "C:\\SnippingTool.exe" }]);
    render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await flush();
    await open("Add an app");
    const recent = screen.getByRole("group", { name: "Used recently" });
    expect([...recent.querySelectorAll("button")].map((b) => b.textContent?.trim())).toEqual(["SSnippingTool"]);
  });

  it("looks in the folders the user chose, remembers them and stops when told", async () => {
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockImplementation(async (folders: string[]) => (folders.length ? [rivals, word] : [word]));
    const first = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    api.chooseFolder.mockResolvedValueOnce(null).mockResolvedValue("D:\\Juegos");
    for (const calls of [1, 2, 3]) {
      await open("Add an app");
      await open("Scan a folder…");
      await flush();
      // Cancelled first; then the same folder twice is kept once.
      expect(api.installedApps).toHaveBeenCalledTimes(calls);
    }
    expect(api.installedApps).toHaveBeenLastCalledWith(["D:\\Juegos"]);
    first.unmount();

    reloadAppList();
    render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    expect(api.installedApps).toHaveBeenLastCalledWith(["D:\\Juegos"]);
    expect(screen.getByText("Marvel Rivals")).toBeTruthy();
    await open("Stop scanning D:\\Juegos");
    await flush();
    expect(api.installedApps).toHaveBeenLastCalledWith([]);
    expect(screen.queryByText("Marvel Rivals")).toBeNull();
  });

  it("gives an app back to the list when its profile is taken away", async () => {
    const rules = [{ app: "Marvel.exe", lighting: null, mouse_profile: 2 }];
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: true, rules } }));
    api.installedApps.mockResolvedValue([rivals]);
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open(/^Marvel Rivals/);
    await open("Remove profile");
    await open("Remove");
    await open("Yes, remove");
    expect(button(/^Games 1/)).toBeTruthy();
    page.unmount();
    expect(api.setProfiles.mock.calls.at(-1)![0].rules).toEqual([]);
  });

  it("lists two programs that share a file name, each with its own icon", async () => {
    const [one, two] = ["C:\\One\\pad.exe", "C:\\Two\\pad.exe"];
    const pad = { ...game, app: "pad.exe", kind: "other" };
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockResolvedValue([{ ...pad, name: "Pad 1", exe: one }, { ...pad, name: "Pad 2", exe: two }]);
    api.appIcons.mockResolvedValue({ [one]: "data:image/x-icon;base64,AAAB", [two]: "data:image/x-icon;base64,AAAC" });
    const { container } = render(AppProfiles, { status });
    await flush();
    await flush();
    expect(api.appIcons).toHaveBeenLastCalledWith([one, two]);
    expect([...container.querySelectorAll(".tile img")].map((i) => i.getAttribute("src")?.slice(-4))).toEqual(["AAAB", "AAAC"]);
  });

  it("says where it looked when nothing is found", async () => {
    api.profiles.mockResolvedValue(info({ kind: "supported", desktop: "KDE" }));
    api.installedApps.mockResolvedValue([]);
    render(AppProfiles, { status });
    await flush();
    expect(screen.getByText(/^No games found/)).toBeTruthy();
  });

  it("starts afresh when the saved list cannot be read", async () => {
    for (const saved of ["{", "null", '{"folders":"C:","programs":{},"edits":{"SteamMarvel.exeMarvel Rivals":"no","x":{"name":3}},"open":{"game":true},"hidden":[1],"kinds":{"marvel.exe":"music"}}']) {
      localStorage.setItem("perihub.appList", saved);
      reloadAppList();
      api.profiles.mockResolvedValue(windows());
      api.installedApps.mockResolvedValue([rivals]);
      const page = render(AppProfiles, { status });
      await flush();
      expect(screen.getByText("Marvel Rivals")).toBeTruthy();
      page.unmount();
    }
  });

  it("takes the mouse profile named after the game when it is free", async () => {
    setProfileName(logitechMouseKey(0xc098), 3, "Rivals");
    api.profiles.mockResolvedValue(windows());
    api.installedApps.mockResolvedValue([rivals, word]);
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open("Marvel Rivals");
    await open("Set up the profile");
    await flush();
    page.unmount();
    expect(api.setProfiles.mock.calls[0][0].rules[0]).toMatchObject({ app: "Marvel.exe", mouse_profile: 3 });
  });

  it("adds any app by hand and lets its name, category and program be changed", async () => {
    api.profiles.mockResolvedValue(windows({ recent: ["perihub.exe", "tool.exe"] }));
    const page = render(AppProfiles, { status: { ...status, mouse } });
    await flush();
    await open("Add an app");
    await open("tool.exe");
    const program = () => screen.getByRole("group", { name: "Program" });
    expect(program().textContent).toContain("tool.exe");
    api.chooseApp.mockResolvedValueOnce(null).mockResolvedValueOnce(rivals);
    await open("Change…");
    await flush();
    await open("Choose the program…");
    await flush();
    expect(program().textContent).toContain("tool.exe");
    await open("Choose the program…");
    await flush();
    expect(api.chooseApp).toHaveBeenLastCalledWith(undefined);
    expect(program().textContent).toContain("Marvel.exe");
    // The next one is looked for beside it.
    api.chooseApp.mockResolvedValueOnce({ ...rivals, app: "mine.exe", exe: "C:\\R\\mine.exe", folder: null });
    await open("Change…");
    await flush();
    await open("Choose the program…");
    await flush();
    expect(api.chooseApp).toHaveBeenLastCalledWith("C:\\R\\Marvel.exe");
    await fireEvent.input(screen.getByLabelText("Name"), { target: { value: "My tool" } });
    await fireEvent.change(screen.getByRole("combobox", { name: "Category" }), { target: { value: "design" } });
    await open("Done");
    await open(/^Desktop/);
    await fireEvent.change(screen.getByRole("combobox", { name: "Mouse profile" }), { target: { value: "1" } });
    page.unmount();
    expect(JSON.parse(JSON.stringify(api.setProfiles.mock.calls.at(-1)![0]))).toEqual({
      enabled: false,
      rules: [{ app: "mine.exe", path: "C:\\R\\mine.exe", name: "My tool", kind: "design", lighting: null, mouse_profile: null }],
      other_mouse_profile: 1,
    });
  });

  it("shows the icon and name of a rule's app, or its program when two share it or nothing can be read", async () => {
    const rules = [{ app: "launcher.exe", lighting: null, mouse_profile: null }];
    api.profiles.mockResolvedValue(windows({ profiles: { enabled: true, rules } }));
    api.appIcons.mockResolvedValue({ "launcher.exe": "data:image/x-icon;base64,AAAB" });
    const one = { ...game, name: "One", app: "Launcher.exe" };
    api.installedApps.mockResolvedValueOnce([one]).mockResolvedValueOnce([one, { ...one, name: "Two" }]).mockRejectedValueOnce("no");
    for (const name of ["One", "launcher.exe", "launcher.exe"]) {
      const page = render(AppProfiles, { status });
      await flush();
      expect(screen.getByRole("button", { name: new RegExp(`^${name} `) })).toBeTruthy();
      expect(page.container.querySelector("img.icon")).toBeTruthy();
      expect(screen.queryByRole("alert")).toBeNull();
      page.unmount();
    }
    expect(api.setProfiles).not.toHaveBeenCalled();
  });

  it("marks disabled mouse profiles unavailable and warns if a rule points to one", async () => {
    const g502 = {
      model: "G502 HERO Wireless",
      verified: true,
      bluetooth: null,
      onboard: { profile_count: 5 },
      enabled_profiles: [true, true, true, false, false],
    } as unknown as DeviceStatus["mouse"];
    api.profiles.mockResolvedValue({
      ...info({ kind: "supported", desktop: "Windows" }),
      profiles: { enabled: true, rules: [{ app: "game.exe", lighting: null, mouse_profile: 4 }] },
    });
    render(AppProfiles, { status: { ...status, mouse: g502 } });
    await flush();

    await open(/^Desktop/);
    const slot = (name: string) => screen.getByRole("option", { name }) as HTMLOptionElement;
    expect(slot("Slot 2").disabled).toBe(false);
    expect(slot("Slot 4 (disabled on mouse)").disabled).toBe(true);
    await open("Done");
    await open(/^game.exe/);
    expect(screen.getByText("This profile is disabled on the mouse.")).toBeTruthy();
    expect(screen.getByText(/Rules set to a disabled profile are skipped/)).toBeTruthy();
  });
});
