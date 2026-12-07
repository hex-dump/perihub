// How the G300's profiles are written in words: on its page and in its test report.
import type { G300Button, G300Profile } from "./api";
import { keyLabel } from "./keys";
import { inEnglish, t } from "./i18n/index.svelte";

/** G4 to G9 are printed on the mouse; 1 to 3 are the clicks. */
export function buttonNames(): string[] {
  return [t("mouse.g300.button.left"), t("mouse.g300.button.right"), t("mouse.g300.button.wheel"), "G4", "G5", "G6", "G7", "G8", "G9"];
}
const MODIFIER_NAMES = ["Ctrl", "Shift", "Alt", "Win", "Right Ctrl", "Right Shift", "Right Alt", "Right Win"];
function mouseNames(): Record<number, string> {
  return {
    1: t("mouse.click.left"),
    2: t("mouse.click.right"),
    3: t("mouse.click.middle"),
    4: t("mouse.click.back"),
    5: t("mouse.click.forward"),
  };
}

export function action(b: G300Button): string {
  switch (b.type) {
    case "none":
      return t("mouse.g300.action.none");
    case "mouse":
      return mouseNames()[b.button] ?? t("mouse.g300.action.mouseButton", { n: b.button });
    case "dpi_up":
      return t("mouse.fn.dpiUp");
    case "dpi_down":
      return t("mouse.fn.dpiDown");
    case "dpi_cycle":
      return t("mouse.fn.dpiCycle");
    case "profile_cycle":
      return t("mouse.fn.profileNext");
    case "dpi_shift":
      return t("mouse.g300.action.dpiShift");
    case "dpi_default":
      return t("mouse.fn.dpiDefault");
    case "key": {
      const mods = MODIFIER_NAMES.filter((_, i) => b.modifiers & (1 << i));
      return [...mods, ...(b.key ? [keyLabel(b.key)] : [])].join(" + ");
    }
    case "unknown":
      return t("mouse.g300.action.unknown", { code: b.code.toString(16) });
  }
}

export function colorName(color: string): string {
  const names: Record<string, string> = {
    "#ffffff": t("mouse.color.white"),
    "#ff0000": t("mouse.color.red"),
    "#00ff00": t("mouse.color.green"),
    "#0000ff": t("mouse.color.blue"),
    "#ffff00": t("mouse.color.yellow"),
    "#00ffff": t("mouse.color.cyan"),
    "#ff00ff": t("mouse.color.magenta"),
    "#000000": t("mouse.color.off"),
  };
  return names[color.toLowerCase()] ?? color;
}

/** The profile in words, in English: it goes into the test report. */
export const describe = (p: G300Profile): string => inEnglish(() => describeProfile(p));

function describeProfile(p: G300Profile): string {
  const levels = p.dpi_levels.map((d, i) => (i === p.default_level ? `${d}*` : `${d}`)).join(" / ");
  const buttons = p.buttons.map((b, i) => `${buttonNames()[i]}: ${action(b)}`).join("; ");
  const shift = p.shift_dpi ? `, shift ${p.shift_dpi}` : "";
  return `${colorName(p.color)}, ${p.report_rate_hz ?? "?"} Hz, DPI ${levels}${shift}, ${buttons}`;
}
