// The brands and models PeriHub supports, from devices.generated.json (cargo xtask gen writes it
// from the driver tables, and cargo xtask check fails when it is out of date).
import { devices } from "../../../site/devices.json";
import generated from "./devices.generated.json";
import { t } from "./i18n/index.svelte";

export type Level = "supported" | "experimental" | "read_only" | "by_memory_format" | "recognized";

export interface DeviceModel {
  name: string;
  closed?: boolean;
  kind: "mouse" | "keyboard" | "receiver";
  level: Level;
}

export interface DeviceBrand {
  brand: string;
  models: DeviceModel[];
}

/** From the most to the least supported. */
/** From the most to the least supported. The words are getters, so that they follow the language. */
export const LEVELS: { level: Level; label: string; note: string }[] = [
  {
    level: "supported",
    get label() {
      return t("shell.level.supported.label");
    },
    get note() {
      return t("shell.level.supported.note");
    },
  },
  {
    level: "experimental",
    get label() {
      return t("shell.level.experimental.label");
    },
    get note() {
      return t("shell.level.experimental.note");
    },
  },
  {
    level: "read_only",
    get label() {
      return t("shell.level.read_only.label");
    },
    get note() {
      return t("shell.level.read_only.note");
    },
  },
  {
    level: "by_memory_format",
    get label() {
      return t("shell.level.by_memory_format.label");
    },
    get note() {
      return t("shell.level.by_memory_format.note");
    },
  },
  {
    level: "recognized",
    get label() {
      return t("shell.level.recognized.label");
    },
    get note() {
      return t("shell.level.recognized.note");
    },
  },
];

export const brands: DeviceBrand[] = generated.brands.map(({ brand, models }) => ({
  brand, models: [...models] as DeviceModel[],
}));

// The public catalogue also includes standalone receivers and revision-specific IDs.
const revisions = new Map<string, typeof devices>();
for (const device of devices) {
  if (device.kind === "receiver") {
    const group = brands.find((b) => b.brand === device.brand);
    if (group && !group.models.some((m) => m.name === device.name)) {
      group.models.push({ name: device.name, kind: "receiver", level: device.level as Level });
    }
  }
  for (const id of device.usb_ids) {
    const key = id.toLowerCase().replace(":", "");
    const entries = revisions.get(key) ?? [];
    entries.push(device);
    revisions.set(key, entries);
  }
}

export function hardwareMatches(normalizedId: string) {
  return revisions.get(normalizedId) ?? [];
}

/** The models of a brand at each level that has any, most supported first. */
export function byLevel(models: DeviceModel[]) {
  return LEVELS.map((l) => ({ ...l, models: models.filter((m) => m.level === l.level) })).filter(
    (l) => l.models.length > 0,
  );
}
