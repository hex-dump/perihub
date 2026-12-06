import type { DeviceStatus } from "./api";
import { t } from "./i18n/index.svelte";

/** One line per connected device for Settings → Devices (also what people copy when asking for support). */
export function deviceLines(status: DeviceStatus): string[] {
  const lines: string[] = [];
  const line = (name: string, state: string) => t("shell.deviceLine.line", { name, state });
  const firmware = (text: string | null | undefined) =>
    text ? t("shell.deviceLine.firmware", { version: text }) : t("shell.deviceLine.connected");
  if (status.keyboard) lines.push(line(status.keyboard.name, t("shell.deviceLine.firmware", { version: status.keyboard.firmware })));
  if (status.mouse) {
    const versions = status.mouse.firmware.map((f) => `${f.name} ${f.version}`).join(", ");
    lines.push(line(status.mouse.model, versions || t("shell.deviceLine.connected")));
  }
  if (status.g300) lines.push(line(status.g300.model, t("shell.deviceLine.connected")));
  for (const d of status.corsair) lines.push(line(d.model, firmware(d.firmware)));
  for (const d of status.peripherals) lines.push(line(`${d.brand} ${d.model}`, firmware(d.firmware)));
  for (const d of status.qmk) {
    const state = d.open
      ? t("shell.deviceLine.open")
      : d.denied
        ? t("shell.deviceLine.denied")
        : d.enabled
          ? t("shell.deviceLine.connected")
          : t("shell.deviceLine.notTurnedOn");
    lines.push(line(`${d.brand} ${d.name}`, state));
  }
  for (const r of status.receivers) lines.push(line(r.name, r.denied ? t("shell.deviceLine.denied") : t("shell.deviceLine.connected")));
  if (status.mouse_asleep && !status.mouse) lines.push(line(status.mouse_asleep, t("shell.deviceLine.asleep")));
  if (status.unsupported_keyboard && !status.keyboard) lines.push(line(status.unsupported_keyboard, t("shell.deviceLine.notSupportedYet")));
  for (const error of [status.keyboard_error, status.mouse_error, status.g300_error, status.corsair_error, status.peripheral_error]) {
    if (error && !lines.includes(error)) lines.push(error);
  }
  if (!lines.length) lines.push(status.scanned ? t("shell.deviceLine.none") : t("shell.deviceLine.looking"));
  return lines;
}
