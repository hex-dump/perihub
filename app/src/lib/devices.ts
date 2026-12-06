// The brands and models PeriHub supports, from devices.generated.json (cargo xtask gen writes it
// from the driver tables, and cargo xtask check fails when it is out of date).
import generated from "./devices.generated.json";
import { t } from "./i18n/index.svelte";

export type Level = "supported" | "experimental" | "read_only" | "by_memory_format" | "recognized";

export interface DeviceModel {
  name: string;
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

export const brands: DeviceBrand[] = generated.brands as DeviceBrand[];

/** The models of a brand at each level that has any, most supported first. */
export function byLevel(models: DeviceModel[]) {
  return LEVELS.map((l) => ({ ...l, models: models.filter((m) => m.level === l.level) })).filter(
    (l) => l.models.length > 0,
  );
}
