import { LANGUAGE_KEY, currentLanguage, detectLanguage, isLanguageChoice, loadLanguage, type LanguageChoice } from "./i18n/index.svelte";
import {
  ACCENT_KEY,
  CORNERS_KEY,
  LAYOUT_KEY,
  THEME_KEY,
  applyToDocument,
  isAccent,
  isCornerStyle,
  isLayout,
  isTheme,
  isLinux,
  setNativeTheme,
  setReportedTheme,
  systemQuery,
  type AccentId,
  type CornerStyle,
  type LayoutId,
  type ThemeChoice,
} from "./theme";

// Interface preferences stored in the embedded browser (convenience only: if missing, defaults are used).

function saved<T extends string>(key: string, valid: (v: unknown) => v is T, fallback: T): T {
  try {
    const value = localStorage.getItem(key);
    if (valid(value)) return value;
  } catch {
    /* storage unavailable */
  }
  return fallback;
}

export const prefs = $state({
  theme: saved<ThemeChoice>(THEME_KEY, isTheme, "system"),
  accent: saved<AccentId>(ACCENT_KEY, isAccent, "orange"),
  corners: saved<CornerStyle>(CORNERS_KEY, isCornerStyle, "rounded"),
  layout: saved<LayoutId>(LAYOUT_KEY, isLayout, "sidebar"),
  language: saved<LanguageChoice>(LANGUAGE_KEY, isLanguageChoice, "system"),
});

function systemLanguages(): readonly string[] {
  return typeof navigator === "undefined" ? [] : navigator.languages?.length ? navigator.languages : [navigator.language];
}

/** The language of the interface: the one chosen in Settings, or the system's. */
export function resolvedLanguage() {
  return prefs.language === "system" ? detectLanguage(systemLanguages()) : prefs.language;
}

function store(key: string, value: string) {
  try {
    localStorage.setItem(key, value);
  } catch {
    /* storage unavailable */
  }
}

export function setTheme(theme: ThemeChoice) {
  prefs.theme = theme;
  store(THEME_KEY, theme);
  applyToDocument(prefs.theme, prefs.accent, prefs.corners, prefs.layout);
  void setNativeTheme(theme);
}

/** Changes the language of the interface and keeps the choice. */
export async function setLanguage(language: LanguageChoice) {
  prefs.language = language;
  store(LANGUAGE_KEY, language);
  await loadLanguage(resolvedLanguage());
}

/** Loads the language of the interface. Call once at startup, before the first screen. */
export async function initLanguage() {
  if (currentLanguage() !== resolvedLanguage()) await loadLanguage(resolvedLanguage());
}

export function setAccent(accent: AccentId) {
  prefs.accent = accent;
  store(ACCENT_KEY, accent);
  applyToDocument(prefs.theme, prefs.accent, prefs.corners, prefs.layout);
}

export function setCorners(corners: CornerStyle) {
  prefs.corners = corners;
  store(CORNERS_KEY, corners);
  applyToDocument(prefs.theme, prefs.accent, prefs.corners, prefs.layout);
}

export function setLayout(layout: LayoutId) {
  prefs.layout = layout;
  store(LAYOUT_KEY, layout);
  applyToDocument(prefs.theme, prefs.accent, prefs.corners, prefs.layout);
}

/** Shows the saved theme, accent and corner style, and follows the system while the theme is "System". Call once at startup. */
export function initTheme(): () => void {
  applyToDocument(prefs.theme, prefs.accent, prefs.corners, prefs.layout);
  // The system is already what the window follows, unless a choice made it differ or it cannot (Linux).
  if (prefs.theme !== "system" || isLinux()) void setNativeTheme(prefs.theme);
  const onChange = () => {
    if (prefs.theme !== "system") return;
    applyToDocument(prefs.theme, prefs.accent, prefs.corners, prefs.layout);
    if (isLinux()) void setNativeTheme(prefs.theme);
  };
  const query = systemQuery();
  query?.addEventListener("change", onChange);
  // Linux: the desktop's theme as the app reads it from the portal (system_theme.rs). It is kept even when the
  // choice is not System, so that choosing System later starts from it.
  let stopped = false;
  let unlisten: (() => void) | undefined;
  void import("@tauri-apps/api/event")
    .then(({ listen }) =>
      listen<string | null>("system-theme", (event) => {
        setReportedTheme(event.payload);
        onChange();
      }),
    )
    .then((off) => (stopped ? off() : (unlisten = off)))
    .catch(() => {
      /* not in the app */
    });
  return () => {
    stopped = true;
    unlisten?.();
    query?.removeEventListener("change", onChange);
  };
}
