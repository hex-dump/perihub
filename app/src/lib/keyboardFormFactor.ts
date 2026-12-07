// Automatic keyboard form factor detection from firmware key usages (when available)
// or from the catalog model name (vendor:product model string).

export type FormFactor = "60" | "75" | "tkl" | "100";

export function formFactorLabel(ff: FormFactor): string {
  switch (ff) {
    case "60": return "60%";
    case "75": return "75%";
    case "tkl": return "TKL";
    case "100": return "100%";
  }
}

/**
 * Infers a keyboard's form factor from its reported HID key usages (if available)
 * or falls back to its known catalog model name.
 */
export function detectFormFactor(modelName: string, keyUsages?: readonly number[]): FormFactor {
  if (keyUsages && keyUsages.length > 0) {
    const hasNumpad = keyUsages.some((u) => u >= 0x53 && u <= 0x63);
    if (hasNumpad) return "100";
    const hasFRow = keyUsages.some((u) => u >= 0x3a && u <= 0x45);
    const navCount = keyUsages.filter((u) => u >= 0x49 && u <= 0x4e).length;
    if (hasFRow && navCount >= 5) return "tkl";
    if (hasFRow) return "75";
    return "60";
  }

  const name = modelName.toLowerCase();
  if (/\b60%|\b(mini|w60|compact)\b/.test(name)) return "60";
  if (/\b(75%|65%)|\b(68|x68\w*)\b/.test(name)) return "75";
  if (/\b(tkl|tenkeyless|pro k\/da|pro x rapid|g pro)\b/.test(name)) return "tkl";
  return "100";
}
