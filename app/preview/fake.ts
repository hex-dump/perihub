// What the screenshots show: PeriHub's interface with a SteelSeries Apex 3 TKL and a Logitech G502 HERO,
// answered here instead of by the Rust side. The mouse profiles, key catalogue and key map come from
// data.json (cargo xtask gen); the rest is written to look like the real devices.
import type {
  AppSettings,
  DeviceStatus,
  GameLightingInfo,
  KeyCatalog,
  Keymap,
  KeyboardConfig,
  MouseInfo,
  MouseLive,
  MouseProfile,
  MouseState,
  PeripheralInfo,
  SoftMacrosInfo,
} from "../src/lib/api";
import data from "./data.json";
import { standardCaps } from "../src/lib/keyboardGeometry";

const mouse: MouseInfo = {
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
  firmware: [{ kind: 0, name: "U1", version: "27.3.0" }],
  dpi: { min: 100, max: 25600, step: 50, list: [] },
  report_rates_ms: [1, 2, 4, 8],
  led_zones: [
    { index: 0, location: 1, effects: [0, 1, 3, 10], feature: 0x8070, slot: 0 },
    { index: 1, location: 2, effects: [0, 1, 3, 10], feature: 0x8070, slot: 1 },
  ],
  features: [],
  onboard: {
    memory_model: 1,
    profile_format: 2,
    macro_format: 1,
    profile_count: 5,
    rom_profile_count: 5,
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

const status: DeviceStatus = {
  keyboard: { name: "SteelSeries Apex 3 TKL", firmware: "3.0.4" },
  mouse,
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
};

const profiles = data.mouse_profiles as unknown as MouseProfile[];
const first = profiles[0].settings;
const live: MouseLive = {
  active_profile: 1,
  active_dpi_index: first.default_dpi_index,
  current_dpi: first.dpi_levels[first.default_dpi_index],
  battery: null,
};
const mouseState: MouseState = {
  active_profile: 1,
  active_dpi_index: live.active_dpi_index,
  current_dpi: live.current_dpi,
  profiles,
  macro_space: 2032,
  profile_list: "own",
};

const keyboard: KeyboardConfig = { lighting: { type: "wave", period_ms: 4000, reverse: false }, brightness: 16 };

const macros: SoftMacrosInfo = {
  macros: [],
  status: { available: true, error: null, running: [], keyboard_read: false, keyboard_error: null },
  free_keys: [],
  rule_installed: true,
  rule_supported: true,
};

const settings: AppSettings = {
  start_hidden: false,
  autostart: true,
  check_updates: true,
  battery: { enabled: true, low_percent: 15, full: false },
  updates_supported: false,
  package_manager: null,
  log_dir: "~/.local/state/perihub",
  config_dir: "~/.config/perihub",
  system: "linux x86_64",
  no_tray_reason: null,
  build: null,
};

// Game lighting on, with the Apex picked: Counter-Strike 2's config installed, Dota 2 not found in Steam.
const gameLighting: GameLightingInfo = {
  config: {
    enabled: true,
    cs2: true,
    dota2: true,
    gamesense: "",
    gamesense_all: false,
    port: 38247,
    devices: ["keyboard"],
    events: {
      health_bar: true,
      damage: { enabled: true, color: "#ff0000" },
      flashbang: { enabled: true, color: "#ffffff" },
      bomb: { enabled: true, color: "#ff0000" },
      defused: { enabled: true, color: "#00c8ff" },
      exploded: { enabled: true, color: "#ff7800" },
      won: { enabled: true, color: "#0064ff" },
      lost: { enabled: true, color: "#a000ff" },
      dead: { enabled: true, color: "#500000" },
      armor_broken: { enabled: false, color: "#0050ff" },
      burning: { enabled: false, color: "#ff4600" },
      smoked: { enabled: false, color: "#808080" },
      freeze_time: { enabled: false, color: "#ffd200" },
      round_start: { enabled: false, color: "#00ff3c" },
      reloading: { enabled: false, color: "#ffff00" },
      low_ammo: { enabled: false, color: "#ff8c00" },
      low_mana: { enabled: false, color: "#1e3cff" },
      ultimate_ready: { enabled: false, color: "#ffc800" },
      respawned: { enabled: false, color: "#00ff3c" },
      roshan: { enabled: false, color: "#dc0000" },
      day_night: { enabled: false, color: "#5050ff" },
    },
  },
  status: {
    listening: 38247,
    error: null,
    gg: "absent",
    last_game: null,
    last_seen_secs: null,
    active: false,
    devices: [{ key: "keyboard", label: "SteelSeries Apex 3 TKL", brand: "SteelSeries", experimental: false }],
    gamesense_on: false,
    gamesense_games: [],
    discovery: { files: [] },
  },
  plans: [
    {
      game: "cs2",
      file: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\csgo\\cfg\\gamestate_integration_perihub.cfg",
      state: "current",
      text: null,
    },
    { game: "dota2", file: null, state: "missing", text: "\"PeriHub\"\n{\n  \"uri\" \"http://127.0.0.1:38247/\"\n}" },
  ],
};

/** Answers by command name. A command that is not here never answers, as in the tests: the page waits. */
export const answers: Record<string, unknown> = {
  get_status: status,
  devices_for_report: [],
  kb_get_config: keyboard,
  kb_read_brightness: keyboard.brightness,
  kb_get_keymap: data.keymap as unknown as Keymap,
  kb_key_catalog: data.key_catalog as unknown as KeyCatalog,
  // The US layout whatever the computer taking the screenshots types with.
  kb_system_layout: { legends: "us", name: "us", source: "localectl", physical: "ansi" },
  kb_backups: [],
  kb_get_presets: [],
  profiles_get: {
    support: { kind: "supported", desktop: "Windows" }, focused: "cs2.exe", recent: ["cs2.exe", "code.exe"], presets: ["Gaming", "Work"],
    profiles: { enabled: true, rules: [{ app: "cs2.exe", lighting: "Gaming", mouse_profile: 2 }, { app: "code.exe", lighting: "Work", mouse_profile: 1 }] },
  },
  mouse_get_state: mouseState,
  mouse_factory_settings: mouseState.profiles[0].settings,
  mouse_live: live,
  mouse_backups: [],
  soft_get: macros,
  app_get_settings: settings,
  app_read_only: false,
  app_write_log: [],
  update_available: null,
  mouse_preview_dpi: null,
  mouse_revert_preview: null,
  update_just_installed: null,
  app_open_release_notes: null,
  game_lighting_get: gameLighting,
  game_lighting_status: gameLighting.status,
};

// ?devices=more: also a low battery on the mouse, an experimental Corsair mouse, an experimental Razer mouse
// and a read-only keyboard of another brand, to look at every kind of device state on the first screen. The
// screenshots of the Corsair and Razer pages of the website are taken with it.
if (typeof location !== "undefined" && new URLSearchParams(location.search).get("devices") === "more") {
  // &quiet: no one-time prompt to send a test report, as if it had been shown already (the screenshots).
  if (new URLSearchParams(location.search).has("quiet")) {
    localStorage.setItem("perihub.confirmPrompted", JSON.stringify(["1b1c:1b7a", "1532:0084", "1532:0099", "1e7d:2dcd", "046d:c08b", "046d:c547-1", "046d:c547-2"]));
  }
  live.battery = { percent: 12, estimated: false, state: "discharging" };
  status.corsair = [
    {
      product_id: 0x1b7a,
      model: "M65 RGB ULTRA",
      kind: "mouse",
      tested: false,
      receiver: null,
      leds: 3,
      firmware: "1.2.47",
      mode: 1,
      polling_hz: 1000,
      dpi: 1600,
      read_errors: [],
      lighting: null,
    },
  ];
  status.peripherals = [
    {
      key: "1532:0084",
      vendor_id: 0x1532,
      product_id: 0x0084,
      brand: "Razer",
      model: "DeathAdder V2",
      kind: "mouse",
      source: "OpenRazer (facts only)",
      tested: false,
      profiles: 1,
      firmware: "1.03",
      battery: null,
      active_profile: null,
      active_dpi: null,
      readable: true,
      settings: {
        dpi_levels: [1600],
        polling_hz: 1000,
        options: {},
        leds: [
          { mode: 0, brightness: 100, color: "#000000" },
          { mode: 0, brightness: 60, color: "#000000" },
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
      details: [],
      blind: [{ id: "color", label: "One colour, not saved", kind: { type: "color" }, last: null }],
      editable: true,
      can_save: false,
      changes_stay: true,
      problem: null,
      pending_undo: false,
      raw: [],
    },
    {
      key: "1e7d:2dcd",
      vendor_id: 0x1e7d,
      product_id: 0x2dcd,
      brand: "ROCCAT",
      model: "Vulcan TKL",
      kind: "keyboard",
      source: "libratbag (MIT)",
      tested: false,
      profiles: 5,
      firmware: "1.05",
      battery: null,
      active_profile: 1,
      active_dpi: null,
      readable: true,
      settings: { dpi_levels: [], polling_hz: 1000, options: {}, leds: [] },
      limits: { dpi: null, polling_hz: [], options: [], leds: [] },
      buttons: [],
      details: [],
      blind: [],
      editable: false,
      can_save: false,
      changes_stay: false,
      problem: null,
      pending_undo: false,
      raw: [],
    },
  ];
}

// ?devices=more&mouse=experimental | readonly: the G502 as a mouse of a memory format nobody has tested (saves
// are an experiment) or one PeriHub cannot write (read-only), to look at those two pages of the Mouse section.
{
  const which = new URLSearchParams(typeof location !== "undefined" ? location.search : "").get("mouse");
  if (which === "experimental") {
    mouse.verified = false;
    mouse.experimental = true;
    mouse.writable_format = true;
  } else if (which === "readonly") {
    mouse.verified = false;
    mouse.experimental = false;
    mouse.writable_format = false;
    mouse.writable = false;
  }
}

// ?devices=more&extra also lists a Razer mouse that stores its settings (Apply and Save to memory, a mode and a colour
// per light, buttons as read), two QMK keyboards and a LIGHTSPEED receiver with a mouse whose DPI PeriHub can
// change and a keyboard it only reads: the pages of the experimental and read-only states of every section.
if (typeof location !== "undefined" && new URLSearchParams(location.search).get("devices") === "more" && new URLSearchParams(location.search).has("extra")) {
  status.peripherals.unshift({
    key: "1532:0099",
    vendor_id: 0x1532,
    product_id: 0x0099,
    brand: "Razer",
    model: "Basilisk V3",
    kind: "mouse",
    source: "OpenRazer (facts only)",
    tested: false,
    profiles: 1,
    firmware: "2.00",
    battery: null,
    active_profile: null,
    active_dpi: 2,
    readable: true,
    settings: {
      dpi_levels: [800, 1600, 3200],
      polling_hz: 1000,
      options: { scroll_mode: 0 },
      leds: [
        { mode: 1, brightness: 80, color: "#44d62c" },
        { mode: 0, brightness: 40, color: "#000000" },
      ],
    },
    limits: {
      dpi: { min: 100, max: 26000, step: 100 },
      polling_hz: [125, 500, 1000],
      options: [{ id: "scroll_mode", label: "Scroll wheel", values: [[0, "Tactile"], [1, "Free spin"]] }],
      leds: [
        { name: "Logo", modes: [[0, "Off"], [1, "Static"], [2, "Breathing"]], brightness_step: 1, color: true },
        { name: "Scroll wheel", modes: [], brightness_step: 1, color: false },
      ],
    },
    buttons: [
      { name: "Left button", action: "Left click" },
      { name: "Right button", action: "Right click" },
      { name: "Side button 1", action: "Back" },
      { name: "Side button 2", action: "Forward" },
    ],
    details: [],
    blind: [],
    editable: true,
    can_save: true,
    changes_stay: false,
    problem: null,
    pending_undo: false,
    raw: [],
  } as PeripheralInfo);
  // A Razer keyboard with the lighting changes (BlackWidow V3): brightness, game mode, macro light, effects, a colour.
  status.peripherals.unshift({
    key: "1532:024e",
    vendor_id: 0x1532,
    product_id: 0x024e,
    brand: "Razer",
    model: "BlackWidow V3",
    kind: "keyboard",
    source: "OpenRazer (facts only)",
    tested: false,
    profiles: 1,
    firmware: "1.02",
    battery: null,
    active_profile: null,
    active_dpi: null,
    readable: true,
    settings: {
      dpi_levels: [],
      polling_hz: null,
      options: { game_mode: 0 },
      leds: [{ mode: 0, brightness: 70, color: "#000000" }],
    },
    limits: {
      dpi: null,
      polling_hz: [],
      options: [{ id: "game_mode", label: "Game mode", values: [[0, "Off"], [1, "On"]] }],
      leds: [{ name: "Keyboard", modes: [], brightness_step: 1, color: false }],
    },
    buttons: [],
    details: [],
    blind: [
      { id: "color", label: "One colour, not saved", kind: { type: "color" }, last: null },
      {
        id: "effect",
        label: "Lighting effect, saved in the keyboard",
        kind: {
          type: "effect",
          effects: [
            { name: "Off (no effect)", colors: 0, speeds: [] },
            { name: "Wave, left to right", colors: 0, speeds: [] },
            { name: "Reactive, one colour", colors: 1, speeds: [[1, "Short"], [2, "Medium"], [3, "Long"]] },
            { name: "Starlight, two colours", colors: 2, speeds: [[1, "Slow"], [2, "Medium"], [3, "Fast"]] },
          ],
        },
        last: null,
        remembered: true,
      },
      { id: "macro_effect_unsaved", label: "Macro light, not saved", kind: { type: "choice", values: ["Off", "Static", "Blinking"] }, last: null },
    ],
    editable: true,
    can_save: false,
    changes_stay: true,
    problem: null,
    pending_undo: false,
    raw: [],
  } as PeripheralInfo);
  status.qmk = [
    { key: "feed:0001", vendor_id: 0xfeed, product_id: 1, brand: "Keychron", name: "Q1", vial: true, enabled: true, open: true, denied: false },
    { key: "4653:0001", vendor_id: 0x4653, product_id: 1, brand: "SONiX", name: "2.4G Dongle", vial: false, enabled: false, open: false, denied: false },
  ] as typeof status.qmk;
  const none = { min: 0, max: 0, step: 0, list: [] as number[] };
  const device = (slot: number, name: string, kind: number, extra: Record<string, unknown>) => ({
    slot, name, kind, protocol: "4.2", wireless_id: null, device_info: null, firmware: ["RBM 21.00"], features: [],
    dpi: null, dpi_extended: null, report_rates_ms: [], onboard: null, lighting: null, led_zones: [], battery: null,
    battery_reply: null, read_only: false, read_errors: [], ...extra,
  });
  void none;
  status.receivers = [
    {
      product_id: 0xc547, name: "LIGHTSPEED receiver", collections: [], bolt: false, unifying: false, reachable: true,
      denied: false, open_slots: [1], slots: [], direct: false,
      unsupported: [
        device(1, "G305", 3, {
          dpi: { min: 200, max: 12000, step: 50, list: [] },
          report_rates_ms: [1, 2, 4, 8],
          battery: { percent: 80, estimated: false, state: "discharging" },
        }),
        device(2, "G613", 0, {
          read_only: true,
          lighting: {
            brightness: { min: 0, max: 100, steps: 0, on_off: false },
            effects: null,
            keys: [],
            layout: 1,
            errors: [],
          },
        }),
      ],
    },
  ] as unknown as typeof status.receivers;
  answers.qmk_access = { allowed: [], supported: true, manual_install: [], manual_remove: "" };
  answers.logitech_live = { battery: { percent: 80, estimated: false, state: "discharging" }, dpi: 1600, saved_dpi: null, lighting: null,
    host: null, gave_back: null, saved_look: null, host_log: null, drive_at_start: false, waiting: null };
}

// ?devices=more&kb: keyboards of every size, to look at the drawn keyboard: a 60% ISO Razer whose colours per key
// can be changed, a 75% ANSI Razer whose colours are only read, a 65% Razer with no colours, a Corsair TKL ISO with
// PeriHub's colour on, and a Logitech G815 whose lights PeriHub drives. The colours are made up for the preview.
if (typeof location !== "undefined" && new URLSearchParams(location.search).get("devices") === "more" && new URLSearchParams(location.search).has("kb")) {
  const hue = (x: number, width: number) => {
    const h = (x / width) * 300;
    const f = (n: number) => {
      const k = (n + h / 60) % 6;
      return Math.round(255 * (1 - Math.max(0, Math.min(k, 4 - k, 1))));
    };
    return `#${[f(5), f(3), f(1)].map((v) => v.toString(16).padStart(2, "0")).join("")}`;
  };
  const keyboard = (
    key: string, model: string, size: "60" | "65" | "75", physical: "ansi" | "iso", colours: boolean, editable: boolean,
  ): PeripheralInfo => {
    const caps = standardCaps(size, physical);
    const width = Math.max(...caps.map((c) => c.x + c.w));
    const keys = caps.map((c) => (c.usage >= 0xe0 && c.usage <= 0xe7 ? { type: "modifier" as const, bit: 1 << (c.usage - 0xe0) } : c.usage === 0xf1 ? null : { type: "key" as const, usage: c.usage }));
    const [vendor, product] = key.split(":").map((h) => parseInt(h, 16));
    return {
      key, vendor_id: vendor, product_id: product, brand: "Razer", model, kind: "keyboard", source: "OpenRazer (facts only)",
      tested: false, profiles: 1, firmware: "1.01", battery: null, active_profile: null, active_dpi: null, readable: true,
      settings: {
        dpi_levels: [], polling_hz: 1000, options: {}, leds: [{ mode: 1, brightness: 80, color: "#000000" }],
        ...(colours ? { key_colors: [...caps.map((c) => hue(c.x, width)), "#ffffff"] } : {}),
      },
      limits: {
        dpi: null, polling_hz: [], options: [],
        leds: [{ name: "Keyboard", modes: [[0, "Off"], [1, "Colours per key"]], brightness_step: 1, color: false }],
        ...(colours ? { key_colors: { columns: 22, keys: [...keys, null], note: "Key names from OpenRazer's matrix." } } : {}),
      },
      buttons: [], details: [], blind: [], editable, can_save: false, changes_stay: true, problem: null, pending_undo: false, raw: [],
      layout: { physical, region: physical === "iso" ? "UK" : "US", read: physical === "iso" ? "Razer 00 86 = 03" : "Razer 00 86 = 01" },
    } as PeripheralInfo;
  };
  status.peripherals.unshift(
    keyboard("1532:0257", "Huntsman Mini", "60", "iso", true, true),
    keyboard("1532:02a5", "BlackWidow V4 75%", "75", "ansi", true, false),
    keyboard("1532:0287", "BlackWidow V4 Mini HyperSpeed", "65", "ansi", false, true),
  );
  status.corsair.push({
    product_id: 0x1b73, model: "K70 RGB TKL", kind: "keyboard", tested: false, receiver: null, leds: 123, firmware: "1.8.2",
    mode: 2, polling_hz: 1000, dpi: null, read_errors: [], lighting: "#ff6a00",
    layout: { physical: "iso", region: null, read: "Corsair property 0x41 = 2" },
  });
  const g815Keys = standardCaps("100", "ansi").map((c) => (c.usage >= 0xe0 ? c.usage - 0x78 : c.usage - 3)).filter((id) => id > 0 && id < 0xee);
  status.receivers = [
    ...status.receivers,
    {
      product_id: 0xc33f, name: "USB cable", collections: [], bolt: false, unifying: false, reachable: true, denied: false,
      open_slots: [0xff], slots: [], direct: true,
      unsupported: [{
        slot: 0xff, name: "G815", kind: 0, protocol: "4.2", wireless_id: null, device_info: null, firmware: ["U1 12.4.0"],
        features: [{ id: 0x8071 }, { id: 0x8081 }, { id: 0x8100 }], dpi: null, dpi_extended: null, report_rates_ms: [1], onboard: null,
        lighting: {
          brightness: null,
          effects: { zones: [{ index: 0, location: 1, effects: [{ index: 0, id: 1, caps: 0, period_ms: 0 }] }], startup: null, shutdown: null, idle_s: null, sleep_s: null },
          keys: g815Keys, layout: 1, raw: [], errors: [],
        },
        led_zones: [], battery: null, battery_reply: null, read_only: false, read_errors: [],
        layout: { physical: "ansi", region: null, read: "Logitech HID++ 0x4540 = 1" },
      }],
    },
  ] as unknown as typeof status.receivers;
  const look = {
    zones: [{ zone: 0, effect: 1, color: "#1f6feb", period_ms: null, direction: null }],
    keys: g815Keys.filter((id) => id >= 55 && id <= 66).map((id) => [id, "#ffb000"]).concat(g815Keys.filter((id) => id >= 67 && id <= 79).map((id) => [id, "#ff3b6b"])),
  };
  answers.logitech_live = { battery: null, dpi: null, saved_dpi: null, lighting: { brightness: 80, on: true, control: 3 },
    host: { look, power: "full", idle_events: 0, active_events: 0, retaken: 0, shown: 1, resets: 0 }, gave_back: null, saved_look: look,
    host_log: null, drive_at_start: false, waiting: null, retaken: 0, shown: 1, resets: 0 };
}

// ?mouse=g502x (&profiles=1 | 3): a G502 X Wireless whose active profile is a game, for the drawing of the mouse page.
{
  const query = new URLSearchParams(typeof location !== "undefined" ? location.search : "");
  // ?id=c094&model=G%20Pro&buttons=5: another Logitech mouse, for its drawing.
  if (query.get("id")) {
    Object.assign(mouse, { product_id: parseInt(query.get("id")!, 16), model: query.get("model") ?? "Mouse", led_zones: [] });
    const n = Number(query.get("buttons") ?? 11);
    const fill = (b: unknown[]) => Array.from({ length: n }, (_, i) => b[i] ?? { type: "disabled" });
    for (const p of profiles) Object.assign(p.settings, { buttons: fill(p.settings.buttons), gshift_buttons: fill(p.settings.gshift_buttons) });
  }
  if (query.get("mouse") === "g502x") {
    Object.assign(mouse, { product_id: 0xc098, model: "G502 X Wireless", receiver: true, led_zones: [], firmware: [{ kind: 0, name: "MPM", version: "30.00.0014" }] });
    const click = (button: number) => ({ type: "mouse", button });
    const key = (key: number, modifiers = 0) => ({ type: "key", key, modifiers });
    const fn = (name: string) => ({ type: "special", function: name });
    const off = { type: "disabled" };
    const make = (number: number, dpi: number[], back: unknown, sniper: unknown, forward: unknown, dpiUp: unknown, dpiDown: unknown) => ({
      number, enabled: true,
      settings: { ...JSON.parse(JSON.stringify(first)), leds: [], dpi_levels: dpi, default_dpi_index: 2, shift_dpi_index: 0,
        buttons: [click(1), click(2), click(3), back, sniper, forward, fn("tilt_left"), fn("tilt_right"), fn("profile_cycle"), dpiUp, dpiDown] },
    });
    const all = [
      make(1, [700, 1100, 1250, 1850, 2400], key(27, 1), key(6, 1), key(25, 1), key(40), key(4, 1)),
      make(2, [800, 1100, 1250, 1650, 2300], click(4), key(15), key(14), off, off),
      make(3, [800, 1100, 1250, 1500, 2050], key(6), key(28), key(9), off, off),
    ].slice(0, Number(query.get("profiles") ?? 3)) as unknown as MouseProfile[];
    const active = Math.min(2, all.length);
    Object.assign(mouseState, { profiles: all, active_profile: active, active_dpi_index: 2, current_dpi: 1250 });
    Object.assign(live, { active_profile: active, active_dpi_index: 2, current_dpi: 1250, battery: { percent: 78, estimated: false, state: "discharging" } });
    mouse.onboard.profile_count = all.length;
    if (query.get("state") === "experimental") Object.assign(mouse, { verified: false, experimental: true });
    if (query.get("state") === "readonly") Object.assign(mouse, { verified: false, writable: false, writable_format: false });
    answers.mouse_save_profile = mouseState;
    answers.mouse_factory_settings = make(1, [800], click(4), fn("dpi_shift"), click(5), fn("dpi_up"), fn("dpi_down")).settings;
    localStorage.setItem("perihub.profileNames", JSON.stringify({ "046d:c098": { 1: "Desktop", 2: "Rainbow Six Siege", 3: "Marvel Rivals" } }));
  }
}

// ?g300: a Logitech G300 with its three profiles.
if (typeof location !== "undefined" && new URLSearchParams(location.search).has("g300")) {
  const key = (modifiers: number, usage: number) => ({ type: "key" as const, modifiers, key: usage });
  status.g300 = {
    product_id: 0xc246, model: "G300", active_profile: 1, active_level: 1, active_raw: "", editable: true, pending_undo: false,
    profiles: [1, 2, 3].map((number) => ({
      number, color: "#ffffff", report_rate_hz: 1000, dpi_levels: [500, 1000, 1500, 2500], default_level: 1, shift_dpi: null, shift_byte: 0x40, raw: "",
      buttons: [{ type: "mouse", button: 1 }, { type: "mouse", button: 2 }, { type: "mouse", button: 3 }, key(3, 0x2b), key(1, 0x2b), key(1, 0x19), key(1, 0x06), { type: "profile_cycle" }, { type: "dpi_default" }],
    })),
  };
}
