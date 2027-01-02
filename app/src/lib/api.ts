import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { t, type MessageKey } from "./i18n/index.svelte";
import type { Change, UnfinishedResult, UnfinishedTest } from "./saveTest";
import type { DownloadedTestBuild, TestBuildsList } from "./testBuilds";

// ---- Types shared with the Rust backend (same field names as serde) ----

export type Rgb = string; // "#rrggbb"

// Keyboard layouts (perihub-core kblayout.rs); app/src/lib/keyboardLayout.svelte.ts combines them.
export type Physical = "ansi" | "iso" | "jis" | "abnt" | "mixed";
export type Legends = "us" | "uk" | "it" | "de" | "fr" | "es" | "pt" | "se" | "no" | "dk" | "jp" | "br";

/** What a keyboard says about its own layout. */
export interface DeviceLayout {
  /** null for a value PeriHub does not know the meaning of yet. */
  physical: Physical | null;
  /** The region of its keycaps, when the keyboard tells it (Razer). */
  region: string | null;
  /** What was read, such as "Corsair property 0x41 = 2". */
  read: string;
}

/** The layout the system types with. */
export interface SystemLayout {
  /** null for a layout PeriHub has no legends for. */
  legends: Legends | null;
  /** The system's own name for it: "it", "us(intl)", or a Windows layout handle. */
  name: string;
  /** Where it was read: "localectl", "GNOME", "Windows"… */
  source: string;
  physical: Physical | null;
  /** Windows only: GetKeyboardType(0), for the test report. */
  keyboard_type?: number;
  /** Windows only: GetKeyboardType(1), for the test report. */
  keyboard_subtype?: number;
}

export type KeyboardLighting =
  | { type: "off" }
  | { type: "static"; colors: Rgb[] }
  | { type: "gradient"; from: Rgb; to: Rgb }
  | { type: "breathing"; colors: Rgb[]; period_ms: number }
  | { type: "color_cycle"; period_ms: number }
  | { type: "wave"; period_ms: number; reverse: boolean }
  | { type: "hardware_rainbow" }
  | { type: "reactive"; base: Rgb; flash: Rgb; fade_ms: number };

export interface KeyboardConfig {
  lighting: KeyboardLighting;
  brightness: number;
}

/** A keyboard lighting saved by name, for app profiles. */
export interface LightingPreset {
  name: string;
  lighting: KeyboardLighting;
}

/** Permission to read the keyboard's key presses, for reactive lighting (Linux). */
export interface KeyAccess {
  /** PeriHub can read key presses now (null: keyboard not connected). */
  readable: boolean | null;
  rule_installed: boolean;
  supported: boolean;
  manual_install: string;
  manual_remove: string;
}

export interface AppRule {
  /** Window class on Linux, executable name on Windows. */
  app: string;
  /** Saved lighting to show, or null to keep the keyboard as it is. */
  lighting: string | null;
  /** Mouse onboard profile to activate, or null to keep it as it is. */
  mouse_profile: number | null;
  /** What the user calls it, and the kind it is listed under, when changed or added by hand. */
  name?: string;
  kind?: AppKind;
  /** Windows: the program's file and the game's folder. Any program in the folder is the game. */
  path?: string;
  folder?: string;
}

export type AppKind = "game" | "office" | "design" | "code" | "internet" | "other";

export interface AppProfiles {
  enabled: boolean;
  rules: AppRule[];
  /** Mouse profile while no rule matches, or null to go back to the one it had. */
  other_mouse_profile?: number | null;
  /** The app whose mouse profile stays on whatever is in focus, even with `enabled` off. */
  pinned?: string | null;
  /** The mouse profile that stays on when it is not an app's, such as the desktop's. Only without `pinned`. */
  pinned_slot?: number | null;
}

export type FocusSupport =
  | { kind: "supported"; desktop: string }
  | { kind: "unsupported"; reason: string }
  /** Possible after a one-time step started with a button labelled `action` (`api.setupFocus`). */
  | { kind: "setup"; desktop: string; reason: string; action: string }
  /** Possible after the user runs `command` in a terminal outside the sandbox (GNOME in the Flatpak). */
  | { kind: "host_command"; desktop: string; reason: string; command: string };

export interface ProfilesInfo {
  support: FocusSupport;
  focused: string | null;
  /** Apps focused recently, most recent first. */
  recent: string[];
  profiles: AppProfiles;
  /** Names of the saved lightings. */
  presets: string[];
  /** When each rule last gave the mouse its profile since PeriHub started, by its app in lowercase. */
  activated?: Record<string, number>;
  /** The apps with an icon the user chose, in lowercase. */
  custom_icons?: string[];
}

export interface InstalledGame {
  name: string;
  /** "Steam", "Epic", "Lutris" or "Heroic"; empty when no launcher lists it. */
  launcher: string;
  /** Executable name on Windows, window class on Linux. */
  app: string;
  /** False when the app is a best guess that may need correcting. */
  certain: boolean;
  /** Why it is not certain. */
  note: string | null;
  kind: AppKind;
  /** The program's file, when it is known: two programs may share the name in `app`. */
  exe: string | null;
  /** The game's folder, when it is known. */
  folder: string | null;
}

export type GsiGame = "cs2" | "dota2";
export type LightingGame = GsiGame | "game_sense";
export type LightingEvent =
  | "damage"
  | "flashbang"
  | "bomb"
  | "defused"
  | "exploded"
  | "won"
  | "lost"
  | "dead"
  | "armor_broken"
  | "burning"
  | "smoked"
  | "freeze_time"
  | "round_start"
  | "reloading"
  | "low_ammo"
  | "low_mana"
  | "ultimate_ready"
  | "respawned"
  | "roshan"
  | "day_night";

export interface GameLightingConfig {
  enabled: boolean;
  cs2: boolean;
  dota2: boolean;
  gamesense: string;
  /** Let every game that speaks GameSense talk to PeriHub (off by default, and only without SteelSeries GG). */
  gamesense_all: boolean;
  port: number;
  devices: string[];
  events: { health_bar: boolean } & Record<LightingEvent, { enabled: boolean; color: Rgb }>;
}

export type GgState = "absent" | "installed" | "running";

export interface GameLightingDevice {
  key: string;
  label: string;
  brand: string;
  experimental: boolean;
}

export interface GameLightingStatus {
  listening: number | null;
  error: string | null;
  gg: GgState;
  last_game: LightingGame | null;
  last_seen_secs: number | null;
  active: boolean;
  devices: GameLightingDevice[];
  /** GameSense games are let in now: the switch is on and GG is neither installed nor running. */
  gamesense_on: boolean;
  gamesense_games: GameSenseGame[];
  discovery: { files: DiscoveryFile[] };
}

/** A game that spoke GameSense to PeriHub. */
export interface GameSenseGame {
  id: string;
  name: string;
  /** Seconds since its last event, or null when it only registered. */
  last_event_secs: number | null;
  events: number;
  /** The lights show this game now. */
  driving: boolean;
}

/** One place PeriHub's GameSense discovery file (coreProps.json) was put, or was left alone. */
export interface DiscoveryFile {
  path: string;
  state: "written" | "removed" | "foreign" | "failed";
  error: string | null;
}

export interface GameLightingInfo {
  config: GameLightingConfig;
  status: GameLightingStatus;
  plans: {
    game: GsiGame;
    file: string | null;
    state: "missing" | "current" | "outdated" | "foreign";
    text: string | null;
  }[];
}

export type KeyBinding =
  | { type: "key"; usage: number }
  | { type: "function"; code: number; param: number }
  | { type: "none" }
  | { type: "raw"; bytes: number[] };

export interface Keymap {
  normal: Record<string, KeyBinding>;
  steelseries: Record<string, KeyBinding>;
}

export interface KeyInfo {
  usage: number;
  name: string;
}

export interface KeyCatalog {
  targets: KeyInfo[];
  sources: number[];
}

export type SpecialFunction =
  | "tilt_left"
  | "tilt_right"
  | "dpi_up"
  | "dpi_down"
  | "dpi_cycle"
  | "dpi_default"
  | "dpi_shift"
  | "profile_next"
  | "profile_prev"
  | "profile_cycle"
  | "g_shift"
  | "no_action"
  | "battery_status"
  | "mode_switch"
  | "host_switch"
  | "scroll_down"
  | "scroll_up";

/** One command of a macro. `key` is 0 when only modifiers are pressed; mouse `buttons` is a bit mask. */
export type MacroStep =
  | { type: "key_down"; modifiers: number; key: number }
  | { type: "key_up"; modifiers: number; key: number }
  | { type: "mouse_down"; buttons: number }
  | { type: "mouse_up"; buttons: number }
  | { type: "consumer_down"; usage: number }
  | { type: "consumer_up"; usage: number }
  /** Wheel notches: positive scrolls up. */
  | { type: "wheel"; amount: number }
  | { type: "delay"; ms: number }
  | { type: "noop" };

/** A step of a macro run by PeriHub: the device steps plus typing text and opening a website or program. */
export type SoftStep =
  MacroStep | { type: "text"; text: string } | { type: "open"; target: string };

/** once; repeat a number of times; toggle: again and again until the button is pressed again. */
export type SoftMode =
  { type: "once" } | { type: "repeat"; times: number } | { type: "toggle" };

/** Macro run by PeriHub; the buttons that start it send `key` (F19, F24, F13–F18). Key 0: new. */
export interface SoftwareMacro {
  key: number;
  name: string;
  mode: SoftMode;
  steps: SoftStep[];
}

export interface SoftMacrosInfo {
  macros: SoftwareMacro[];
  /** Whether PeriHub can simulate a keyboard and a mouse, and which macros are running. */
  status: {
    available: boolean;
    error: string | null;
    running: number[];
    /** PeriHub reads the keyboard's keys, because one of them starts a macro. */
    keyboard_read: boolean;
    /** A keyboard key starts a macro, but its keys cannot be read (Linux: permission missing). */
    keyboard_error: string | null;
  };
  /** Trigger keys not used yet. */
  free_keys: number[];
  /** Linux: PeriHub's optional /dev/uinput rule is installed / can be installed. */
  rule_installed: boolean;
  rule_supported: boolean;
}

/** once: when pressed. sequence: `press` when pressed, `release` when released. while_held: again
 * and again while held. forever: until the profile changes (read only, PeriHub does not write it). */
