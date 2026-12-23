// A keyboard's size (60%, 65%, 75%, TKL, full size): from the keys it reports, when it reports enough of them,
// else from its model name. The user can set it per keyboard (keyboardLayout.svelte.ts).

export type FormFactor = "60" | "65" | "75" | "tkl" | "100";

/** Every size, smallest first, as the size select lists them. */
export const FORM_FACTORS: FormFactor[] = ["60", "65", "75", "tkl", "100"];

export const isFormFactor = (v: unknown): v is FormFactor => FORM_FACTORS.includes(v as FormFactor);

export function formFactorLabel(ff: FormFactor): string {
  switch (ff) {
    case "60": return "60%";
    case "65": return "65%";
    case "75": return "75%";
    case "tkl": return "TKL";
    case "100": return "100%";
  }
}

/** Where a detected size comes from: the HID usages the keyboard reported, or its model name. */
export interface DetectedSize {
  size: FormFactor;
  /** "map": the size of the LED map the user picked. */
  from: "keys" | "model" | "map";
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
  if (any(0x54, 0x63)) return "100";
  const functionRow = any(0x3a, 0x45);
  if (functionRow) return NAV.every((u) => has.has(u)) ? "tkl" : "75";
  return any(0x4f, 0x52) ? "65" : "60";
}

/** Model names, the specific ones first: a few "Mini" boards are 65% or 75%, not 60%. */
const NAME_RULES: [RegExp, FormFactor][] = [
  [/\bmx keys mini\b/, "75"],
  [/\bblackwidow v[34] mini\b|\bk65 pro mini\b|(^|\s)65%|\b68\b/, "65"],
  // EVision ids of a Redragon K708 Pro, a 75% board (its owner, issue #429): cable and dongle.
  [/\bkeyboard 320f 511[bc]\b/, "75"],
  [/(^|\s)75%|\bmakr 75\b|\bg316 x 75\b|\bk65 plus\b|\bjoro\b/, "75"],
  [/(^|\s)60%|\bmini\b|\bw60\b/, "60"],
  [/\btkl\b|tenkeyless|\btk\b|tournament edition|\bpro k\/da\b|\bpro x rapid\b|\bblackwidow lite\b|\bg pro\b/, "tkl"],
];

export function sizeFromName(modelName: string): FormFactor {
  const name = modelName.toLowerCase();
  return NAME_RULES.find(([rule]) => rule.test(name))?.[1] ?? "100";
}

/** The keyboard's size: from its reported keys when they name every letter, else from its model name. */
export function detectSize(modelName: string, keyUsages?: readonly number[]): DetectedSize {
  const fromKeys = keyUsages?.length ? sizeFromUsages(keyUsages) : null;
  return fromKeys ? { size: fromKeys, from: "keys" } : { size: sizeFromName(modelName), from: "model" };
}

export function detectFormFactor(modelName: string, keyUsages?: readonly number[]): FormFactor {
  return detectSize(modelName, keyUsages).size;
}
