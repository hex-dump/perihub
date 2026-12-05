// What the screenshots show: PeriHub's interface with a SteelSeries Apex 3 TKL and a Logitech G502 HERO,
// answered here instead of by the Rust side. The mouse profiles, key catalogue and key map come from
// data.json (cargo xtask gen); the rest is written to look like the real devices.
import type {
  AppSettings,
  DeviceStatus,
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
  mouse_get_state: mouseState,
  mouse_live: live,
  mouse_backups: [],
  soft_get: macros,
  app_get_settings: settings,
  app_read_only: false,
  app_write_log: [],
  update_available: null,
  update_just_installed: null,
  app_open_release_notes: null,
};

// ?devices=more: also a low battery on the mouse, an experimental Corsair mouse, an experimental Razer mouse
// and a read-only keyboard of another brand, to look at every kind of device state in the sidebar. The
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
    { key: "4653:0001", vendor_id: 0x4653, product_id: 1, brand: "Custom", name: "Lily58", vial: false, enabled: false, open: false, denied: false },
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