export type MacroKind = "once" | "sequence" | "while_held" | "forever";

export interface Macro {
  kind: MacroKind;
  press: MacroStep[];
  release: MacroStep[];
}

export type ButtonAction =
  | { type: "mouse"; button: number }
  | { type: "key"; modifiers: number; key: number }
  | { type: "consumer"; usage: number }
  | { type: "special"; function: SpecialFunction }
  | { type: "disabled" }
  /** Macro in the mouse's memory; `content` is null if PeriHub cannot read it. A new or changed
   * macro gets its place in memory when the profile is saved (sector 0 = not placed yet). */
  | { type: "macro"; sector: number; offset: number; content: Macro | null }
  | { type: "raw"; bytes: number[] };

export type LedEffect =
  | { mode: "off" }
  | { mode: "fixed"; color: Rgb }
  | { mode: "breathing"; color: Rgb; period_ms: number; brightness: number }
  | { mode: "cycle"; period_ms: number; brightness: number }
  /** These three have no settings: only profile format 10 holds them (see `LedZone.saved_effects`). */
  | { mode: "wave" }
  | { mode: "pulsar_point" }
  | { mode: "neutron_null" }
  | { mode: "raw"; bytes: number[] };

export interface ProfileSettings {
  report_rate_ms: number;
  /** Polling rate in Hz, for memory formats that go above 1000 Hz (format 7); then `report_rate_ms` is 0 above 1000 Hz. */
  report_rate_hz?: number;
  dpi_levels: number[];
  default_dpi_index: number;
  shift_dpi_index: number;
  buttons: ButtonAction[];
  gshift_buttons: ButtonAction[];
  leds: LedEffect[];
}

export interface MouseProfile {
  number: number;
  enabled: boolean;
  settings: ProfileSettings;
}

export interface Battery {
  percent: number;
  /** Worked out from the voltage or a coarse level: the mouse reports no percentage. */
  estimated: boolean;
  state: "discharging" | "charging" | "full";
}

/** What changes without PeriHub: active profile and DPI (the mouse's buttons), the battery. */
export interface MouseLive {
  active_profile: number;
  active_dpi_index: number;
  current_dpi: number;
  battery: Battery | null;
}

export interface MouseState {
  active_profile: number;
  active_dpi_index: number;
  current_dpi: number;
  profiles: MouseProfile[];
  /** Bytes free for new macros in the mouse's memory. */
  macro_space: number;
  /** With "factory" the mouse uses its factory profiles, which are then the ones in `profiles`. */
  profile_list: ProfileList;
}

/**
 * The list in the mouse's memory that says which profiles it uses: its own, none yet (nothing was
 * ever saved to the mouse, which uses its factory profiles), or one whose checksum does not match.
 */
export type ProfileList = "own" | "factory" | "damaged";

export interface LedZone {
  /** The zone's number in the feature that reported it. */
  index: number;
  location: number;
  effects: number[];
  /** 0x8070 (colour LED effects), whose zones PeriHub previews, or 0x8071 (RGB effects), which it only reads. */
  feature: number;
  /** The LED slot of the onboard profile that holds the zone's effect, or null when PeriHub does not know it. */
  slot: number | null;
  /** Effects a profile can hold for the zone although the mouse does not list them in `effects`. */
  saved_effects?: number[];
}

/** A light without colour that a mouse reports through 0x1300 (LED software control): PeriHub only reads it. */
export interface SwLed {
  index: number;
  /** 1 battery, 2 DPI, 3 profile, 4 logo, 5 cosmetic (the numbers libratbag names). */
  kind: number;
  /** How many LEDs the group has. */
  count: number;
  /** The modes it can show: 0x01 off, 0x02 on, 0x04 blink, 0x08 travel, 0x10 ramp up, 0x20 ramp down, 0x40 heartbeat, 0x80 breathing. */
  modes: number;
  /** The mode it showed when PeriHub asked (one bit of `modes`), or null. */
  mode: number | null;
}

/** The feature whose zones PeriHub previews in the mouse's RAM. */
export const COLOR_LED_EFFECTS = 0x8070;

export interface ReceiverLink {
  /** USB product id of the receiver. */
  receiver_id: number;
  slot: number;
  /** Id the mouse reports through the receiver. */
  wireless_id: number;
}

/** An entry of a Logitech device's HID++ feature table: kind holds the flags (0x80 obsolete, 0x40 hidden, 0x20 engineering). */
export interface HidppFeature {
  id: number;
  kind: number;
  version: number;
}

/** What a PRO X 2 style mouse reports through its extended DPI and polling rate features and
 * format 7 profiles. PeriHub only reads it. */
export interface ExtendedReads {
  /** The Y axis, when it has a range of its own (the X axis is `MouseInfo.dpi`). */
  dpi_y: { min: number; max: number; step: number; list: number[] } | null;
  dpi_now: { x: number; default_x: number; y: number | null; default_y: number | null; lod: number | null } | null;
  rates_wired_hz: number[];
  rates_wireless_hz: number[];
  /** The rate on the connection the mouse is on. */
  rate_now_hz: number | null;
  /** What the mouse sent, as received. */
  raw: string[];
  /** One line for each profile of memory format 7. */
  profiles: string[];
  errors: string[];
}

export interface MouseInfo {
  product_id: number;
  /** Model name from PeriHub's list, e.g. "G502 HERO". */
  model: string;
  /** Name reported by the mouse itself. */
  name: string;
  /** Tested: its memory format (profile format and sector size), or the model itself, was tested on a
   * real mouse. Profiles and DPI levels can be switched, also through a receiver. */
  verified: boolean;
  /** Its memory format can be written but nobody has tested it yet: saves are experimental, and each
   * one is undone unless it is kept. With the cable only. */
  experimental: boolean;
  /** A save that was neither kept nor undone waits for the mouse to be connected with its cable. */
  pending_undo: boolean;
  /** Connected through a LIGHTSPEED receiver instead of its cable. */
  receiver: boolean;
  /** Connected over Bluetooth Low Energy: the id the mouse has there (the G604's `b024`). As through a receiver,
   * a tested memory format is changed and saved to as an experimental feature (issue #43); any other is only read. */
  bluetooth: number | null;
  /** A tester saved to this model over Bluetooth (the G604, issue #43): shown as confirmed, saves stay experimental. */
  bluetooth_confirmed?: boolean;
  /** A tester saved to this model through a LIGHTSPEED receiver: it changes what is said, not the safeguards. */
  receiver_confirmed?: boolean;
  /** Memory format 10 (issue #490), on a model a tester saved to with its USB cable: it changes what is said, not the
   * safeguards. Also set through a receiver, where the mouse is only read. */
  cable_confirmed?: boolean;
  /** Which receiver and slot, for test reports. */
  link: ReceiverLink | null;
  /** Another program left the mouse under software control. */
  host_mode: boolean;
  firmware: { kind: number; name: string; version: string }[];
  dpi: { min: number; max: number; step: number; list: number[] };
  report_rates_ms: number[];
  /** Extended features (0x2202, 0x8061) and format 7 profiles, if the mouse has them. */
  extended?: ExtendedReads | null;
  /** Every request and answer of the reading when PeriHub connected, as a transcript in JSON
   * (docs/replay.md), for test reports. Nothing in it tells the unit apart. */
  transcript?: string;
  led_zones: LedZone[];
  /** The lights without colour (0x1300) of a mouse with no coloured zone, read only. */
  sw_leds?: SwLed[];
  /** The HID++ features the mouse lists, for test reports. */
  features: HidppFeature[];
  /** What the mouse refused to say when it was opened and PeriHub does without: the value above is then empty. */
  read_errors?: string[];
  onboard: {
    memory_model: number;
    profile_format: number;
    macro_format: number;
    profile_count: number;
    rom_profile_count: number;
    button_count: number;
    sector_count: number;
    sector_size: number;
    has_gshift: boolean;
    has_dpi_shift: boolean;
  };
  writable: boolean;
  /** PeriHub knows how to write the memory format the mouse reports (with its USB cable). */
  writable_format: boolean;
  /** PeriHub gives the mouse its onboard profiles back by itself once no other program controls it
   * (models tested as a whole only). */
  switches_back: boolean;
  /** The mouse's profile list when it was connected (MouseState.profile_list is the state now). */
  profile_list: ProfileList;
  /** Enabled profiles (`true`: selectable on the mouse). */
  enabled_profiles?: boolean[];
}

export interface KeyboardInfo {
  name: string;
  firmware: string;
}

/** A connected USB or Bluetooth device PeriHub does not know, for a device request. */
export interface ReportDevice {
  vendor_id: number;
  product_id: number;
  manufacturer: string | null;
  product: string | null;
  bus: "USB" | "Bluetooth";
  /** Interface -1: the system does not say (Bluetooth). */
  collections: { interface: number; usage_page: number; usage: number }[];
  /** The release number (bcdDevice), `null`: not read. */
  release: number | null;
  /** Interfaces of the USB device, HID or not, `null`: not read. */
  usb_interfaces: number | null;
  /** The report descriptor of each interface. */
  descriptors: InterfaceDescriptor[];
  /** The feature reports of the interfaces that declare vendor-defined ones, read only. `null`: not read (yet). */
  feature_reports: InterfaceFeatures[] | null;
}

/** How reading one interface's feature reports went. */
export type FeatureOutcome = "nothing_to_read" | "not_opened" | "read" | "stopped_after_error" | "timed_out";

export interface FeatureReport {
  id: number;
  /** The declared length, with the id byte when the id is not 0. */
  length: number;
  /** What came back, as hex (the first byte is the report id); `null`: no answer. */
  hex: string | null;
}

export interface InterfaceFeatures {
  interface: number;
  outcome: FeatureOutcome;
  reports: FeatureReport[];
}

/** The lengths in bytes of one report id's reports, with the id byte; 0: there is none. */
export interface DescriptorReports {
  id: number;
  input: number;
  output: number;
  feature: number;
}

export interface DescriptorCollection {
  usage_page: number;
  usage: number;
  reports: DescriptorReports[];
}

export interface InterfaceDescriptor {
  interface: number;
  /** In hex, `null`: not read. */
  hex: string | null;
  /** Report ids and lengths, `null`: not read or not understood. */
  collections: DescriptorCollection[] | null;
}

