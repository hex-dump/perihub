import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  gameLighting: vi.fn(),
  gameLightingStatus: vi.fn(),
  setGameLighting: vi.fn(),
  installGameLighting: vi.fn(),
  removeGameLighting: vi.fn(),
  previewGameLighting: vi.fn(),
  openSupportLink: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({
  ...(await original<typeof import("../lib/api")>()),
  api,
}));

import type { GameLightingDevice, GameLightingInfo } from "../lib/api";
import { readOnly } from "../lib/readOnly.svelte";
import GameLighting from "./GameLighting.svelte";

const colour = { enabled: true, color: "#ff0000" };
const off = { enabled: false, color: "#00ff00" };
const PROTON = "/steam/steamapps/compatdata/730/pfx/drive_c/ProgramData/SteelSeries/SteelSeries Engine 3/coreProps.json";
const FILE = "/steam/steamapps/common/Counter-Strike Global Offensive/game/csgo/cfg/gamestate_integration_perihub.cfg";
const APEX: GameLightingDevice = {
  key: "keyboard",
  label: "SteelSeries Apex 3 TKL",
  brand: "SteelSeries",
  experimental: false,
};
const RAZER: GameLightingDevice = {
  key: "1532:0098",
  label: "Razer DeathAdder V3",
  brand: "Razer",
  experimental: true,
};

function info(
  over: {
    config?: Partial<GameLightingInfo["config"]>;
    status?: Partial<GameLightingInfo["status"]>;
    state?: "missing" | "current" | "outdated" | "foreign";
  } = {},
): GameLightingInfo {
  return {
    config: {
      enabled: false,
      cs2: true,
      dota2: true,
      gamesense: "",
      gamesense_all: false,
      port: 38247,
      devices: [],
      events: {
        health_bar: true,
        damage: colour,
        flashbang: colour,
        bomb: colour,
        defused: colour,
        exploded: colour,
        won: colour,
        lost: colour,
        dead: colour,
        armor_broken: off,
        burning: off,
        smoked: off,
        freeze_time: off,
        round_start: off,
        reloading: off,
        low_ammo: off,
        low_mana: off,
        ultimate_ready: off,
        respawned: off,
        roshan: off,
        day_night: off,
      },
      ...over.config,
    },
    status: {
      listening: null,
      error: null,
      gg: "absent",
      last_game: null,
      last_seen_secs: null,
      active: false,
      devices: [APEX],
      gamesense_on: false,
      gamesense_games: [],
      discovery: { files: [] },
      ...over.status,
    },
    plans: [
      { game: "cs2", file: FILE, state: over.state ?? "missing", text: "cfg" },
      { game: "dota2", file: null, state: "missing", text: "cfg" },
    ],
  };
}

const flush = () => new Promise((r) => setTimeout(r, 0));

/** Picks a game's card, so its setup and effects are shown under the cards. */
async function pick(game: RegExp) {
  await fireEvent.click(screen.getByRole("button", { name: game }));
}
const GAMESENSE = /^Other GameSense games/;

const userAgent = navigator.userAgent;
function pretend(agent: string) {
  Object.defineProperty(navigator, "userAgent", { value: agent, configurable: true });
}

beforeEach(() => {
  pretend(userAgent);
  vi.clearAllMocks();
  localStorage.clear();
  readOnly.on = false;
  api.gameLightingStatus.mockResolvedValue(info().status);
  api.openSupportLink.mockResolvedValue(undefined);
});

afterEach(cleanup);

