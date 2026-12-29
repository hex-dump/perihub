// Detects generic USB product names (chip makers, Windows class prefixes, or only generic words)
// aligned with GENERIC in tools/auto_add.py, so a device request can ask the user for the exact
// retail brand/model and official software right away.

const ITE_DEVICE = /\bite\s+device\s*(?:\([^)]*\))?/gi;
const LEADING_CLASS = /^\s*\([^)]*\)\s*/;
const GENERIC_WORDS = new RegExp(
  "\\b(?:" +
    [
      "sino\\s*wealth",
      "ite\\s+tech",
      "rongyuan",
      "by\\s*tech",
      "compx",
      "sonix",
      "telink",
      "artery",
      "evision",
      "yjx",
      "instant",
      "mosart",
      "yichip",
      "holtek",
      "nordic",
      "usb",
      "hid",
      "device",
      "devices",
      "keyboard",
      "keyboards",
      "mouse",
      "mice",
      "gaming",
      "wireless",
      "wired",
      "receiver",
      "dongle",
      "2\\.4\\s*g(?:hz)?",
      "3\\s+mode",
      "tri\\s+mode",
      "dual\\s+mode",
      "composite",
      "standard",
      "system",
      "generic",
      "optical",
      "rgb",
      "unnamed",
      "inc",
      "corp",
      "ltd",
      "co",
      "tech",
      "technology",
      "electronics",
      "semiconductor",
    ].join("|") +
    ")\\b",
  "gi",
);

/**
 * True when the USB name does not identify a real brand and model (empty, a Windows class prefix,
 * a generic controller/chip vendor name, or only generic words and numbers).
 */
export function isGenericDeviceName(name: string): boolean {
  let s = (name ?? "").trim();
  if (!s) return true;
  s = s.replace(LEADING_CLASS, "");
  s = s.replace(ITE_DEVICE, " ");
  s = s.replace(/[-_]+/g, " ");
  s = s.replace(GENERIC_WORDS, " ");
  return !/\p{L}/u.test(s);
}