/** A Logitech mouse PeriHub recognized and could not open, for its test report (issue #379). */
export interface UnopenedMouse {
  product_id: number;
  /** Model name from PeriHub's list. */
  model: string;
  /** The id it has over Bluetooth, when it is connected that way. */
  bluetooth: number | null;
  /** Which receiver and slot, when it is behind one. */
  link: ReceiverLink | null;
  /** The error as it came, without the step and the request. */
  error: string;
  /** What PeriHub was doing: "reading the profile list". */
  step: string;
  /** The request that failed, if it was one: "0x8100 function 5". */
  request: string | null;
  /** Every request and answer up to the failure, as MouseInfo.transcript. Empty: nothing was recorded. */
  transcript: string;
  /** The whole message, as in `mouse_error`. */
  message: string;
}

export interface DeviceStatus {
  keyboard: KeyboardInfo | null;
  mouse: MouseInfo | null;
  keyboard_error: string | null;
  mouse_error: string | null;
  /** Connected mice PeriHub recognized and could not open. */
  mouse_unopened?: UnopenedMouse[];
  /** A wireless mouse paired with a connected receiver but turned off or asleep. */
  mouse_asleep: string | null;
  /** A keyboard PeriHub recognizes but does not support yet, such as "SteelSeries Apex 3". */
  unsupported_keyboard: string | null;
  /** Running programs that take control of the devices, such as "Logitech G HUB". */
  conflicts: string[];
  /** A Logitech G300. */
  g300: G300Info | null;
  g300_error: string | null;
  /** Corsair mice and keyboards (experimental support). */
  corsair: CorsairInfo[];
  corsair_error: string | null;
  /** Mice and keyboards of other brands, from published protocol documentation (experimental). */
  peripherals: PeripheralInfo[];
  peripheral_error: string | null;
  /** Keyboards with QMK firmware found by their raw HID channel, open or not. */
  qmk: QmkKeyboard[];
  /** Connected Logitech receivers (LIGHTSPEED, Logi Bolt and Unifying). */
  receivers: ReceiverReport[];
  /** Running programs that set Logitech devices' settings themselves, such as "Solaar". */
  logitech_programs: string[];
  /** PeriHub runs as a Flatpak and cannot see the other programs running. */
  sandboxed: boolean;
  /** The first detection pass is over: until then empty lists mean "not looked at yet", not "nothing there". */
  scanned: boolean;
  /** The kinds of device PeriHub is used with: one that is off is not opened, nor in the lists above. */
  uses?: DeviceUses;
}

export interface DeviceUses {
  mouse: boolean;
  keyboard: boolean;
}

/** A device paired with a receiver that PeriHub does not support yet, as far as it could be read. */
export interface UnsupportedReceiverDevice {
  slot: number;
  name: string | null;
  /** HID++ 0x0005 function 2: 0 keyboard, 1 remote control, 2 numpad, 3 mouse, 4 touchpad, 5 trackball,
   * 6 presenter, 7 receiver; newer devices may report other values. */
  kind: number | null;
  /** HID++ version, such as "4.5". */
  protocol: string;
  /** The id it reports through a LIGHTSPEED receiver, if it lists one. */
  wireless_id: number | null;
  /** HID++ 0x0003 function 0 as read, in hex, with the unit id left out ("xx"). */
  device_info: string | null;
  firmware: string[];
  /** Its HID++ feature table. */
  features: HidppFeature[];
  /** The DPI it accepts (0x2201), if it has that feature. */
  dpi: { min: number; max: number; step: number; list: number[] } | null;
  /** The DPI of its X axis (0x2202), if it has that instead of 0x2201. */
  dpi_extended?: { min: number; max: number; step: number; list: number[] } | null;
  /** The polling rates it offers, in milliseconds (0x8060). */
  report_rates_ms: number[];
  /** The polling rates it offers through the receiver, in Hz (0x8061). */
  report_rates_hz?: number[];
  /** Its onboard profile memory (0x8100), if it has one. */
  onboard: MouseInfo["onboard"] | null;
  /** Its lighting (0x8040, 0x8071, 0x8081, 0x4540), if it has one of those features. */
  lighting: HidppLighting | null;
  /** The zones of the older lighting feature (0x8070), with the effects each offers. */
  led_zones: LedZone[];
  /** The sensor resolution of an older office mouse (0x2200), with the answer as it came. */
  pointer?: { dpi: number; reply: string } | null;
  /** The scroll wheel of an older office mouse (0x2100), with the answer as it came. */
  scrolling?: { ratchets_per_turn: number; lines_per_step: number; reply: string } | null;
  /** Its battery when it was read, if it has a battery feature. */
  battery: Battery | null;
  /** The battery feature's reply as it came, such as "1004: 50 04 00 00". */
  battery_reply: string | null;
  /** PeriHub only reads it: a device on its own USB connection nobody has tested yet, or one behind a
   * receiver PeriHub only reads (the Nano receiver). */
  read_only: boolean;
  read_errors: string[];
  /** A keyboard's layout code (0x4540), if it has that feature. */
  layout?: DeviceLayout | null;
  /** The computers it can switch between (Easy-Switch, 0x1814), if it has that feature. */
  easy_switch?: { hosts: number; current: number } | null;
  /** Its backlight (0x1982), if it has that feature: what it reported when PeriHub connected. */
  backlight?: {
    enabled: boolean;
    automatic: boolean;
    temporary: boolean;
    permanent: boolean;
    /** Bits 3 and 4 of its options byte. */
    mode: number;
    level: number;
    /** How many levels, from version 3 of the feature on. */
    levels: number | null;
    hands_out_s: number;
    hands_in_s: number;
    powered_s: number;
  } | null;
  /** Every request and answer of the reading when PeriHub connected, as a transcript in JSON
   * (docs/replay.md), for test reports. Nothing in it tells the unit apart. */
  transcript?: string;
}

/** What PeriHub read of a Logitech device's lighting, by its features. Read only. */
export interface HidppLighting {
  brightness: { min: number; max: number; steps: number; on_off: boolean } | null;
  effects: {
    zones: {
      index: number;
      /** 1 primary, 2 logo, 3 left side, 4 right side, 5 combined, 6 to 11 primary 1 to 6. */
      location: number;
      effects: { index: number; id: number; caps: number; period_ms: number }[];
    }[];
    startup: { enabled: boolean; colors: [string, string] } | null;
    shutdown: { enabled: boolean; colors: [string, string] } | null;
    idle_s: number | null;
    sleep_s: number | null;
  } | null;
  /** The ids of the keys whose colour can be set one by one (0x8081). */
  keys: number[];
  /** The layout the keyboard reports (0x4540): 1 ANSI, 2 ISO and others. */
  layout: number | null;
  /** Every reply as it came, for test reports. */
  raw: string[];
  errors: string[];
}

/** What a keyboard keeps of its lighting in its own memory (0x8071 functions 3 and 7); as a change, the fields that are
 * null are left alone. Timers are in seconds, 65535 for never. */
export interface LightMemory {
  startup?: { enabled: boolean; colors: [string, string] } | null;
  shutdown?: { enabled: boolean; colors: [string, string] } | null;
  idle_s?: number | null;
  sleep_s?: number | null;
}

/** What it keeps now, and whether a save waits to be kept or undone. */
export interface LightMemoryLive {
  current: LightMemory;
  pending_undo: boolean;
}

/** A connected Logitech receiver, for the test report that helps support what is paired with it. */
/** What changes while a device PeriHub knows by its features is in use. */
export interface LogitechLive {
  battery: Battery | null;
  /** The DPI it uses now, if it has adjustable DPI. */
  dpi: number | null;
  /** The DPI PeriHub sets every time the device connects, if one was chosen. */
  saved_dpi: number | null;
  /** Its lighting as it is now: brightness, lights on, and who drives them (0 the device, 3 a program). */
  lighting: { brightness: number | null; on: boolean | null; control: number | null } | null;
  /** While PeriHub drives a keyboard's lights (host mode): what it shows, and how it went. */
  host: LightsHost | null;
  /** Why PeriHub gave the lights back on its own, if it did. */
  gave_back: string | null;
  /** The last look shown on the keyboard, kept in PeriHub's settings: the editor starts from it. */
  saved_look: LightsLook | null;
  /** How host mode went this session, across give-backs and reconnections, once PeriHub took the lights. */
  host_log: LightsLog | null;
  /** PeriHub takes the lights with the saved look every time the keyboard connects, at every start too. */
  drive_at_start: boolean;
  /** Why PeriHub does not drive them now although it should, such as G HUB running. */
  waiting: string | null;
  /** What a keyboard keeps of its lighting in its own memory, when PeriHub can save it (experimental). */
  light_memory?: LightMemoryLive | null;
  /** The G keys, M keys and MR key of a keyboard that has them (0x8010). */
  gkeys?: GKeysLive | null;
  /** What a keyboard keeps in its onboard profiles, read once (read only), for the test report. */
  memory?: KeyboardMemory | null;
  /** Its wheels, buttons and Easy-Switch, if it has those features (HID++ 0x2110, 0x2121, 0x2150, 0x1b04, 0x1814). */
  controls?: MouseControls | null;
  /** PeriHub may change its wheels and buttons (experimental). */
  controls_changeable?: boolean;
  /** Of those, only the Fn key swap: an office keyboard. */
  fn_keys_only?: boolean;
  /** What PeriHub sets on its wheels and buttons every time it connects. */
  saved_controls?: ControlsWanted;
  actions_changeable?: boolean;
  software_buttons?: number[];
  taken_buttons?: number[];
  buttons_waiting?: string | null;
  controls_error?: string | null;
  restore_available?: boolean;
}

/** What the G keys, M keys and MR key run, by software macro trigger key (0: nothing). */
export interface GKeySettings {
  /** PeriHub gets the keys while it runs. */
  enabled: boolean;
  /** For each M key (one set without M keys), the macro of each G key. */
  banks: number[][];
  mr: number;
}

export interface GKeysLive {
  info: { g_keys: number; m_keys: number; mr: boolean };
  settings: GKeySettings;
  /** PeriHub gets the keys now. */
  active: boolean;
  /** The set in use, from 1 (the M key lit). */
  bank: number;
  presses: number;
  /** The last key pressed, such as "G2 (M1)". */
  last: string | null;
  /** Why PeriHub does not get them now although it should, such as G HUB running. */
  waiting: string | null;
}

