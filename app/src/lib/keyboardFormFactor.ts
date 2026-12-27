// A keyboard's size (60%, 65%, 75%, TKL, 96%, full size): from the keys it reports, when it reports enough of them,
// else from its model name. The user can set it per keyboard (keyboardLayout.svelte.ts).

export type FormFactor = "60" | "65" | "75" | "tkl" | "96" | "100";

/** Every size, smallest first, as the size select lists them. */
export const FORM_FACTORS: FormFactor[] = ["60", "65", "75", "tkl", "96", "100"];

export const isFormFactor = (v: unknown): v is FormFactor => FORM_FACTORS.includes(v as FormFactor);

export function formFactorLabel(ff: FormFactor): string {
  switch (ff) {
    case "60": return "60%";
    case "65": return "65%";
    case "75": return "75%";
    case "tkl": return "TKL";
    case "96": return "96%";
    case "100": return "100%";
  }
}

/** Where a detected size comes from: the HID usages the keyboard reported, or its model name. */
export interface DetectedSize {
  size: FormFactor;
  /** "map": the size of the LED map the user picked. "guess": nothing says it; the user is asked. */
  from: "keys" | "model" | "map" | "guess";
}

/** Usages of the letters A to Z: a list without all of them is a partial map, too thin to tell a size by. */
const LETTERS = Array.from({ length: 26 }, (_, i) => 0x04 + i);
/** Insert, Home, Page Up, Delete, End, Page Down: a TKL has all six above its arrows; a 75% fits five at most. */
const NAV = [0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e];

/** The size the reported keys say, or null when the list does not name every letter. */
export function sizeFromUsages(usages: readonly number[]): FormFactor | null {
  const has = new Set(usages);
  if (!LETTERS.every((u) => has.has(u))) return null;
  const any = (from: number, to: number) => usages.some((u) => u >= from && u <= to);
  // The keypad's keys other than Num Lock (some compact boards map Num Lock on a layer).
  // A 96% has one too, with no room for Insert, Scroll Lock or Pause.
  if (any(0x54, 0x63)) return [0x47, 0x48, 0x49].some((u) => has.has(u)) ? "100" : "96";
  const functionRow = any(0x3a, 0x45);
  if (functionRow) return NAV.every((u) => has.has(u)) ? "tkl" : "75";
  return any(0x4f, 0x52) ? "65" : "60";
}

/** Model names, the specific ones first: a few "Mini" boards are 65% or 75%, not 60%. */
const NAME_RULES: [RegExp, FormFactor][] = [
  [/\bmx keys mini\b/, "75"],
  [/\bblackwidow v[34] mini\b|\bk65 pro mini\b|(^|\s)65%|\b68\b/, "65"],
  // Keychron names its boards by line and number, the same size for each number of the Q and V lines.
  [/\bkeychron [qv]4\b|\bkeychron k12\b/, "60"],
  [/\bkeychron ([qv]2|k6|k7)\b/, "65"],
  [/\bkeychron ([qv]1|k2|k3)\b/, "75"],
  [/\bkeychron ([qv]3|k8)\b/, "tkl"],
  [/\bkeychron ([qv]5|k4)\b|(^|\s)9[68]%|\b1800\b/, "96"],
  [/\bkeychron ([qv]6|k5|k10)\b|(^|\s)100%|\bfull.?size\b/, "100"],
  // The Redragon K708 Pro is a 75% board (its owner, issue #429).
  [/(^|\s)75%|\bmakr 75\b|\bg316 x 75\b|\bk65 plus\b|\bjoro\b|\bk708 pro\b/, "75"],
  [/(^|\s)60%|\bmini\b|\bw60\b/, "60"],
  [/\btkl\b|tenkeyless|\btk\b|tournament edition|\bpro k\/da\b|\bpro x rapid\b|\bblackwidow lite\b|\bg pro\b/, "tkl"],
];

// The early K1 v2/v3 were sold with 87 or 104 keys. The bare model number is not sufficient;
// see https://www.keychron.com/pages/firmware-for-k1-v2-v3-keyboards
const K1 = /\bkeychron k1\b/i;

function ruled(modelName: string): FormFactor | undefined {
  const name = modelName.toLowerCase();
  if (K1.test(name)) {
    if (/\b104\s*[- ]?keys?\b|\b100%|\bfull.?size\b/.test(name)) return "100";
    if (/\b87\s*[- ]?keys?\b|\b80%|\btkl\b|tenkeyless/.test(name)) return "tkl";
    // The later K1 Pro, Max, Ultra and QMK (version 6) are TKL.
    if (/\bkeychron k1\s+(pro|max|ultra|qmk|v(?:ersion)?\s*6)\b/.test(name)) return "tkl";
    return undefined;
  }
  return NAME_RULES.find(([rule]) => rule.test(name))?.[1];
}

export const sizeFromName = (modelName: string): FormFactor => ruled(modelName) ?? "100";

/** A name that is only the controller's ids, as PeriHub gives boards sold under many names. */
const NO_MODEL = /\bkeyboard [0-9a-f]{4} [0-9a-f]{4}\b/i;

/** The keyboard's size: from its reported keys when they name every letter, else from its model name. PeriHub knows
 * its listed models, full size unless the name says otherwise; `listed` is false for a board it only found (QMK). */
export function detectSize(modelName: string, keyUsages?: readonly number[], listed = !NO_MODEL.test(modelName)): DetectedSize {
  const fromKeys = keyUsages?.length ? sizeFromUsages(keyUsages) : null;
  if (fromKeys) return { size: fromKeys, from: "keys" };
  const fromName = ruled(modelName);
  if (fromName) return { size: fromName, from: "model" };
  return { size: "100", from: listed && !K1.test(modelName) ? "model" : "guess" };
}

export function detectFormFactor(modelName: string, keyUsages?: readonly number[]): FormFactor {
  return detectSize(modelName, keyUsages).size;
}
