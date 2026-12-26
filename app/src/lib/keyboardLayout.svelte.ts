// The layout drawn for a keyboard: its shape (ANSI, ISO, JIS, ABNT2), read from the keyboard where its
// protocol has a read for it, and its legends, from the layout the system types with
// (crates/perihub-core/src/kblayout.rs). The user can set either one for a keyboard when detection is
// wrong; the choice is kept in the embedded browser's storage.
import { englishMessages, fill, t, type MessageKey, type Params } from "./i18n/index.svelte";
import { api, type DeviceLayout, type Legends, type Physical, type SystemLayout } from "./api";
import { formFactorLabel, isFormFactor, type DetectedSize, type FormFactor } from "./keyboardFormFactor";

export type { DeviceLayout, Legends, Physical, SystemLayout };

/** What the user set for one keyboard. */
export interface LayoutChoice {
  physical?: Physical;
  legends?: Legends;
  size?: FormFactor;
}

export const PHYSICALS: { id: Physical; label: string }[] = [
  { id: "ansi", label: "ANSI" },
  { id: "iso", label: "ISO" },
  { id: "jis", label: "JIS" },
  { id: "abnt", label: "ABNT2" },
  // ISO's Enter with ANSI's left Shift, named as in the key map editor.
  { id: "mixed", label: "ANSI + ISO" },
];

const LEGEND_KEYS: Record<Legends, MessageKey> = {
  us: "devices.legends.us",
  uk: "devices.legends.uk",
  it: "devices.legends.it",
  de: "devices.legends.de",
  fr: "devices.legends.fr",
  es: "devices.legends.es",
  pt: "devices.legends.pt",
  se: "devices.legends.se",
  no: "devices.legends.no",
  dk: "devices.legends.dk",
  jp: "devices.legends.jp",
  br: "devices.legends.br",
};

/** The legend sets, named for the interface (in the language chosen now). */
export const LEGEND_SETS: { id: Legends; label: string }[] = (Object.keys(LEGEND_KEYS) as Legends[]).map((id) => ({
  id,
  get label() {
    return t(LEGEND_KEYS[id]);
  },
}));

type Tx = (key: MessageKey, params?: Params) => string;
/** The text of the test report stays English. */
const english: Tx = (key, params) => fill(englishMessages[key] ?? key, params);

/** Where a half of the layout comes from. */
export type From = "you" | "keyboard" | "system" | "language" | "default";

export interface KeyboardLayout {
  physical: Physical;
  legends: Legends;
  physicalFrom: From;
  legendsFrom: From;
}

/** The Apex 3 TKL, the keyboard whose keys PeriHub draws. */
export const APEX_3_TKL = "1038:1622";

const CHOICES_KEY = "perihub.keyboardLayouts";
/** Before 0.10 one layout, chosen on the Apex 3 TKL's Keys tab, was kept for every keyboard. */
const OLD_KEY = "perihub.layout";

const isPhysical = (v: unknown): v is Physical => PHYSICALS.some((p) => p.id === v);
const isLegends = (v: unknown): v is Legends => LEGEND_SETS.some((l) => l.id === v);

function loadChoices(): Record<string, LayoutChoice> {
  const choices: Record<string, LayoutChoice> = {};
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(CHOICES_KEY) ?? "{}");
    if (saved && typeof saved === "object") {
      for (const [key, value] of Object.entries(saved as Record<string, LayoutChoice>)) {
        const choice: LayoutChoice = {};
        if (isPhysical(value?.physical)) choice.physical = value.physical;
        if (isLegends(value?.legends)) choice.legends = value.legends;
        if (isFormFactor(value?.size)) choice.size = value.size;
        if (choice.physical || choice.legends || choice.size) choices[key] = choice;
      }
    }
    // "iso-it", "ansi-us": what was chosen for the Apex 3 TKL.
    const old = localStorage.getItem(OLD_KEY);
    if (old) {
      const [physical, legends] = old.split("-");
      if (!choices[APEX_3_TKL] && isPhysical(physical) && isLegends(legends)) choices[APEX_3_TKL] = { physical, legends };
      localStorage.removeItem(OLD_KEY);
      localStorage.setItem(CHOICES_KEY, JSON.stringify(choices));
    }
  } catch {
    /* storage unavailable */
  }
  return choices;
}

