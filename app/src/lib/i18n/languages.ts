// The languages of the interface: the same as the website (site/i18n), with the name each one writes for itself.
export const LANGUAGES = [
  { code: "en", name: "English" },
  { code: "de", name: "Deutsch" },
  { code: "es", name: "Español" },
  { code: "fr", name: "Français" },
  { code: "it", name: "Italiano" },
  { code: "pl", name: "Polski" },
  { code: "pt-br", name: "Português (Brasil)" },
  { code: "tr", name: "Türkçe" },
  { code: "zh", name: "简体中文" },
] as const;

export type LanguageCode = (typeof LANGUAGES)[number]["code"];
/** What is saved: a language, or "system" to follow the language of the system. */
export type LanguageChoice = LanguageCode | "system";

export const LANGUAGE_KEY = "perihub.language";

export function isLanguageChoice(value: unknown): value is LanguageChoice {
  return value === "system" || LANGUAGES.some((language) => language.code === value);
}

/** The language of the interface for a list of preferred locales (such as navigator.languages): the first one we have. */
export function detectLanguage(locales: readonly string[]): LanguageCode {
  for (const locale of locales) {
    const tag = locale.toLowerCase().replace("_", "-");
    const exact = LANGUAGES.find((language) => language.code === tag);
    if (exact) return exact.code;
    const primary = tag.split("-")[0];
    if (primary === "pt") return "pt-br";
    const near = LANGUAGES.find((language) => language.code === primary);
    if (near) return near.code;
  }
  return "en";
}
