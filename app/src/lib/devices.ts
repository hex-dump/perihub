import { models } from "../../../site/catalog-index.json";
import { t } from "./i18n/index.svelte";

export type Level = "supported" | "experimental" | "read_only" | "by_memory_format" | "recognized";

export interface DeviceModel {
  name: string;
  closed?: boolean;
  aliases?: string[];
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

export const brands: DeviceBrand[] = [];
type Revision = { brand: string; name: string; level: string; linux: { kind: string } };
const revisions = new Map<string, Revision[]>();
for (const { brand, name, kind, level, variants, aliases } of models) {
  let group = brands.find((b) => b.brand === brand);
  if (!group) {
    group = { brand, models: [] };
    brands.push(group);
  }
  group.models.push({ name, kind: kind as DeviceModel["kind"], level: level as Level, aliases });
  for (const variant of variants) {
    const ids = [...variant.usb_ids];
    if ("wireless_id" in variant) ids.push(variant.wireless_id);
    if ("bluetooth_id" in variant) ids.push(variant.bluetooth_id);
    const keys = new Set(ids.filter((id): id is string => !!id)
      .flatMap((id) => [id.replace(":", ""), id.slice(-4)]));
    for (const key of keys) {
      const entries = revisions.get(key) ?? [];
      entries.push({ brand, name, level: variant.level, linux: variant.linux });
      revisions.set(key, entries);
    }
  }
}

brands.sort((a, b) => a.brand.localeCompare(b.brand, "en"));
for (const b of brands) b.models.sort((x, y) => x.name.localeCompare(y.name, "en", { numeric: true }));

export function hardwareMatches(normalizedId: string) {
  return revisions.get(normalizedId) ?? [];
}

/** The models of a brand at each level that has any, most supported first. */
export function byLevel(models: DeviceModel[]) {
  return LEVELS.map((l) => ({ ...l, models: models.filter((m) => m.level === l.level) })).filter(
    (l) => l.models.length > 0,
  );
}