export const layouts = $state<{ system: SystemLayout | null; choices: Record<string, LayoutChoice> }>({
  system: null,
  choices: loadChoices(),
});

let asking: Promise<void> | null = null;

/** Reads the system's layout; `again` when a keyboard page opens, since the user may have switched. */
export function loadSystemLayout(again = false): Promise<void> {
  if (asking && !again) return asking;
  asking = (async () => {
    try {
      if (typeof api.systemLayout !== "function") return;
      layouts.system = (await api.systemLayout()) ?? null;
    } catch {
      /* not in the app, or the system said nothing: the language decides */
    }
  })();
  return asking;
}

export function setLayoutChoice(key: string, choice: LayoutChoice | null) {
  const next = { ...layouts.choices };
  if (choice && (choice.physical || choice.legends || choice.size)) next[key] = choice;
  else delete next[key];
  layouts.choices = next;
  try {
    localStorage.setItem(CHOICES_KEY, JSON.stringify(next));
  } catch {
    /* storage unavailable */
  }
}

/** Legends for the language of the computer, when the system's layout is not known. Brazilian
 * Portuguese before Portuguese. */
const LANGUAGE_LEGENDS: [string, Legends][] = [
  ["it", "it"], ["en-gb", "uk"], ["en-ie", "uk"], ["de", "de"], ["fr", "fr"], ["es", "es"], ["pt-br", "br"],
  ["pt", "pt"], ["sv", "se"], ["fi", "se"], ["nb", "no"], ["nn", "no"], ["no", "no"], ["da", "dk"], ["ja", "jp"],
];

export function languageLegends(language = navigator.language): Legends | null {
  const lang = language.toLowerCase();
  return LANGUAGE_LEGENDS.find(([prefix]) => lang === prefix || lang.startsWith(`${prefix}-`))?.[1] ?? null;
}

/** The shape a layout is usually typed on (as kblayout::physical_for). */
export function physicalFor(legends: Legends): Physical {
  if (legends === "us") return "ansi";
  if (legends === "jp") return "jis";
  if (legends === "br") return "abnt";
  return "iso";
}

/** The legends key names follow outside a keyboard's own page: the system's. */
export function systemLegends(system = layouts.system): Legends {
  if (!asking) void loadSystemLayout();
  return system?.legends ?? languageLegends() ?? "us";
}

/** The layout to draw for a keyboard: what the user set, else the keyboard's shape and the system's
 * legends, else a guess from the system's language. */
export function keyboardLayout(
  key: string | null,
  device: DeviceLayout | null | undefined,
  system: SystemLayout | null = layouts.system,
  choice: LayoutChoice | undefined = key ? layouts.choices[key] : undefined,
): KeyboardLayout {
  const language = languageLegends();
  const [legends, legendsFrom]: [Legends, From] = choice?.legends
    ? [choice.legends, "you"]
    : system?.legends
      ? [system.legends, "system"]
      : language
        ? [language, "language"]
        : ["us", "default"];
  const [physical, physicalFrom]: [Physical, From] = choice?.physical
    ? [choice.physical, "you"]
    : device?.physical
      ? [device.physical, "keyboard"]
      : choice?.legends
        ? [physicalFor(choice.legends), "you"]
        : system?.physical
          ? [system.physical, "system"]
          : [physicalFor(legends), legendsFrom];
  return { physical, legends, physicalFrom, legendsFrom };
}

export const physicalName = (p: Physical) => PHYSICALS.find((x) => x.id === p)!.label;
export const legendsName = (l: Legends, tx: Tx = t) => tx(LEGEND_KEYS[l]);

/** "Italian (ISO)". */
export function layoutName(layout: KeyboardLayout, tx: Tx = t): string {
  return tx("devices.layout.name", { legends: legendsName(layout.legends, tx), shape: physicalName(layout.physical) });
}

/** "detected", "set by you", "guessed from the system's language"… */
export function layoutStatus(layout: KeyboardLayout, tx: Tx = t): string {
  const detected = (from: From) => from === "keyboard" || from === "system";
  if (layout.physicalFrom === "you" || layout.legendsFrom === "you") return tx("devices.layout.setByYou");
  if (detected(layout.physicalFrom) && detected(layout.legendsFrom)) return tx("devices.layout.detected");
  if (detected(layout.physicalFrom)) return tx("devices.layout.shapeDetected");
  return layout.legendsFrom === "language" ? tx("devices.layout.guessedLanguage") : tx("devices.layout.notDetected");
}

