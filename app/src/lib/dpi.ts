import type { MouseInfo, ProfileSettings } from "./api";

export const MAX_LEVELS = 5;

/** Profile format 10 (issue #490): apply_format10 refuses another number of levels, and saves one rate for both connections. */
export const isFormat10 = (info: MouseInfo) => info.onboard.profile_format === 10 && info.writable;

/** The nearest value the mouse offers. */
export function snapDpi(caps: MouseInfo["dpi"], value: number): number {
  // Values that are not evenly spaced come as a list.
  if (caps.list.length) return caps.list.reduce((best, v) => (Math.abs(v - value) < Math.abs(best - value) ? v : best));
  const step = caps.step || 1;
  const snapped = Math.round((value - caps.min) / step) * step + caps.min;
  return Math.min(caps.max, Math.max(caps.min, snapped));
}

/** The value a number of steps away; on a list, the next ones of the list. */
export function stepDpi(caps: MouseInfo["dpi"], dpi: number, steps: number): number {
  if (!caps.list.length) return snapDpi(caps, dpi + steps * (caps.step || 1));
  const at = caps.list.indexOf(snapDpi(caps, dpi)) + steps;
  return caps.list[Math.min(caps.list.length - 1, Math.max(0, at))];
}

export function removeLevel(settings: ProfileSettings, i: number) {
  settings.dpi_levels.splice(i, 1);
  const n = settings.dpi_levels.length;
  if (settings.default_dpi_index >= n) settings.default_dpi_index = n - 1;
  if (settings.shift_dpi_index >= n) settings.shift_dpi_index = 0;
}
