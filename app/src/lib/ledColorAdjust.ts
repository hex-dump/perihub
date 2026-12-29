import type { MouseInfo } from "./api";
import { G502_HERO } from "./keys";

const HEX_COLOR = /^#[0-9a-fA-F]{6}$/;

/**
 * Physical LED color adjustment is opt-in and only offered for the wired G502 HERO (0xc08b).
 */
export function supportsPhysicalLedAdjustment(
  info: Pick<MouseInfo, "product_id" | "receiver" | "bluetooth">,
): boolean {
  return info.product_id === G502_HERO && !info.receiver && info.bluetooth == null;
}

/** sRGB inverse transfer function (EOTF): maps normalized sRGB [0, 1] to linear [0, 1]. */
export function srgbInverseTransfer(u: number): number {
  const clamped = Math.min(1, Math.max(0, u));
  return clamped <= 0.04045 ? clamped / 12.92 : ((clamped + 0.055) / 1.055) ** 2.4;
}

/**
 * Mixes a raw #rrggbb color with its peak-normalized sRGB inverse-transfer counterpart.
 * - amountPercent <= 0 returns the original color verbatim (exact undo).
 * - Preserves black (#000000), peak brightness (max channel), and pure primaries/secondaries/neutrals.
 * - Reduces washed-out midtones on linear PWM LEDs as amountPercent increases toward 100.
 */
export function adjustPhysicalLedColor(rawHex: string, amountPercent: number): string {
  if (!HEX_COLOR.test(rawHex)) return rawHex;
  const amount = Math.min(100, Math.max(0, amountPercent));
  if (amount === 0) return rawHex;

  const r = parseInt(rawHex.slice(1, 3), 16);
  const g = parseInt(rawHex.slice(3, 5), 16);
  const b = parseInt(rawHex.slice(5, 7), 16);
  const peak = Math.max(r, g, b);
  if (peak === 0) return "#000000";

  const mix = amount / 100;
  const adjustChannel = (c: number) => {
    const linearPeakScaled = peak * srgbInverseTransfer(c / peak);
    return Math.round(c + (linearPeakScaled - c) * mix);
  };

  const toByte = (v: number) => Math.min(255, Math.max(0, v)).toString(16).padStart(2, "0");
  return `#${toByte(adjustChannel(r))}${toByte(adjustChannel(g))}${toByte(adjustChannel(b))}`;
}
