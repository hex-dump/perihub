// Appearance: the theme, accent color and corner style. Kept by prefs.svelte.ts and shown on <html> as
// data-theme (never "system"), data-accent, data-corners and data-layout, which styles.css turns into colors and geometry.
// public/theme-init.js does the same before the first paint and must read the same keys.

import { t } from "./i18n/index.svelte";

export type ThemeChoice = "system" | "dark" | "light" | "oled" | "nordic" | "retro";
export type ResolvedTheme = "dark" | "light" | "oled" | "nordic" | "retro";
export type AccentId = "orange" | "blue" | "green" | "purple" | "pink" | "teal";
export type CornerStyle = "rounded" | "sharp";
/** Where the pages are listed: at the side, or at the top with a section of the mouse at a time. */
export type LayoutId = "sidebar" | "topbar";

export interface ThemeMeta {
  id: ThemeChoice;
  label: string;
  description: string;
  /** Preview swatch colors [bg, sidebar, surface, line, text] for the Appearance picker. */
  preview: [string, string, string, string, string];
}

export const THEMES: ThemeMeta[] = [
  { id: "system", get label() { return t("settings.theme.system"); }, get description() { return t("settings.theme.systemDesc"); }, preview: ["#111214", "#15171b", "#f5f4f0", "#373d48", "#f0f1f4"] },
  { id: "dark", get label() { return t("settings.theme.dark"); }, get description() { return t("settings.theme.darkDesc"); }, preview: ["#0b0b0c", "#0b0b0c", "#17181a", "#27282c", "#faf8f4"] },
  { id: "light", get label() { return t("settings.theme.light"); }, get description() { return t("settings.theme.lightDesc"); }, preview: ["#f4f3ef", "#ebe9e2", "#ffffff", "#dcd9d0", "#171614"] },
  { id: "oled", get label() { return t("settings.theme.oled"); }, get description() { return t("settings.theme.oledDesc"); }, preview: ["#000000", "#07080a", "#0d0f12", "#22262e", "#f5f6f8"] },
  { id: "nordic", get label() { return t("settings.theme.nordic"); }, get description() { return t("settings.theme.nordicDesc"); }, preview: ["#131820", "#171e28", "#1d2532", "#2b3748", "#edf2f7"] },
  { id: "retro", get label() { return t("settings.theme.retro"); }, get description() { return t("settings.theme.retroDesc"); }, preview: ["#13120f", "#181612", "#1f1c17", "#342f26", "#f2ede2"] },
];

export const CORNERS: { id: CornerStyle; label: string }[] = [
  { id: "rounded", get label() { return t("settings.corner.rounded"); } },
  { id: "sharp", get label() { return t("settings.corner.sharp"); } },
];

export const LAYOUTS: { id: LayoutId; label: string }[] = [
  { id: "sidebar", get label() { return t("settings.layout.sidebar"); } },
  { id: "topbar", get label() { return t("settings.layout.topbar"); } },
];

/** `swatch` is the accent on the dark theme; styles.css has the colors the interface really uses. */
export const ACCENTS: { id: AccentId; label: string; swatch: string }[] = [
  { id: "orange", get label() { return t("settings.accent.orange"); }, swatch: "#ff6a2b" },
  { id: "blue", get label() { return t("settings.accent.blue"); }, swatch: "#4f9dff" },
  { id: "green", get label() { return t("settings.accent.green"); }, swatch: "#9ccf3a" },
  { id: "purple", get label() { return t("settings.accent.purple"); }, swatch: "#ac8aff" },
  { id: "pink", get label() { return t("settings.accent.pink"); }, swatch: "#ff5fa2" },
  { id: "teal", get label() { return t("settings.accent.teal"); }, swatch: "#22c8e4" },
];

export const THEME_KEY = "perihub.theme";
export const ACCENT_KEY = "perihub.accent";
export const CORNERS_KEY = "perihub.corners";
export const LAYOUT_KEY = "perihub.pageLayout";

export const isTheme = (v: unknown): v is ThemeChoice => THEMES.some((t) => t.id === v);
export const isAccent = (v: unknown): v is AccentId => ACCENTS.some((a) => a.id === v);
export const isCornerStyle = (v: unknown): v is CornerStyle => CORNERS.some((c) => c.id === v);
export const isLayout = (v: unknown): v is LayoutId => LAYOUTS.some((l) => l.id === v);

const LIGHT_QUERY = "(prefers-color-scheme: light)";

/** The system's query, or null where the webview has no matchMedia. */
export function systemQuery(): MediaQueryList | null {
  return typeof window !== "undefined" && typeof window.matchMedia === "function" ? window.matchMedia(LIGHT_QUERY) : null;
}

declare global {
  interface Window {
    /** Linux: the desktop's theme as the XDG portal says it (system_theme.rs sets it before the page runs and the
     * "system-theme" event keeps it), because WebKitGTK answers matchMedia from the GTK theme's name. */
    __PERIHUB_SYSTEM_THEME__?: "dark" | "light";
  }
}

/** What the app reported for the desktop, if it did. */
export function reportedTheme(): "dark" | "light" | null {
  const v = typeof window !== "undefined" ? window.__PERIHUB_SYSTEM_THEME__ : undefined;
  return v === "dark" || v === "light" ? v : null;
}

/** Keeps what the "system-theme" event says: a theme, or nothing when the desktop has no preference to read. */
export function setReportedTheme(v: unknown) {
  if (v === "dark" || v === "light") window.__PERIHUB_SYSTEM_THEME__ = v;
  else delete window.__PERIHUB_SYSTEM_THEME__;
}

/** What the app reported, else matchMedia; dark unless either says light, as it was before there was a choice. */
export function resolveTheme(choice: ThemeChoice): ResolvedTheme {
  if (choice !== "system") return choice;
  return reportedTheme() ?? (systemQuery()?.matches ? "light" : "dark");
}

/** Native window chrome is either light or dark; all dark-surface themes map to "dark". */
export function nativeThemeOf(choice: ThemeChoice): "dark" | "light" {
  return resolveTheme(choice) === "light" ? "light" : "dark";
}

/** WebKitGTK: the window has no "follow the system" that works (see __PERIHUB_SYSTEM_THEME__), so it is told. */
export const isLinux = () => typeof navigator !== "undefined" && /Linux/.test(navigator.userAgent) && !/Android/.test(navigator.userAgent);

export function applyToDocument(choice: ThemeChoice, accent: AccentId, corners: CornerStyle = "rounded", layout: LayoutId = "sidebar") {
  const root = document.documentElement;
  root.dataset.theme = resolveTheme(choice);
  root.dataset.accent = accent;
  root.dataset.corners = corners;
  root.dataset.layout = layout;
}

/** Tells the window, so what the system draws (title bar, menus) matches. System gives the choice back to it,
 * except on Linux, where null would only turn the GTK dark preference off: the resolved theme is set. */
export async function setNativeTheme(choice: ThemeChoice) {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setTheme(choice === "system" && !isLinux() ? null : nativeThemeOf(choice));
  } catch {
    /* not in the app, or the system cannot: the interface still follows the choice */
  }
}