/** A keyboard's onboard profiles as read (0x8100), in hex. */
export interface KeyboardMemory {
  /** 1 its onboard profiles, 2 a program. */
  mode: number;
  active: string;
  factory_list: boolean;
  list: string[];
  profile: { sector: number; crc_ok: boolean; buttons: string[]; leds: string[] } | null;
}

/** A button or key of HID++ 0x1b04. */
export interface MouseControl {
  /** Control id, such as 0x53 for Back. */
  cid: number;
  task: number;
  /** 0x10 reprogrammable, 0x20 divertable, 0x80 virtual… */
  flags: number;
  position: number;
  group: number;
  group_mask: number;
  /** The control whose action it does now: its own id when it is not remapped. */
  mapped_to: number;
  /** 0x01 diverted, 0x04 persistently diverted, 0x10 raw XY diverted (set by another program); null: not read. */
  reporting: number | null;
  /** What it can be remapped to, its own id first; empty when it cannot be. */
  targets: number[];
}

/** The wheels, buttons and Easy-Switch of a Logitech device PeriHub knows by its features. */
export interface MouseControls {
  /** 0x2110: free spin or ratchet, and the speed past which a ratcheted wheel spins freely (255: never). */
  smartshift: { free_spin: boolean; threshold: number; default_threshold: number; enhanced?: boolean } | null;
  hires_wheel: {
    multiplier: number;
    has_invert: boolean;
    has_ratchet_switch: boolean;
    high_resolution: boolean;
    inverted: boolean;
    /** Another program takes the wheel's movement. */
    diverted: boolean;
    ratchet: boolean | null;
  } | null;
  thumbwheel: { diverted: boolean; inverted: boolean } | null;
  controls: MouseControl[];
  /** The older high-resolution scrolling switch (0x2120) of office mice. */
  hires_scrolling?: boolean | null;
  /** The Fn key swap (0x40a0, 0x40a2 or 0x40a3): media_first when F1–F12 do their media actions without Fn. */
  fn_swap?: { media_first: boolean; feature: number; host?: number | null } | null;
  /** A keyboard's version 4 backlight (0x1982) PeriHub can change; levels from 0 to levels - 1. */
  backlight?: { on: boolean; level: number; levels: number } | null;
  /** Every reply as it came, for test reports. */
  replies: string[];
  read_errors: string[];
  /** The same for `hires_scrolling`, `fn_swap` and `backlight`, which block nothing else. */
  office_errors?: string[];
}

/** What PeriHub sets on a device's wheels and buttons every time it connects; null: the device's own. */
export interface ControlsWanted {
  smartshift: { free_spin: boolean; threshold: number } | null;
  high_resolution: boolean | null;
  wheel_inverted: boolean | null;
  thumb_inverted: boolean | null;
  remaps: { control: number; to: number }[];
  hires_scrolling?: boolean | null;
  fn_media_first?: boolean | null;
  /** What the Fn key swap was before PeriHub first changed it, for "back to its own". */
  fn_original?: boolean | null;
  /** The same for the backlight. */
  backlight_original?: { on: boolean; level: number } | null;
  /** The same for the wheels and the remappings kept here, for "back to its own". */
  originals?: Partial<Pick<ControlsWanted, "smartshift" | "high_resolution" | "wheel_inverted" | "thumb_inverted" | "remaps" | "hires_scrolling">>;
  actions?: ButtonRule[];
}

export type SoftwareButtonAction =
  | { type: "keys"; modifiers: number; key: number }
  | { type: "mouse"; buttons: number }
  | { type: "media"; usage: number }
  | { type: "dpi_shift"; dpi: number }
  | { type: "dpi_cycle"; values: number[] }
  | { type: "nothing" }
  /** Thumb wheel only (control 0x2150): one notch every `step` units of rotation. */
  | { type: "horizontal_scroll"; step: number }
  | { type: "zoom"; step: number }
  | { type: "volume"; step: number };

export interface ButtonRule {
  control: number;
  app: string | null;
  gesture: "up" | "down" | "left" | "right" | "tap" | null;
  action: SoftwareButtonAction;
}

/** One change of a wheel or a button, as the core takes it. */
export type ControlChange =
  | { kind: "smart_shift"; free_spin: boolean; threshold: number }
  | { kind: "hires_wheel"; high_resolution: boolean; inverted: boolean }
  | { kind: "thumbwheel"; inverted: boolean }
  | { kind: "remap"; control: number; to: number }
  | { kind: "hires_scrolling"; on: boolean }
  | { kind: "fn_swap"; media_first: boolean }
  | { kind: "backlight"; on: boolean; level: number };

export interface LightsLog {
  taken: number;
  /** Taken again when the keyboard connected again. */
  on_connect: number;
  given_back: number;
  /** Why the last time ("asked" when the user did). */
  last_reason: string | null;
  timeouts: number;
  idle_events: number;
  active_events: number;
  retaken: number;
  shown: number;
  /** Looks that needed the lights given back and taken again (leaving a wave to the centre). */
  resets: number;
}

/** What one lighting zone of a Logitech keyboard shows (0x8071). */
export interface ZoneLook {
  zone: number;
  /** The effect's id, such as 1 for a fixed colour. */
  effect: number;
  color: string | null;
  period_ms: number | null;
  /** For a wave: 1 horizontal, 2 vertical, 3 centre out, 6 reverse horizontal, 7 reverse vertical, 8 centre in. */
  direction: number | null;
}

/** What PeriHub shows on a Logitech keyboard whose lights it drives: effects by zone, and a colour per key. */
export interface LightsLook {
  zones: ZoneLook[];
  keys: [number, string][];
}

export interface LightsHost {
  look: LightsLook;
  /** Full lights, dimmed because nobody uses the keyboard, or off. */
  power: "full" | "dimmed" | "off";
  idle_events: number;
  active_events: number;
  /** Times the keyboard was found back on its own lighting, and taken again. */
  retaken: number;
  shown: number;
  resets: number;
}

/** A keyboard with QMK firmware, found by its raw HID channel (usage page 0xFF60). */
export interface QmkKeyboard {
  /** "vvvv:pppp", as in the peripherals. */
  key: string;
  vendor_id: number;
  product_id: number;
  brand: string;
  name: string;
  /** Vial firmware, by its serial number: read without asking. */
  vial: boolean;
  /** PeriHub may open it: a Vial keyboard, or one turned on as a VIA keyboard. */
  enabled: boolean;
  /** Open now, with a page of its own. */
  open: boolean;
  /** The system refused to open it: on Linux, no rule opens its raw HID channel. */
  denied: boolean;
}

/** Linux: the optional udev rule that opens the raw HID channel of the QMK keyboards allowed. */
export interface QmkAccess {
  /** The keyboards ("vvvv:pppp") the rule opens. */
  allowed: string[];
  /** Linux: the rule is needed, and PeriHub can install it. */
  supported: boolean;
  /** Commands for a terminal, by keyboard, when the password window cannot be shown. */
  manual_install: [string, string][];
  manual_remove: string;
}

/** Linux: the optional udev rule that opens the Unifying receivers (see 73-perihub-unifying.rules). */
export interface UnifyingAccess {
  rule_installed: boolean;
  /** The rule can be installed from PeriHub (Linux only). */
  supported: boolean;
  /** Commands to run in a terminal if the password window cannot be shown. */
  manual_install: string;
  manual_remove: string;
}

export interface ReceiverReport {
  product_id: number;
  /** "LIGHTSPEED receiver", "Logi Bolt receiver" or "Unifying receiver". */
  name: string;
  /** Its HID collections, such as "interface 2, usage page ff00, usage 0002". */
  collections: string[];
  /** A Logi Bolt receiver: nothing paired with it is supported yet. */
  bolt: boolean;
  /** A Unifying receiver: nothing paired with it is supported yet, and on Linux PeriHub's udev rule
   * does not open it. */
  unifying: boolean;
  /** PeriHub found the collection it talks to the paired devices through. */
  reachable: boolean;
  /** The system refused to open it (on Linux, no udev rule gives access to it). */
  denied: boolean;
  /** Slots whose device PeriHub has open by its features: its DPI can be read and changed now. */
  open_slots: number[];
  /** What each of its slots answered the last time PeriHub asked, or why it could not ask. */
  slots: string[];
  /** Paired devices that answer and that PeriHub does not support yet. */
  unsupported: UnsupportedReceiverDevice[];
  /** Paired devices that answer and that PeriHub could not open: "slot 1: " and what went wrong. */
  unopened?: string[];
  /** Not a receiver: a device on its own USB connection. `name` says how it connects ("USB cable"),
   * `slots` what its HID++ collections answered, and `unsupported` holds the device itself (its "slot"
   * is the HID++ device index). */
  direct: boolean;
  /** For a device on its own connection: the report descriptors of its interfaces (Linux, read from sysfs without
   * opening the node), one line each: the top-level collections, then the bytes in hex. */
  descriptors?: string[];
}

export type G300Button =
  | { type: "none" }
  | { type: "mouse"; button: number }
  | {
      type:
        | "dpi_up"
        | "dpi_down"
        | "dpi_cycle"
        | "profile_cycle"
        | "dpi_shift"
        | "dpi_default";
    }
  | { type: "key"; modifiers: number; key: number }
  | { type: "unknown"; code: number; modifiers: number; key: number };

export interface G300Profile {
  number: number;
  /** "#rrggbb": the G300's light is on or off per channel. */
  color: string;
  report_rate_hz: number | null;
  dpi_levels: number[];
  default_level: number | null;
  /** DPI while the DPI shift button is held; null when the shift is off. */
  shift_dpi: number | null;
  /** Byte 7 as read: the shift DPI / 250, and bit 0x40 when the shift is off. */
  shift_byte: number;
  buttons: G300Button[];
  raw: string;
}

/** What can be changed in a G300 profile. */
export interface G300Settings {
  /** "#rrggbb", each channel 00 or ff. */
  color: string;
  report_rate_hz: number;
  /** Four levels, 250 to 2500 DPI in steps of 250. */
  dpi_levels: number[];
  default_level: number;
  shift_dpi: number | null;
  /** Nine buttons; the left and right ones keep what they have. */
  buttons: G300Button[];
}

