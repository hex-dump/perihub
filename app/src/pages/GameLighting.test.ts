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
      ...over.status,
    },
    plans: [
      { game: "cs2", file: FILE, state: over.state ?? "missing", text: "cfg" },
      { game: "dota2", file: null, state: "missing", text: "cfg" },
    ],
  };
}

const flush = () => new Promise((r) => setTimeout(r, 0));

beforeEach(() => {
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
});
