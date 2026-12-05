import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  gameLighting: vi.fn(),
  gameLightingStatus: vi.fn(),
  setGameLighting: vi.fn(),
  installGameLighting: vi.fn(),
  removeGameLighting: vi.fn(),
  previewGameLighting: vi.fn(),
}));

vi.mock("../lib/api", async (original) => ({
  ...(await original<typeof import("../lib/api")>()),
  api,
}));

import type { GameLightingInfo } from "../lib/api";
import { readOnly } from "../lib/readOnly.svelte";
import GameLighting from "./GameLighting.svelte";

const colour = { enabled: true, color: "#ff0000" };
const FILE = "/steam/steamapps/common/Counter-Strike Global Offensive/game/csgo/cfg/gamestate_integration_perihub.cfg";

function info(over: { config?: Partial<GameLightingInfo["config"]>; status?: Partial<GameLightingInfo["status"]>; state?: "missing" | "current" | "outdated" | "foreign" } = {}): GameLightingInfo {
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
        damage: colour, flashbang: colour, bomb: colour, defused: colour,
        exploded: colour, won: colour, lost: colour, dead: colour,
      },
      ...over.config,
    },
    status: {
      listening: null,
      error: null,
      gg_present: false,
      last_game: null,
      last_seen_secs: null,
      active: false,
      devices: [{ key: "keyboard", label: "SteelSeries Apex 3 TKL" }],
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
  readOnly.on = false;
  api.gameLightingStatus.mockResolvedValue(info().status);
});

afterEach(cleanup);

describe("Game lighting", () => {
  it("is off until the user turns it on, and explains the priority", async () => {
    api.gameLighting.mockResolvedValue(info());
    render(GameLighting);
    await flush();
    const toggle = screen.getByRole("checkbox", { name: "Let games control lighting" }) as HTMLInputElement;
    expect(toggle.checked).toBe(false);
    expect(screen.getByText("Priority")).toBeTruthy();
    expect(screen.getByText(/wins over PeriHub's lighting and the app profile's lighting/)).toBeTruthy();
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

  it("installs the game's file only for the path it shows, after the settings are saved", async () => {
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true, devices: ["keyboard"] } }));
    api.installGameLighting.mockResolvedValue(info({ config: { enabled: true, devices: ["keyboard"] }, state: "current" }));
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

  it("says when SteelSeries GG pauses it and blocks the preview", async () => {
    const paused = info({ config: { enabled: true, devices: ["keyboard"] }, status: { gg_present: true } });
    api.gameLighting.mockResolvedValue(paused);
    api.gameLightingStatus.mockResolvedValue(paused.status);
    render(GameLighting);
    await flush();
    expect(screen.getByText(/SteelSeries GG or Engine was detected/)).toBeTruthy();
    expect((screen.getByRole("button", { name: "Preview lighting" }) as HTMLButtonElement).disabled).toBe(true);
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
    api.gameLighting.mockResolvedValue(info({ config: { enabled: true }, status: { error: "port 38247 on this computer cannot be used" } }));
    render(GameLighting);
    await flush();
    expect(screen.getByText("port 38247 on this computer cannot be used")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Retry listener" })).toBeTruthy();
  });
});