export interface G300Info {
  product_id: number;
  model: string;
  active_profile: number;
  active_level: number;
  profiles: G300Profile[];
  active_raw: string;
  /** The profiles can be saved. */
  editable: boolean;
  /** A save was neither kept nor undone, and this read-only connection could not undo it. */
  pending_undo: boolean;
}

/** The settings PeriHub shows and changes on a device of another brand. */
export interface PeripheralSettings {
  dpi_levels: number[];
  polling_hz: number | null;
  /** Other settings with a few values, by id (see PeripheralChoice). */
  options: Record<string, number>;
  leds: PeripheralLed[];
  /** A keyboard's colours per LED, "#rrggbb", in its LED order (see PeripheralLimits.key_colors); left out where
   * they are not read. */
  key_colors?: string[];
  /** What each entry of a keyboard's key table does, in the table's order; left out where it is not read. */
  keys?: KeyAction[];
}

/** What an entry of a keyboard's key table does (the core's peripheral::KeyAction). */
export type KeyAction =
  /** A key by its HID usage; usage 0: the key does nothing. */
  | { type: "key"; usage: number }
  /** A modifier by its bit: 0x01 left Ctrl, 0x02 left Shift, 0x04 left Alt, 0x08 left Win, 0x10… the right ones. */
  | { type: "modifier"; bit: number }
  | { type: "media"; usage: number }
  /** Never changed. */
  | { type: "fn" }
  /** An entry no source describes, as read: never changed. */
  | { type: "other"; bytes: number[] };

export interface PeripheralLed {
  /** The device's own mode number. */
  mode: number;
  /** Percent, where the device has a brightness. */
  brightness: number | null;
  /** "#rrggbb". */
  color: string;
}

export interface PeripheralChoice {
  id: string;
  label: string;
  /** Stored value and how it reads. */
  values: [number, string][];
}

/** What may be changed: something missing is shown but not changed. */
export interface PeripheralLimits {
  dpi: { min: number; max: number; step: number } | null;
  /** Empty: the polling rate is not changed. */
  polling_hz: number[];
  options: PeripheralChoice[];
  leds: {
    name: string;
    modes: [number, string][];
    brightness_step: number | null;
    color: boolean;
  }[];
  /** The colours per key may be changed: LED i is in row i / columns, column i % columns. */
  key_colors?: {
    columns: number;
    /** The key at each LED where a source names it. */
    keys: (KeyAction | null)[];
    /** Where those names come from and what they are worth, shown with them. */
    note: string;
    /** The LED map the names come from, on keyboards that have several to choose from (EVision). */
    map?: LedMapInfo;
    /** The lighting mode that shows the colours (to light one LED alone). */
    show_mode?: number;
  };
  /** Entries of the key table may be changed. */
  keys?: {
    /** What each entry held when PeriHub first read the keyboard, which names the key; null: never changed. */
    factory: (KeyAction | null)[];
    /** What a key may be set to. */
    actions: KeyAction[];
  };
}

/** One effect of an "effect" setting, and what it takes. */
export interface EffectSpec {
  name: string;
  /** How many colours: none, one or two. */
  colors: number;
  /** The speeds it takes, by the device's number and a name; empty: no speed. */
  speeds: [number, string][];
}

/** A setting of a device that cannot report it: PeriHub sends it, one at a time. */
export interface BlindSetting {
  id: string;
  label: string;
  kind:
    | { type: "choice"; values: string[] }
    | { type: "color" }
    | { type: "range"; min: number; max: number; step: number }
    | {
        type: "dpi";
        min: number;
        max: number;
        step: number;
        max_presets: number;
      }
    | { type: "effect"; effects: EffectSpec[] };
  /** What PeriHub last sent since the device was connected; for a remembered setting, in any session. */
  last: BlindValue | null;
  /** The device keeps this setting in its memory and cannot report it: PeriHub remembers what it sent, to put it back. */
  remembered?: boolean;
  /** What PeriHub sent before `last`: what "Put back" sends again. Null before PeriHub's second change. */
  previous?: BlindValue | null;
}

/** An effect as chosen: its name, its colours and its speed. */
export interface EffectValue {
  name: string;
  colors: string[];
  speed: number | null;
}

export type BlindValue =
  | { type: "choice"; value: string }
  | { type: "color"; value: string }
  | { type: "number"; value: number }
  | { type: "dpi"; value: number[] }
  | { type: "effect"; value: EffectValue };

/** An LED map (the core's ledmap::LedMap, docs/led-maps.md): the key under each LED of a keyboard. */
export type LedKey = number | "fn";
export type LedMapSize = "60" | "65" | "75" | "tkl" | "96" | "100";
export type LedMapLayout = "ansi" | "iso" | "jis" | "abnt" | "mixed";
export interface LedMap {
  format: number;
  family: string;
  id: string;
  name: string;
  size: LedMapSize;
  layout: LedMapLayout;
  /** USB ids ("vvvv:pppp") it is meant for; empty: any keyboard of the family. */
  controllers: string[];
  verified: boolean;
  notes: string;
  columns: number;
  /** The rows of the LED matrix, top to bottom: a HID usage, 0 for no key, or "fn". */
  keys: LedKey[][];
}
/** A map without its keys. */
export interface LedMapInfo {
  id: string;
  name: string;
  size: LedMapSize;
  layout: LedMapLayout;
  verified: boolean;
  /** One of the user's own maps. */
  user: boolean;
  /** The user picked it for this keyboard. */
  chosen: boolean;
}
export interface LedMapChoices {
  family: string;
  maps: (LedMapInfo & { fits: boolean })[];
  /** What the user picked for this keyboard; null: the default. */
  selected: string | null;
  /** The map in use. */
  effective: string;
}

export interface PeripheralInfo {
  /** "vvvv:pppp". */
  key: string;
  vendor_id: number;
  product_id: number;
  brand: string;
  model: string;
  kind: "mouse" | "keyboard";
  /** Where PeriHub knows the protocol from, e.g. "libratbag (MIT)". */
  source: string;
  /** A tester confirmed this model on real hardware (the core's confirmed.rs). */
  tested: boolean;
  profiles: number;
  firmware: string | null;
  battery: { level: number; charging: boolean } | null;
  /** From 1. */
  active_profile: number | null;
  active_dpi: number | null;
  /** The device can report its settings; if not, `blind` lists what PeriHub can send. */
  readable: boolean;
  settings: PeripheralSettings;
  limits: PeripheralLimits;
  buttons: { name: string; action: string }[];
  /** Other things read and shown as they are, such as what a profile stores: label and value. */
  details: [string, string][];
  blind: BlindSetting[];
  /** The ids of the blind settings PeriHub sent since the device was connected, the last one sent at the end (one
   * entry per id). Missing in an older reading. */
  blind_order?: string[];
  /** Changes may be tried: PeriHub's app, and everything read looked as documented. */
  editable: boolean;
  /** The device can store its settings in its memory. */
  can_save: boolean;
  /** `can_save` covers only a separate memory-only setting (such as a keyboard's startup effect), not DPI, brightness or polling rate. */
  save_partial?: boolean;
  /** Every change stays in the device's memory by itself: only Save to memory is offered. */
  changes_stay: boolean;
  /** Something did not look as documented: nothing is changed on it. */
  problem: string | null;
  /** A change was neither kept nor undone, and could not be undone on this connection. */
  pending_undo: boolean;
  /** Requests and answers of the last reading, cut short, for the backups. */
  raw: string[];
  /** What PeriHub sent that changed something, and how the device answered each, newest last, for test reports. */
  sent?: string[];
  /** Every request and answer in full, as a transcript in JSON (docs/replay.md), for test reports:
   * the first reading and the latest one. Nothing in it tells the unit apart. */
  transcript?: string;
  /** A keyboard's physical layout, when its protocol has a read for it. */
  layout?: DeviceLayout | null;
  /** Sending a setting takes the device over, and it could stop typing meanwhile: the page asks for the No warranty
   * box first, and then whether it still works. */
  takes_over?: boolean;
  /** PeriHub has taken the device over and not given it back. */
  taken_over?: boolean;
  /** PeriHub has just taken the device over, and gives it back in seconds unless the user keeps it. */
  on_trial?: boolean;
}

export interface CorsairInfo {
  product_id: number;
  model: string;
  kind: "mouse" | "keyboard";
  /** A tester confirmed this model on real hardware (the core's confirmed.rs). */
  tested: boolean;
  /** PeriHub only reads this model: its lighting is not offered. */
  read_only?: boolean;
  /** Connected through its wireless receiver: the receiver's USB product id. */
  receiver: number | null;
  leds: number;
  firmware: string | null;
  /** 1 = hardware (its own settings), 2 = software (a program drives it), as read at connection. */
  mode: number | null;
  polling_hz: number | null;
  dpi: number | null;
  /** Behind a receiver: the battery level in percent, as read at connection. */
  battery?: number | null;
  /** What could not be read. */
  read_errors: string[];
  /** The colour shown on every LED while experimental lighting is on ("#rrggbb"). */
  lighting: string | null;
  /** Documented DPI range when experimental DPI changes are available on this mouse. */
  dpi_limits?: { min: number; max: number; step: number } | null;
  /** Documented USB-cable polling rates in Hz when experimental polling rate changes are available. */
  polling_rates_hz?: number[];
  /** An experimental DPI or polling rate change is counting down to undo unless kept. */
  on_trial?: boolean;
  /** Which experimental setting is currently on trial. */
  trial_setting?: "dpi" | "polling_rate" | null;
  /** A previous unconfirmed DPI or polling rate change is still waiting to be undone. */
  pending_undo?: boolean;
  /** The mouse disconnected on USB while applying a polling rate change and is expected to reconnect. */
  reconnecting?: boolean;
  /** A keyboard's physical layout, read from it. */
  layout?: DeviceLayout | null;
  /** Every request and answer of the reading when PeriHub connected, as a transcript in JSON
   * (docs/replay.md), for test reports. Nothing in it tells the unit apart. */
  transcript?: string;
}

export interface BatteryAlerts {
  /** Warn when a battery gets low. */
  enabled: boolean;
  /** Percent: the warning comes when the battery goes below it. */
  low_percent: number;
  /** Also tell when a battery is fully charged. */
  full: boolean;
}

