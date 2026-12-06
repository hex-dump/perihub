import type { MouseRestore } from "./api";
import { t } from "./i18n/index.svelte";

/** What a backup was taken before, from its label. */
export function describeBackup(label: string): string {
  if (label === "restore") return t("dialogs.backups.label.restore");
  if (label === "directory") return t("dialogs.backups.label.directory");
  if (label === "keymap") return t("dialogs.backups.label.keymap");
  const profile = /^profile(\d+)$/.exec(label);
  if (profile) return t("dialogs.backups.label.profile", { n: profile[1] });
  const factory = /^factory(\d+)$/.exec(label);
  if (factory) return t("dialogs.backups.label.factory", { n: factory[1] });
  return label;
}

function list(items: string[]): string {
  return items.length <= 1 ? items.join("") : t("dialogs.backups.and", { head: items.slice(0, -1).join(", "), last: items[items.length - 1] });
}

/** The message shown after restoring a mouse backup. */
export function mouseRestoreMessage(restore: MouseRestore): string {
  const parts: string[] = [];
  if (restore.profiles.length === 1) parts.push(t("dialogs.backups.profiles", { count: 1, list: String(restore.profiles[0]) }));
  else if (restore.profiles.length > 1) parts.push(t("dialogs.backups.profiles", { count: restore.profiles.length, list: list(restore.profiles.map(String)) }));
  if (restore.macros) parts.push(t("dialogs.backups.macros"));
  if (restore.directory) parts.push(t("dialogs.backups.directory"));
  if (!parts.length) return t("dialogs.backups.mouseNothing");
  return t("dialogs.backups.restored", { parts: list(parts) });
}

/** The message shown after restoring a key mapping backup. */
export function keymapRestoreMessage(keys: number): string {
  if (keys === 0) return t("dialogs.backups.keymapNothing");
  return t("dialogs.backups.keys", { count: keys });
}