const FROM_SHAPE: Record<From, MessageKey> = {
  you: "devices.layout.shapeYou",
  keyboard: "devices.layout.shapeKeyboard",
  system: "devices.layout.shapeSystem",
  language: "devices.layout.shapeLanguage",
  default: "devices.layout.shapeDefault",
};
const FROM_LEGENDS: Record<From, MessageKey> = {
  you: "devices.layout.legendsYou",
  keyboard: "devices.layout.legendsKeyboard",
  system: "devices.layout.legendsSystem",
  language: "devices.layout.legendsLanguage",
  default: "devices.layout.legendsDefault",
};

/** Where each half comes from, in a sentence for the page. */
export function layoutSources(layout: KeyboardLayout, device: DeviceLayout | null | undefined, system = layouts.system) {
  const shape = layout.physicalFrom === "keyboard" && device
    ? t("devices.layout.shapeRead", { read: `${device.read}${device.region ? `, ${device.region}` : ""}` })
    : t(FROM_SHAPE[layout.physicalFrom]);
  const legends = layout.legendsFrom === "system" && system
    ? t("devices.layout.legendsFromSystem", { name: system.name, source: system.source })
    : t(FROM_LEGENDS[layout.legendsFrom]);
  const unknown = device && !device.physical ? t("devices.layout.unknown", { read: device.read }) : "";
  const notDrawn = system && !system.legends ? t("devices.layout.notDrawn", { name: system.name }) : "";
  return t("devices.layout.sources", { shape, legends, unknown, notDrawn });
}

/** The system's name for the layout, with the Windows keyboard type when it was read ("040c040c, keyboard type 7, subtype 0"). */
function systemName(system: SystemLayout): string {
  const kind = system.keyboard_type !== undefined ? `, keyboard type ${system.keyboard_type}` : "";
  const subtype = system.keyboard_subtype !== undefined ? `, subtype ${system.keyboard_subtype}` : "";
  return `${system.name}${kind}${subtype}`;
}

/** The size drawn for a keyboard: what the user set, else what was detected. */
export interface KeyboardSize {
  size: FormFactor;
  from: "you" | DetectedSize["from"];
  detected: DetectedSize;
}

export function keyboardSize(
  key: string | null,
  detected: DetectedSize,
  choice: LayoutChoice | undefined = key ? layouts.choices[key] : undefined,
): KeyboardSize {
  return choice?.size ? { size: choice.size, from: "you", detected } : { size: detected.size, from: detected.from, detected };
}

const SIZE_FROM: Record<DetectedSize["from"], MessageKey> = {
  keys: "devices.layout.sizeKeys",
  model: "devices.layout.sizeModel",
  map: "ledMap.sizeMap",
  guess: "devices.layout.sizeGuess",
};

/** Where the size comes from, in a sentence for the page. */
export function sizeSource(size: KeyboardSize, tx: Tx = t): string {
  if (size.from === "you" && size.detected.from === "guess") return tx("devices.layout.setByYou");
  return size.from === "you"
    ? tx("devices.layout.sizeYou", { detected: formFactorLabel(size.detected.size) })
    : tx(SIZE_FROM[size.from]);
}

/** The test report's line: what is shown, and where it comes from. Layout names only, nothing personal. With the
 * size the keyboard was detected as, the size drawn too. */
export function layoutReport(
  key: string | null,
  device: DeviceLayout | null | undefined,
  system = layouts.system,
  detectedSize?: DetectedSize,
): string {
  const layout = keyboardLayout(key, device, system);
  const detected = keyboardLayout(null, device, system);
  const read = device ? device.read + (device.region ? ` (${device.region})` : "") : "no read";
  const os = system ? `${systemName(system)} (${system.source})` : "not read";
  const chosen = layout.physicalFrom === "you" || layout.legendsFrom === "you" ? `; detected: ${layoutName(detected, english)}` : "";
  const size = detectedSize ? keyboardSize(key, detectedSize) : null;
  const sized = size ? `; size: ${formFactorLabel(size.size)}, ${sizeSource(size, english)}` : "";
  return `Keyboard layout: ${layoutName(layout, english)}, ${layoutStatus(layout, english)}${chosen}${sized}; keyboard: ${read}; system: ${os}`;
}