export interface AppSettings {
  start_hidden: boolean;
  autostart: boolean;
  /** Look for a new version on GitHub at startup and once a day. */
  check_updates: boolean;
  /** Notifications about the battery of wireless devices. */
  battery: BatteryAlerts;
  /** This build can update itself (Windows). */
  updates_supported: boolean;
  /** The package manager that installed PeriHub and updates it, such as Scoop. */
  package_manager: string | null;
  /** How a Linux copy that cannot update itself was installed: it is only told when a new version is out. */
  update_notice?: PackageKind | null;
  /** Folder of the log file. */
  log_dir: string;
  /** Folder of the settings and backups. */
  config_dir: string;
  /** Operating system and architecture, for test reports. */
  system: string;
  /** The branch and commit of a test build ("test/x@abc1234"); null in a release. */
  build: string | null;
  /** Why closing the window cannot keep PeriHub in the tray (no tray on this desktop); null when it can. */
  no_tray_reason: string | null;
}

/** A write PeriHub sent to a device in this session, or refused in read-only mode. */
export interface WriteEntry {
  /** Milliseconds since 1970. */
  time: number;
  device: string;
  /** What the write does: a command name, a HID++ feature and function… */
  kind: string;
  /** The first bytes, in hex. */
  data: string;
  bytes: number;
  /** "ok", "refused (read-only mode)", or what went wrong. */
  result: string;
}

/** How far the download of an update has gone. */
export interface UpdateProgress {
  received: number;
  total: number | null;
}

/** How a Linux copy that nothing updates was installed (see updates.rs). */
export type PackageKind = "deb" | "rpm" | "appimage" | "flatpak";

export interface UpdateInfo {
  version: string;
  /** Set when this copy cannot install the update, only tell about it: how it was installed. */
  notice?: PackageKind | null;
}

export interface KeyChange {
  layer: number;
  source: number;
  binding: KeyBinding;
}

/** A backup PeriHub saved before writing to a device. */
export interface BackupEntry {
  id: string;
  /** Unix time in seconds. */
  created: number;
  /** What was about to be written: profile3, factory2, directory, keymap, restore… */
  label: string;
}

export interface KeymapRestore {
  keymap: Keymap;
  /** How many keys changed, on both layers. */
  keys: number;
}

export interface MouseRestore {
  state: MouseState;
  /** Profiles whose settings changed. */
  profiles: number[];
  macros: boolean;
  /** Whether the list of enabled profiles changed. */
  directory: boolean;
}

/** What the USB recorder of the Send a report page can do here. */
export interface UsbRecorderInfo {
  reason_code?: "store" | "unavailable" | null;
  available: boolean;
  /** Why it cannot record here, when it cannot. */
  reason: string | null;
  /** "USBPcap" (Windows) or "usbmon" (Linux). */
  tool: string;
  windows: boolean;
  /** An earlier recording did not finish and left USBPcap installed (Windows). */
  leftover: boolean;
}

/** Assessment of what a USB recording appears to contain (usb_record.rs). */
export type UsbRecordQuality =
  | "device_not_found"
  | "empty"
  | "enumeration_only"
  | "partial"
  | "captured";

export interface UsbRecordStepSummary {
  name: string;
  transfers: number;
  useful: number;
}

export interface UsbRecordSummary {
  quality: UsbRecordQuality;
  found: boolean;
  transfers: number;
  truncated: boolean;
  enumeration_transfers: number;
  read_only_transfers: number;
  useful_transfers: number;
  useful_ok_transfers: number;
  useful_in_steps: number;
  steps: UsbRecordStepSummary[];
}

/** One step of a USB recording, as the "usb-record" event tells it. */
export interface UsbRecordProgress {
  state: "status" | "recording" | "cleanup" | "done" | "cancelled" | "failed" | "ended";
  text: string;
  summary?: UsbRecordSummary;
}

/** A step of the user's list and when it started (milliseconds since 1970). */
export interface UsbRecordStep {
  at_ms: number;
  name: string;
}

/** The GitHub sign-in as the backend tells it (github.rs). */
export interface GithubStatus {
  /** This build has the GitHub App's client id. */
  configured: boolean;
  signed_in: boolean;
  /** Kept in the system's keyring; false: for this session only. */
  remembered: boolean;
}

/** The code the user types on github.com/login/device. */
export interface GithubSignIn {
  user_code: string;
  verification_uri: string;
  expires_in: number;
}

export interface GithubIssue {
  number: number;
  url: string;
  commented: boolean;
}

/** How the GitHub commands fail: a code the window words, and what GitHub or the system said. */
export interface GithubError {
  code: string;
  detail: string;
}

// ---- Commands ----