describe("Game lighting", () => {
  it("shows the experimental badge, feedback link, priority, and is off until turned on", async () => {
    api.gameLighting.mockResolvedValue(info());
    render(GameLighting);
    await flush();
    expect(screen.getByText("Experimental")).toBeTruthy();
    expect(screen.getByText(/feedback is welcome/)).toBeTruthy();
    await fireEvent.click(screen.getByRole("link", { name: "Share it on GitHub Discussions" }));
    expect(api.openSupportLink).toHaveBeenCalledWith("https://github.com/hex-dump/perihub/discussions");

    const toggle = screen.getByRole("checkbox", { name: "Let games control lighting" }) as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    expect(screen.getByText("Priority")).toBeTruthy();
    expect(screen.getByText(/wins over PeriHub's lighting and the app profile's lighting/)).toBeTruthy();
    expect(screen.getByText(/SteelSeries GG or Engine: not found/)).toBeTruthy();
    // Nothing can be installed or tried while it is off.
    expect((screen.getByRole("button", { name: "Install game config" }) as HTMLButtonElement).disabled).toBe(true);
    expect((screen.getByRole("button", { name: "Preview lighting" }) as HTMLButtonElement).disabled).toBe(true);
    expect(api.setGameLighting).not.toHaveBeenCalled();
  });

  it("saves the switch and the devices picked", async () => {
    api.gameLighting.mockResolvedValue(info());
    api.setGameLighting.mockImplementation(async (config) => info({ config }));
    render(GameLighting);
    await flush();
    await fireEvent.click(screen.getByRole("checkbox", { name: "Let games control lighting" }));
    await fireEvent.click(screen.getByRole("checkbox", { name: "SteelSeries Apex 3 TKL" }));
    await fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await flush();
    expect(api.setGameLighting).toHaveBeenCalledTimes(1);
    const sent = api.setGameLighting.mock.calls[0][0];
    expect(sent.enabled).toBe(true);
    expect(sent.devices).toEqual(["keyboard"]);
    // The secret never reaches the page.
    expect("token" in sent).toBe(false);
  });

  it("asks for the No warranty box before picking an experimental device", async () => {
    api.gameLighting.mockResolvedValue(info({ status: { devices: [APEX, RAZER] } }));
    render(GameLighting);
    await flush();
    const razerBox = screen.getByRole("checkbox", { name: "Razer DeathAdder V3 (experimental)" }) as HTMLInputElement;
    await fireEvent.click(razerBox);
    expect(razerBox.checked).toBe(false);
    expect(screen.getByRole("dialog")).toBeTruthy();
    expect(screen.getByText("Use the Razer DeathAdder V3 for game lighting?")).toBeTruthy();

    const confirm = screen.getByRole("button", { name: "Use this device" }) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    await fireEvent.click(screen.getByRole("checkbox", { name: /I use this experimental feature at my own risk/ }));
    expect(confirm.disabled).toBe(false);
    await fireEvent.click(confirm);
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(razerBox.checked).toBe(true);
  });

  it("installs the game's file only for the path it shows, after the settings are saved", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true, devices: ["keyboard"] } }));
    api.installGameLighting.mockResolvedValue(
      info({ config: { enabled: true, devices: ["keyboard"] }, state: "current" }),
    );
    render(GameLighting);
    await flush();
    expect(screen.getByText(FILE)).toBeTruthy();
    await fireEvent.click(screen.getByRole("button", { name: "Install game config" }));
    await flush();
    expect(api.installGameLighting).toHaveBeenCalledWith("cs2", FILE);
    expect(screen.getByText(/Restart the game/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove game config" })).toBeTruthy();
  });

  it("never offers to replace a file that is not PeriHub's", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true }, state: "foreign" }));
    render(GameLighting);
    await flush();
    expect(screen.getByText("A different file already uses this name.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Install game config" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Remove game config" })).toBeNull();
  });

  it("when SteelSeries GG is installed but closed, keeps GSI and preview on and turns GameSense off", async () => {
    const installed = info({ config: { enabled: true, devices: ["keyboard"] }, status: { gg: "installed" } });
    api.gameLighting.mockResolvedValue(installed);
    api.gameLightingStatus.mockResolvedValue(installed.status);
    render(GameLighting);
    await flush();
    expect(screen.getByText(/installed, not running/)).toBeTruthy();
    expect(screen.getByRole("button", { name: GAMESENSE }).textContent).toContain("Off while SteelSeries GG is here");
    await pick(GAMESENSE);
    expect(screen.getByText(/Off while SteelSeries GG or Engine is installed or running/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Preview lighting" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("when SteelSeries GG is running, pauses only SteelSeries devices and allows preview on other brands", async () => {
    const onlySteelSeries = info({
      config: { enabled: true, devices: ["keyboard"] },
      status: { gg: "running", devices: [APEX, RAZER] },
    });
    api.gameLighting.mockResolvedValue(onlySteelSeries);
    api.gameLightingStatus.mockResolvedValue(onlySteelSeries.status);
    render(GameLighting);
    await flush();
    expect(screen.getByText(/SteelSeries GG or Engine: running/)).toBeTruthy();
    await pick(GAMESENSE);
    expect(screen.getByText(/Off while SteelSeries GG or Engine is installed or running/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Preview lighting" }) as HTMLButtonElement).disabled).toBe(true);

    cleanup();
    const withRazer = info({
      config: { enabled: true, devices: ["keyboard", RAZER.key] },
      status: { gg: "running", devices: [APEX, RAZER] },
    });
    api.gameLighting.mockResolvedValue(withRazer);
    api.gameLightingStatus.mockResolvedValue(withRazer.status);
    render(GameLighting);
    await flush();
    expect((screen.getByRole("button", { name: "Preview lighting" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("starts the preview only with a device picked, and not in read-only mode", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true, devices: ["keyboard"] } }));
    api.previewGameLighting.mockResolvedValue(undefined);
    render(GameLighting);
    await flush();
    const button = screen.getByRole("button", { name: "Preview lighting" }) as HTMLButtonElement;
    expect(button.disabled).toBe(false);
    await fireEvent.click(button);
    await flush();
    expect(api.previewGameLighting).toHaveBeenCalledTimes(1);
    expect(screen.getByText(/previous lighting returns/)).toBeTruthy();
    readOnly.on = true;
    await flush();
    expect((screen.getByRole("button", { name: "Preview lighting" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows a listener error and offers to retry it", async () => {
    api.gameLighting.mockResolvedValue(
      info({ config: { enabled: true }, status: { error: "port 38247 on this computer cannot be used" } }),
    );
    render(GameLighting);
    await flush();
    expect(screen.getByText("port 38247 on this computer cannot be used")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Retry listener" })).toBeTruthy();
  });

  it("offers the GameSense switch off, and saves it when GG is not there", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true } }));
    api.setGameLighting.mockImplementation(async (config) => info({ config }));
    render(GameLighting);
    await flush();
    const name = "Let games that support SteelSeries GameSense talk to PeriHub";
    const toggle = screen.getByRole("checkbox", { name }) as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    expect(toggle.disabled).toBe(false);
    expect(screen.queryByText("SteelSeries GG is on this computer")).toBeNull();
    await fireEvent.click(toggle);
    await fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await flush();
    expect(api.setGameLighting.mock.calls[0][0].gamesense_all).toBe(true);
  });

  it("explains how to use GameSense for every game when GG is installed, and does not offer the switch as on", async () => {
    const installed = info({ config: { enabled: true }, status: { gg: "installed" } });
    api.gameLighting.mockResolvedValue(installed);
    api.gameLightingStatus.mockResolvedValue(installed.status);
    pretend("Mozilla/5.0 (Windows NT 10.0; Win64; x64)");
    render(GameLighting);
    await flush();
    const toggle = screen.getByRole("checkbox", {
      name: "Let games that support SteelSeries GameSense talk to PeriHub",
    }) as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    expect(toggle.disabled).toBe(true);
    await pick(GAMESENSE);
    expect(screen.getByText("SteelSeries GG is on this computer")).toBeTruthy();
    expect(screen.getByText(/PeriHub never takes over GG's file/)).toBeTruthy();
    expect(screen.getByText(/Quit GG: right-click its icon in the system tray/)).toBeTruthy();
    expect(screen.getByText(/open Control Panel, then Add\/Remove programs/)).toBeTruthy();
    expect(screen.queryByText(/Wine or Proton/)).toBeNull();
    // The steps point to SteelSeries' own pages.
    await fireEvent.click(screen.getByRole("link", { name: "SteelSeries: uninstalling GG" }));
    expect(api.openSupportLink).toHaveBeenCalledWith(
      "https://support.steelseries.com/hc/en-us/articles/15253527314829-How-To-Fix-SteelSeries-GG-Not-Opening",
    );
    await fireEvent.click(screen.getByRole("link", { name: "SteelSeries: quitting GG" }));
    expect(api.openSupportLink).toHaveBeenCalledWith(
      "https://support.steelseries.com/hc/en-us/articles/42674673521037-Not-seeing-your-device-in-Engine",
    );
  });

  it("gives the steps for Wine or Proton on Linux, and says the switch is paused when it was already on", async () => {
    const running = info({
      config: { enabled: true, gamesense_all: true },
      status: { gg: "running" },
    });
    api.gameLighting.mockResolvedValue(running);
    api.gameLightingStatus.mockResolvedValue(running.status);
    pretend("Mozilla/5.0 (X11; Linux x86_64)");
    render(GameLighting);
    await flush();
    await pick(GAMESENSE);
    expect(screen.getByText(/GG is not offered for Linux/)).toBeTruthy();
    expect(screen.queryByText(/Control Panel/)).toBeNull();
    expect(screen.getByText(/The switch is on but paused/)).toBeTruthy();
    // It can still be turned off.
    const toggle = screen.getByRole("checkbox", {
      name: "Let games that support SteelSeries GameSense talk to PeriHub",
    }) as HTMLInputElement;
    expect(toggle.checked).toBe(true);
    expect(toggle.disabled).toBe(false);
  });

  it("shows where the discovery file was put, what was left alone, and the games that connected", async () => {
    const on = info({
      config: { enabled: true, gamesense_all: true },
      status: {
        gamesense_on: true,
        discovery: {
          files: [
            { path: PROTON, state: "written", error: null },
            { path: "/steam/steamapps/compatdata/570/pfx/drive_c/ProgramData/SteelSeries/SteelSeries Engine 3/coreProps.json", state: "foreign", error: null },
            { path: "/steam/steamapps/compatdata/1/pfx/drive_c/ProgramData/SteelSeries/SteelSeries Engine 3/coreProps.json", state: "failed", error: "Permission denied" },
          ],
        },
        gamesense_games: [
          { id: "TERRARIA", name: "Terraria", last_event_secs: 3, events: 4, driving: true },
          { id: "OTHER_GAME", name: "OTHER_GAME", last_event_secs: null, events: 1, driving: false },
        ],
      },
    });
    api.gameLighting.mockResolvedValue(on);
    api.gameLightingStatus.mockResolvedValue(on.status);
    render(GameLighting);
    await flush();
    expect(screen.getByRole("button", { name: GAMESENSE }).textContent).toContain("On");
    await pick(GAMESENSE);
    expect(screen.getByText(PROTON)).toBeTruthy();
    expect(screen.getByText("PeriHub's file is in place.")).toBeTruthy();
    expect(screen.getByText("Another file or folder is here, so PeriHub left it alone.")).toBeTruthy();
    expect(screen.getByText("Could not write it: Permission denied")).toBeTruthy();
    expect(screen.getByText("GameSense games")).toBeTruthy();
    expect(screen.getByText("Terraria")).toBeTruthy();
    expect(screen.getByText("last event 3s ago")).toBeTruthy();
    expect(screen.getByText("on the lights now")).toBeTruthy();
    expect(screen.getByText("registered, no event yet")).toBeTruthy();
  });

  it("says when no Proton prefix was found and lists no games yet", async () => {
    const on = info({ config: { enabled: true, gamesense_all: true }, status: { gamesense_on: true } });
    api.gameLighting.mockResolvedValue(on);
    api.gameLightingStatus.mockResolvedValue(on.status);
    render(GameLighting);
    await flush();
    await pick(GAMESENSE);
    expect(screen.getByText(/No Proton prefix of a Steam game was found/)).toBeTruthy();
    expect(screen.getByText(/No GameSense game has talked to PeriHub yet/)).toBeTruthy();
  });

  it("lists the newer events off, with their colours, and saves one that is turned on", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true } }));
    api.setGameLighting.mockImplementation(async (config) => info({ config }));
    render(GameLighting);
    await flush();
    const ammo = screen.getByRole("checkbox", { name: "Magazine nearly empty" }) as HTMLInputElement;
    expect(ammo.checked).toBe(false);
    expect(screen.getByText(/install it again and restart the game/)).toBeTruthy();
    await fireEvent.click(ammo);
    await fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await flush();
    expect(api.setGameLighting.mock.calls[0][0].events.low_ammo.enabled).toBe(true);
  });

  it("samples draft colours on screen without writing to devices or saving", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true } }));
    const { container } = render(GameLighting);
    await flush();
    const picker = screen.getByLabelText("Damage colour");
    const caption = () => container.querySelector("figcaption")?.textContent;
    await fireEvent.focusIn(picker);
    await fireEvent.input(picker, { target: { value: "#13da92" } });
    expect(caption()).toContain("#13DA92");
    await pick(/^Dota 2/);
    expect(caption()).not.toContain("#13DA92");
    expect(api.previewGameLighting).not.toHaveBeenCalled();
    expect(api.setGameLighting).not.toHaveBeenCalled();
  });

  it("shows only the picked game's own effects, with the shared ones for every game", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true } }));
    render(GameLighting);
    await flush();
    // Counter-Strike 2 first.
    expect(screen.getByRole("heading", { name: "What Counter-Strike 2 lights up" })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: "Flashbang" })).toBeTruthy();
    expect(screen.queryByRole("checkbox", { name: "Ultimate ready" })).toBeNull();
    expect(screen.getByRole("checkbox", { name: "Damage" })).toBeTruthy();

    await pick(/^Dota 2/);
    expect(screen.getByRole("button", { name: /^Dota 2/ }).getAttribute("aria-pressed")).toBe("true");
    expect(screen.getByRole("heading", { name: "What Dota 2 lights up" })).toBeTruthy();
    expect(screen.getByRole("checkbox", { name: "Ultimate ready" })).toBeTruthy();
    expect(screen.queryByRole("checkbox", { name: "Flashbang" })).toBeNull();
    // Damage is shared: the same colour in both games.
    expect(screen.getByRole("checkbox", { name: "Damage" })).toBeTruthy();
    expect(screen.getByText("Changing one of these changes it in every game.")).toBeTruthy();
  });

  it("turns a game off from its card and puts a change back with Discard", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true } }));
    api.setGameLighting.mockImplementation(async (config) => info({ config }));
    render(GameLighting);
    await flush();
    const discard = screen.getByRole("button", { name: "Discard changes" }) as HTMLButtonElement;
    expect(discard.disabled).toBe(true);
    const dota = screen.getByRole("checkbox", { name: "Use Dota 2" }) as HTMLInputElement;
    await fireEvent.click(dota);
    expect(dota.checked).toBe(false);
    expect(screen.getByText("Unsaved changes")).toBeTruthy();
    expect(screen.getByRole("button", { name: /^Dota 2/ }).textContent).toContain("Off");
    await fireEvent.click(discard);
    await flush();
    expect((screen.getByRole("checkbox", { name: "Use Dota 2" }) as HTMLInputElement).checked).toBe(true);
    expect(screen.queryByText("Unsaved changes")).toBeNull();

    await fireEvent.click(screen.getByRole("checkbox", { name: "Use Dota 2" }));
    await fireEvent.click(screen.getByRole("button", { name: "Save settings" }));
    await flush();
    expect(api.setGameLighting.mock.calls[0][0].dota2).toBe(false);
  });
});
