// How the user arranges the list of installed apps on App profiles: the folders to look in, the programs added
// by hand, the apps taken off the list, those moved to another category and what was changed of them. Only a matter of the page, so it stays in its local storage.

import type { AppKind, InstalledGame } from "./api";

const STORAGE_KEY = "perihub.appList";
const KINDS: unknown[] = ["game", "office", "design", "code", "internet", "other"] satisfies AppKind[];

interface AppList {
  folders: string[];
  /** The files of the programs added by hand. */
  programs: string[];
  /** By program, in lowercase. */
  hidden: Record<string, boolean>;
  kinds: Record<string, AppKind>;
  /** What replaces the name or the program found, by the program found. */
  edits: Record<string, Partial<Pick<InstalledGame, "name" | "app" | "exe" | "folder">>>;
}

function load(): AppList {
  const list: AppList = { folders: [], programs: [], hidden: {}, kinds: {}, edits: {} };
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}") as Partial<Record<keyof AppList, unknown>> | null;
    const flags = (raw: unknown) => Object.fromEntries(Object.entries(raw ?? {}).filter(([, v]) => typeof v === "boolean"));
    const texts = (raw: unknown) => (Array.isArray(raw) ? raw.filter((f) => typeof f === "string") : []);
    list.folders = texts(saved?.folders);
    list.programs = texts(saved?.programs);
    const isEdit = (v: unknown) => !!v && typeof v === "object" && Object.values(v).every((x) => x === null || typeof x === "string");
    list.edits = Object.fromEntries(Object.entries(saved?.edits ?? {}).filter(([, v]) => isEdit(v)));
    list.hidden = flags(saved?.hidden);
    list.kinds = Object.fromEntries(Object.entries(saved?.kinds ?? {}).filter(([, v]) => KINDS.includes(v)));
  } catch {
    /* storage unavailable or malformed */
  }
  return list;
}

export const appList = $state(load());

export function saveAppList(): void {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(appList));
  } catch {
    /* storage unavailable */
  }
}

/** Reads the list again from local storage (used by tests). */
export function reloadAppList(): void {
  Object.assign(appList, load());
}