export const api = {
  status: () => invoke<DeviceStatus>("get_status"),
  devicesForReport: () => invoke<ReportDevice[]>("devices_for_report"),
  usbRecordInfo: () => invoke<UsbRecorderInfo>("usb_record_info"),
  usbRecordStart: (device: ReportDevice) =>
    invoke<void>("usb_record_start", {
      vendorId: device.vendor_id,
      productId: device.product_id,
      product: device.product,
      descriptors: device.descriptors.map((d) => ({ interface: d.interface, hex: d.hex })),
    }),
  usbRecordStop: (steps: UsbRecordStep[]) => invoke<void>("usb_record_stop", { steps }),
  usbRecordCancel: () => invoke<void>("usb_record_cancel"),
  usbRecordCleanLeftover: () => invoke<void>("usb_record_clean_leftover"),
  onUsbRecord: (handler: (progress: UsbRecordProgress) => void): Promise<UnlistenFn> =>
    listen<UsbRecordProgress>("usb-record", (event) => handler(event.payload)),
  onStatus: (handler: (status: DeviceStatus) => void): Promise<UnlistenFn> =>
    listen<DeviceStatus>("devices-changed", (event) => handler(event.payload)),

  keyboardConfig: () => invoke<KeyboardConfig>("kb_get_config"),
  setLighting: (lighting: KeyboardLighting) =>
    invoke<void>("kb_set_lighting", { lighting }),
  setBrightness: (level: number) =>
    invoke<void>("kb_set_brightness", { level }),
  readBrightness: () => invoke<number>("kb_read_brightness"),
  keymap: () => invoke<Keymap>("kb_get_keymap"),
  applyKeymap: (changes: KeyChange[]) =>
    invoke<Keymap>("kb_apply_keymap", { changes }),
  resetKeymap: () => invoke<Keymap>("kb_reset_keymap"),
  keyboardBackups: () => invoke<BackupEntry[]>("kb_backups"),
  restoreKeyboardBackup: (id: string) =>
    invoke<KeymapRestore>("kb_restore_backup", { id }),
  keyCatalog: () => invoke<KeyCatalog>("kb_key_catalog"),
  systemLayout: () => invoke<SystemLayout | null>("kb_system_layout"),
  keyAccess: () => invoke<KeyAccess>("kb_key_access"),
  grantKeyAccess: () => invoke<void>("kb_grant_key_access"),
  revokeKeyAccess: () => invoke<void>("kb_revoke_key_access"),
  /** Linux: the optional rule that opens the Unifying receivers, installed through the password window. */
  /** QMK keyboards: turn one on or off as a VIA keyboard, and on Linux the optional rule for its raw HID channel. */
  qmkSetEnabled: (key: string, on: boolean) =>
    invoke<void>("qmk_set_enabled", { key, on }),
  qmkAccess: () => invoke<QmkAccess>("qmk_access"),
  grantQmkAccess: (key: string) => invoke<void>("qmk_grant_access", { key }),
  revokeQmkAccess: (key: string) => invoke<void>("qmk_revoke_access", { key }),
  unifyingAccess: () => invoke<UnifyingAccess>("unifying_access"),
  grantUnifyingAccess: () => invoke<void>("unifying_grant_access"),
  revokeUnifyingAccess: () => invoke<void>("unifying_revoke_access"),
  logitechLive: (receiverId: number, slot: number) =>
    invoke<LogitechLive>("logitech_live", { receiverId, slot }),
  /** Experimental: sets the DPI in the device's RAM, and again every time it connects. */
  logitechSetDpi: (receiverId: number, slot: number, dpi: number) =>
    invoke<void>("logitech_set_dpi", { receiverId, slot, dpi }),
  logitechResetDpi: (receiverId: number, slot: number) =>
    invoke<void>("logitech_reset_dpi", { receiverId, slot }),
  /** Experimental: changes a wheel or a button in the device's RAM, and again every time it connects. */
  logitechSetControl: (receiverId: number, slot: number, change: ControlChange) =>
    invoke<void>("logitech_set_control", { receiverId, slot, change }),
  logitechSetActions: (receiverId: number, slot: number, rules: ButtonRule[]) =>
    invoke<void>("logitech_set_actions", { receiverId, slot, rules }),
  logitechResetControls: (receiverId: number, slot: number) =>
    invoke<void>("logitech_reset_controls", { receiverId, slot }),
  logitechDriveLights: (receiverId: number, slot: number, look: LightsLook) =>
    invoke<void>("logitech_drive_lights", { receiverId, slot, look }),
  logitechGiveBackLights: (receiverId: number, slot: number) =>
    invoke<void>("logitech_give_back_lights", { receiverId, slot }),
  logitechSetBrightness: (receiverId: number, slot: number, value: number) =>
    invoke<void>("logitech_set_brightness", { receiverId, slot, value }),
  logitechSaveLightMemory: (receiverId: number, slot: number, change: LightMemory) =>
    invoke<LightMemoryLive>("logitech_save_light_memory", { receiverId, slot, change }),
  /** `false`: too late, it was undone already. So are the other "keep" calls. */
  logitechKeepLightMemory: (receiverId: number, slot: number) =>
    invoke<boolean>("logitech_keep_light_memory", { receiverId, slot }),
  logitechUndoLightMemory: (receiverId: number, slot: number) =>
    invoke<LightMemoryLive>("logitech_undo_light_memory", { receiverId, slot }),
  logitechSetGkeys: (receiverId: number, slot: number, settings: GKeySettings) =>
    invoke<void>("logitech_set_gkeys", { receiverId, slot, settings }),
  presets: () => invoke<LightingPreset[]>("kb_get_presets"),
  savePreset: (name: string, lighting: KeyboardLighting) =>
    invoke<LightingPreset[]>("kb_save_preset", { name, lighting }),
  deletePreset: (name: string) =>
    invoke<LightingPreset[]>("kb_delete_preset", { name }),

  mouseState: () => invoke<MouseState>("mouse_get_state"),
  mouseLive: () => invoke<MouseLive>("mouse_live"),
  mouseLiveLogoRgb: () => invoke<Rgb | null>("mouse_live_logo_rgb"),
  saveProfile: (number: number, settings: ProfileSettings) =>
    invoke<MouseState>("mouse_save_profile", { number, settings }),
  /** What a profile is from the factory: only read. */
  factorySettings: (number: number) => invoke<ProfileSettings>("mouse_factory_settings", { number }),
  restoreFactory: (number: number) =>
    invoke<MouseState>("mouse_restore_factory", { number }),
  mouseBackups: () => invoke<BackupEntry[]>("mouse_backups"),
  restoreMouseBackup: (id: string) =>
    invoke<MouseRestore>("mouse_restore_backup", { id }),
  setProfileEnabled: (number: number, enabled: boolean) =>
    invoke<MouseState>("mouse_set_profile_enabled", { number, enabled }),
  setActiveProfile: (number: number) =>
    invoke<MouseState>("mouse_set_active_profile", { number }),
  previewDpi: (dpi: number) => invoke<void>("mouse_preview_dpi", { dpi }),
  previewLed: (zone: number, effect: LedEffect) =>
    invoke<void>("mouse_preview_led", { zone, effect }),
  revertPreview: () => invoke<void>("mouse_revert_preview"),
  g300Info: () => invoke<G300Info>("g300_info"),
  /** Saves a G300 profile: undone unless kept. */
  g300Save: (number: number, settings: G300Settings) =>
    invoke<G300Info>("g300_save", { number, settings }),
  g300KeepChanges: () => invoke<boolean>("g300_keep_changes"),
  g300UndoLastWrite: () => invoke<G300Info>("g300_undo_last_write"),
  /** A device of another brand, read again now. */
  peripheralInfo: (key: string) =>
    invoke<PeripheralInfo>("peripheral_info", { key }),
  /** Experimental change, also saved to the device's memory if `save`: undone unless kept. */
  /** `profile`: the active profile the settings were edited on; refused if the device switched since. */
  peripheralChange: (
    key: string,
    settings: PeripheralSettings,
    save: boolean,
    profile: number | null,
  ) =>
    invoke<PeripheralInfo>("peripheral_change", {
      key,
      settings,
      save,
      profile,
    }),
  peripheralKeepChanges: (key: string) =>
    invoke<boolean>("peripheral_keep_changes", { key }),
  peripheralUndo: (key: string) =>
    invoke<PeripheralInfo>("peripheral_undo", { key }),
  /** Sends one setting to a device that cannot report its settings: not saved, not undone. */
  peripheralSetBlind: (key: string, id: string, value: BlindValue) =>
    invoke<PeripheralInfo>("peripheral_set_blind", { key, id, value }),
  /** Sends a remembered setting again as it was before PeriHub's last change to it. */
  peripheralPutBackBlind: (key: string, id: string) =>
    invoke<PeripheralInfo>("peripheral_put_back_blind", { key, id }),
  /** Experimental lighting on a Corsair mouse: one colour on every LED, for this session. */
  corsairSetLighting: (productId: number, color: string) =>
    invoke<CorsairInfo>("corsair_set_lighting", { productId, color }),
  corsairLightingOff: (productId: number) =>
    invoke<void>("corsair_lighting_off", { productId }),
  /** The mouse still works: the core stops counting down to give it back. */
  corsairKeepLighting: (productId: number) =>
    invoke<boolean>("corsair_keep_lighting", { productId }),
  /** Sets the DPI of a Corsair Bragi mouse (experimental): backed up, read back, and undone unless kept. */
  corsairSetDpi: (productId: number, dpi: number) =>
    invoke<CorsairInfo>("corsair_set_dpi", { productId, dpi }),
  /** Sets the USB-cable polling rate of a Corsair Bragi mouse (experimental). */
  corsairSetPollingRate: (productId: number, hz: number) =>
    invoke<CorsairInfo>("corsair_set_polling_rate", { productId, hz }),
  /** Keeps the last experimental DPI or polling rate change on a Corsair mouse. */
  corsairKeepSettings: (productId: number) =>
    invoke<boolean>("corsair_keep_settings", { productId }),
  /** Puts back the DPI or polling rate saved before the last unconfirmed change. */
  corsairUndoSettings: (productId: number) =>
    invoke<CorsairInfo>("corsair_undo_settings", { productId }),
  /** Programs running now that drive Corsair devices, such as "Corsair iCUE": the lighting is refused while one runs. */
  corsairOtherPrograms: () => invoke<string[]>("corsair_other_programs"),
  /** Keeps an experimental save: the core stops counting down to undo it. */
  keepChanges: () => invoke<boolean>("mouse_keep_changes"),
  /** Puts back the mouse memory saved before the last write. */
  undoLastWrite: () => invoke<MouseRestore>("mouse_undo_last_write"),

  profiles: () => invoke<ProfilesInfo>("profiles_get"),
  setProfiles: (profiles: AppProfiles) =>
    invoke<void>("profiles_set", { profiles }),
  /** The games and, on Windows, the other programs installed here and those in these folders, or files (reads
   * files and the registry only). */
  installedApps: (folders: string[]) => invoke<InstalledGame[]>("apps_installed", { folders }),
  /** Windows: the name and file of programs seen in focus; one never seen is left out. */
  appsSeen: (apps: string[]) => invoke<InstalledGame[]>("apps_seen", { apps }),
  /** Asks for a folder to look for programs in; null if nothing was chosen. */
  chooseFolder: () => invoke<string | null>("app_choose_folder"),
  /** Windows: asks for a program's file, first in the folder of `beside`; null if nothing was chosen. */
  chooseApp: (beside?: string | null) => invoke<InstalledGame | null>("app_choose", { beside }),
  /** Windows: the programs with a window open now. */
  openApps: () => invoke<InstalledGame[]>("apps_open"),
  /** Gives an app a picture (a PNG of 256 by 256 in base64) as its icon in PeriHub, or its own back with null. */
  setAppIcon: (app: string, picture: string | null) => invoke<void>("app_set_icon", { app, picture }),
  /** The icon of each of these apps as a data: address; an app without one is left out. */
  appIcons: (apps: string[]) => invoke<Record<string, string>>("app_icons", { apps }),
  /** Runs the step a "setup" FocusSupport offers; resolves with what to tell the user. */
  setupFocus: () => invoke<string>("profiles_setup_focus"),
  onFocus: (handler: (app: string | null) => void): Promise<UnlistenFn> =>
    listen<string | null>("focus-changed", (event) => handler(event.payload)),

  gameLighting: () => invoke<GameLightingInfo>("game_lighting_get"),
  gameLightingStatus: () => invoke<GameLightingStatus>("game_lighting_status"),
  setGameLighting: (config: GameLightingConfig) => invoke<GameLightingInfo>("game_lighting_set", { config }),
  installGameLighting: (game: GsiGame, shown: string) => invoke<GameLightingInfo>("game_lighting_install", { game, shown }),
  removeGameLighting: (game: GsiGame, shown: string) => invoke<GameLightingInfo>("game_lighting_remove", { game, shown }),
  previewGameLighting: () => invoke<void>("game_lighting_preview"),

  appSettings: () => invoke<AppSettings>("app_get_settings"),
  setAppSettings: (settings: AppSettings) =>
    invoke<AppSettings>("app_set_settings", { settings }),
  quit: () => invoke<void>("app_quit"),
  /** Writes an error of the window's own code into PeriHub's log file. */
  logInterfaceError: (message: string) => invoke<void>("app_log_interface_error", { message }),
  /** Why the settings file was not used at start-up (it could not be read), or null. */
  configProblem: () => invoke<string | null>("app_config_problem"),
  /** Read-only mode: nothing that changes a device is sent to it. */
  readOnly: () => invoke<boolean>("app_read_only"),
  setReadOnly: (on: boolean) => invoke<boolean>("app_set_read_only", { on }),
  /** The kinds of device to use PeriHub with. The status that follows says it too. */
  setUses: (uses: DeviceUses) => invoke<void>("app_set_uses", { uses }),
  onReadOnly: (handler: (on: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>("read-only-changed", (event) => handler(event.payload)),
  /** A save test starts on the device of change: false while an earlier test on it has not put its old value back.
   * Until saveTestEnd (or until the window is gone), PeriHub leaves that device to the test. */
  saveTestBegin: (change: Change) => invoke<boolean>("save_test_begin", { change }),
  saveTestEnd: (change: Change) => invoke<void>("save_test_end", { change }),
  /** Notes a save test before it writes, in a file: PeriHub puts the old value back if the test does not (save_test.rs). */
  saveTestNote: (test: UnfinishedTest) => invoke<void>("save_test_note", { test }),
  saveTestRestore: (change: Change) => invoke<UnfinishedResult>("save_test_restore", { change }),
  saveTestDrop: (change: Change) => invoke<void>("save_test_drop", { change }),
  /** The notes an older PeriHub kept in the web view. */
  saveTestImport: (list: unknown[]) => invoke<void>("save_test_import", { list }),
  /** At the start of the interface: what became of the unfinished save tests while there was no window. */
  saveTestWindowOpen: () => invoke<UnfinishedResult[]>("save_test_window_open"),
  saveTestResults: () => invoke<UnfinishedResult[]>("save_test_results"),
  /** More results wait: saveTestResults gives them. */
  onSaveTestResults: (handler: () => void): Promise<UnlistenFn> => listen("save-test-results", () => handler()),
  /** The writes of this session, oldest first: kept in memory only. */
  writeLog: () => invoke<WriteEntry[]>("app_write_log"),
  clearWriteLog: () => invoke<void>("app_clear_write_log"),
  openLogFolder: () => invoke<void>("app_open_log_folder"),
  /** Puts text on the system clipboard (Linux: WebKitGTK refuses the browser's own, issue #40); fails elsewhere. */
  copyText: (text: string) => invoke<void>("app_copy_text", { text }),
  /** Opens the release notes of a version on GitHub. */
  openReleaseNotes: (version: string) => invoke<void>("app_open_release_notes", { version }),
  openSupportLink: (url: string) => invoke<void>("app_open_support_link", { url }),
  softMacros: () => invoke<SoftMacrosInfo>("soft_get"),
  /** Saves a macro run by PeriHub; a new one (key 0) gets its trigger key. */
  saveSoftMacro: (item: SoftwareMacro) =>
    invoke<SoftwareMacro>("soft_save", { item }),
  deleteSoftMacro: (key: number) => invoke<void>("soft_delete", { key }),
  stopSoftMacros: () => invoke<void>("soft_stop_all"),
  grantSoftAccess: () => invoke<void>("soft_grant_access"),
  revokeSoftAccess: () => invoke<void>("soft_revoke_access"),
  /** Saves a device report to a text file chosen in the system's dialog; its path, or null if cancelled. */
  saveReportFile: (text: string, name: string) => invoke<string | null>("report_save_file", { text, name }),
  // Sending a report to GitHub as the user (github.rs). The token stays in the backend: the window only
  // learns whether there is one.
  githubStatus: () => invoke<GithubStatus>("github_status"),
  githubSignInStart: () => invoke<GithubSignIn>("github_sign_in_start"),
  /** Resolves once the user typed the code on GitHub; rejects with a GithubError. */
  githubSignInWait: () => invoke<void>("github_sign_in_wait"),
  githubSignInCancel: () => invoke<void>("github_sign_in_cancel"),
  githubSignOut: () => invoke<void>("github_sign_out"),
  githubSubmitReport: (title: string, body: string) =>
    invoke<GithubIssue>("github_submit_report", { title, body }),
  /** "device": where the code is typed; "applications": where the user revokes PeriHub's access. */
  githubOpen: (page: "device" | "applications") => invoke<void>("github_open", { page }),
  githubOpenIssue: (number: number) => invoke<void>("github_open_issue", { number }),
  /** Saves a macro to a file chosen in the system's dialog; false if cancelled. */
  exportMacro: (content: Macro, name: string) =>
    invoke<boolean>("macro_export", { content, name }),
  /** Reads a macro from a file chosen in the system's dialog; null if cancelled. */
  importMacro: () => invoke<Macro | null>("macro_import"),
  /** The LED maps to offer for a keyboard ("vvvv:pppp"), and the one in use. Only PeriHub's settings. */
  ledMaps: (key: string) => invoke<LedMapChoices>("led_maps", { key }),
  ledMapGet: (id: string) => invoke<LedMap>("led_map_get", { id }),
  /** Picks the map a keyboard is named by; null: the default. */
  ledMapSelect: (key: string, id: string | null) => invoke<void>("led_map_select", { key, id }),
  /** Keeps a map of the user's own (checked) and picks it for the keyboard; returns it as kept. */
  ledMapSave: (key: string, map: LedMap) => invoke<LedMap>("led_map_save", { key, map }),
  ledMapDelete: (id: string) => invoke<void>("led_map_delete", { id }),
  /** Reads a map from text, checked, without keeping it. */
  ledMapParse: (text: string) => invoke<LedMap>("led_map_parse", { text }),
  /** The map as the text to send in an issue, checked. */
  ledMapText: (map: LedMap) => invoke<string>("led_map_text", { map }),
  /** Saves a map to a file chosen in the system's dialog; false if cancelled. */
  exportLedMap: (map: LedMap) => invoke<boolean>("led_map_export", { map }),
  /** Reads a map from a file chosen in the system's dialog; null if cancelled. */
  importLedMap: () => invoke<LedMap | null>("led_map_import"),
  checkUpdate: () => invoke<UpdateInfo | null>("update_check"),
  /** Result of the last check made in the background, without asking GitHub again. */
  updateAvailable: () => invoke<UpdateInfo | null>("update_available"),
  onUpdate: (handler: (update: UpdateInfo) => void): Promise<UnlistenFn> =>
    listen<UpdateInfo>("update-available", (event) => handler(event.payload)),
  installUpdate: () => invoke<void>("update_install"),
  /** Active test builds published to the rolling `test-builds` prerelease (test_builds.rs). */
  testBuildsList: () => invoke<TestBuildsList>("test_builds_list"),
  testBuildsDownload: (branch: string, assetName: string) =>
    invoke<DownloadedTestBuild>("test_builds_download", { branch, assetName }),
  testBuildsOpen: (path: string, runInstaller: boolean) =>
    invoke<void>("test_builds_open", { path, runInstaller }),
  testBuildsOpenRelease: () => invoke<void>("test_builds_open_release"),
  /** Tells the tray and the notifications, which have no window of their own, the language of the interface. */
  setLanguage: (code: string) => invoke<void>("app_set_language", { code }),
  /** The version now running, once, when the installer of an update started PeriHub. */
  updateJustInstalled: () => invoke<string | null>("update_just_installed"),
  onUpdateProgress: (handler: (progress: UpdateProgress) => void): Promise<UnlistenFn> =>
    listen<UpdateProgress>("update-progress", (event) => handler(event.payload)),
};

/** Runs `fn` only after `ms` milliseconds without new calls (for sliders and color pickers). */
export function debounce<A extends unknown[]>(
  fn: (...args: A) => void,
  ms: number,
) {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pending: A | undefined;
  const call = (...args: A) => {
    clearTimeout(timer);
    pending = args;
    timer = setTimeout(call.flush, ms);
  };
  /** Drops the pending call (e.g. a preview, when the component is destroyed). */
  call.cancel = () => {
    clearTimeout(timer);
    pending = undefined;
  };
  /** Makes the pending call now, if there is one (e.g. a save, when the component is destroyed). */
  call.flush = () => {
    const args = pending;
    call.cancel();
    if (args) fn(...args);
  };
  return call;
}

/** The error as the backend or the system said it, without any rewriting. */
export function rawErrorText(error: unknown): string {
  return typeof error === "string"
    ? error
    : error instanceof Error
      ? error.message
      : JSON.stringify(error);
}

export function needsReadback(error: unknown): boolean {
  return /may still finish on it|still finishing an earlier request/i.test(rawErrorText(error));
}

/** Causes people meet often, and what to do about them. The first match wins; a message that
 * matches none is shown as it came. The raw text stays in brackets for reports and for the log. */
const KNOWN_ERRORS: [RegExp, MessageKey][] = [
  [/putting the backup back failed too|putting the settings from before back failed too/i, "shell.error.undoFailed"],
  [/file error: /i, "shell.error.file"],
  [/read-only mode is on/i, "shell.error.readOnly"],
  [/permission denied|access is denied|access denied/i, "shell.error.permission"],
  [/device or resource busy|resource busy|already in use|sharing violation/i, "shell.error.busyOther"],
  [/turned off or asleep/i, "shell.error.asleep"],
  [/may still finish/i, "shell.error.unconfirmed"],
  [/still finishing an earlier request/i, "shell.error.pending"],
  [/did not respond in time|timed out|timeout/i, "shell.error.timeout"],
  [/device not connected|no such device|not connected/i, "shell.error.notConnected"],
  [/different device answers/i, "shell.error.differentDevice"],
  [/device busy/i, "shell.error.busy"],
];

/** PeriHub's own messages from the backend that are shown to a person as they are, each with its
 * translation. The patterns match the whole text (an optional full stop aside); the first capture
 * group, when there is one, fills the placeholder named in the third entry ({manager}, {status}...).
 * The raw text is not repeated: the backend sentence is already the message itself. */
const BACKEND_MESSAGES: [RegExp, MessageKey, string?][] = [
  [/^Choose a port between 1024 and 65535\.?$/i, "shell.error.gamePort"],
  [/^Use up to 64 uppercase letters, digits, hyphens or underscores for the GameSense ID\.?$/i, "shell.error.gameId"],
  [
    /^SteelSeries GG or Engine is installed or running: close it, or uninstall it, before games that speak GameSense can talk to PeriHub\.?$/i,
    "shell.error.gameGgRunning",
  ],
  [/^Enable game lighting and select this game before installing its configuration\.?$/i, "shell.error.gameEnableFirst"],
  [/^PeriHub was installed with (.+): update it from there\.?$/i, "shell.error.managed", "manager"],
  [/^on Linux, updates come from your packages\.?$/i, "shell.error.linuxPackages"],
  [
    /^PeriHub runs as a Flatpak, which cannot install system rules: run this in a terminal\.?$/i,
    "shell.error.flatpakRules",
  ],
  [/^GitHub answered (\d+)$/i, "shell.error.githubStatus", "status"],
  [
    /^not authorized: the password window could not be shown \(is a polkit agent running\?\)$/i,
    "shell.error.polkit",
  ],
  [/^the command failed \(exit code (.+)\)$/i, "shell.error.commandFailed", "code"],
  [
    /^it was turned off in Task Manager: turn PeriHub on again in Task Manager, Startup apps \(or Settings, Apps, Startup\)$/i,
    "shell.error.autostartTaskManager",
  ],
  [/^a policy of this computer does not allow it$/i, "shell.error.autostartPolicyBlock"],
  [/^a policy of this computer starts PeriHub at sign-in$/i, "shell.error.autostartPolicyOn"],
  [/^the startup task could not be changed$/i, "shell.error.autostartFailed"],
  [/^Windows left it off \(state (.+)\)$/i, "shell.error.autostartState", "state"],
];

/** An error from the backend as a sentence a person can act on. */
export function errorText(error: unknown): string {
  const raw = rawErrorText(error);
  // PeriHub's own advice (the udev rule) says more than the general one.
  if (/udev rule/i.test(raw)) return raw;
  for (const [pattern, key, param] of BACKEND_MESSAGES) {
    const match = pattern.exec(raw.trim());
    if (match) return t(key, param && match[1] !== undefined ? { [param]: match[1] } : undefined);
  }
  const known = KNOWN_ERRORS.find(([pattern]) => pattern.test(raw));
  if (!known) return raw;
  const text = t(known[1]);
  // The raw text is not repeated when it says the same (e.g. "Read-only mode is on").
  return raw.length < 30 && text.toLowerCase().startsWith(raw.toLowerCase()) ? text : `${text} (${raw})`;
}
