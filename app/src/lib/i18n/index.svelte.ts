// A small translation layer of our own. English is the source: every message is in locales/en/*.ts and the
// other languages are loaded when chosen. A message is a string with {name} placeholders; a message that depends
// on a count has one variant per plural category of the language, "key.one", "key.other" and so on, picked from
// the `count` parameter (see plural()).
import en from "./locales/en";
import { LANGUAGES, LANGUAGE_KEY, detectLanguage, isLanguageChoice, type LanguageChoice, type LanguageCode } from "./languages";

export { LANGUAGES, LANGUAGE_KEY, detectLanguage, isLanguageChoice };
export type { LanguageChoice, LanguageCode };

/** The messages as written in English. */
export type Messages = Readonly<Record<string, string>>;
type PluralSuffix = "zero" | "one" | "two" | "few" | "many" | "other";
type Base<K extends string> = K extends `${infer B}.${PluralSuffix}` ? B : K;
/** Every key a message can be asked for: plural variants count as their base key. */
export type MessageKey = Base<Extract<keyof typeof en, string>>;
export type Params = Record<string, string | number>;

let forced = false;
/** Runs a function with every message in English: for the text of reports, which the maintainer reads. */
export function inEnglish<T>(run: () => T): T {
  const before = forced;
  forced = true;
  try {
    return run();
  } finally {
    forced = before;
  }
}

const state = $state.raw({ code: "en" as LanguageCode, messages: en as Messages });

/** Languages other than English are loaded when chosen, so that the app does not carry all of them. */
const loaders: Record<Exclude<LanguageCode, "en">, () => Promise<{ default: Messages }>> = {
  de: () => import("./locales/de"),
  es: () => import("./locales/es"),
  fr: () => import("./locales/fr"),
  it: () => import("./locales/it"),
  pl: () => import("./locales/pl"),
  "pt-br": () => import("./locales/pt-br"),
  tr: () => import("./locales/tr"),
  zh: () => import("./locales/zh"),
};

/** Language of the interface now. */
export function currentLanguage(): LanguageCode {
  return state.code;
}

/** Switches the interface to a language (English if it cannot be loaded). */
export async function loadLanguage(code: LanguageCode): Promise<void> {
  let messages: Messages = en;
  let loaded: LanguageCode = "en";
  if (code !== "en") {
    try {
      messages = (await loaders[code]()).default;
      loaded = code;
    } catch {
      /* keeps English */
    }
  }
  state.code = loaded;
  state.messages = messages;
  if (typeof document !== "undefined") document.documentElement.lang = loaded;
}

/** The plural variant to use for a count, among those a message has. */
export function plural(code: LanguageCode, count: number): Intl.LDMLPluralRule {
  try {
    return new Intl.PluralRules(code === "pt-br" ? "pt-BR" : code).select(count);
  } catch {
    return count === 1 ? "one" : "other";
  }
}

/** Fills the {name} placeholders. */
export function fill(message: string, params?: Params): string {
  if (!params) return message;
  return message.replace(/\{(\w+)\}/g, (whole, name: string) => (name in params ? String(params[name]) : whole));
}

/** Translates a message. With a `count` parameter it picks the plural variant of the language. */
export function t(key: MessageKey, params?: Params): string {
  const messages = forced ? (en as Messages) : state.messages;
  const code = forced ? "en" : state.code;
  let message: string | undefined;
  if (params && typeof params.count === "number") {
    message = messages[`${key}.${plural(code, params.count)}`] ?? messages[`${key}.other`];
  }
  message ??= messages[key] ?? (en as Messages)[key] ?? (en as Messages)[`${key}.other`] ?? key;
  return fill(message, params);
}

/** Only for the key lists of the tests. */
export const englishMessages: Messages = en;
