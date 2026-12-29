import { describe, expect, it, afterEach } from "vitest";
import { LANGUAGES, detectLanguage, englishMessages, fill, loadLanguage, plural, t, currentLanguage } from "./index.svelte";

const PLURAL = /^(.*)\.(zero|one|two|few|many|other)$/;
const base = (key: string) => PLURAL.exec(key)?.[1] ?? key;
const placeholders = (message: string) => new Set([...message.matchAll(/\{(\w+)\}/g)].map((m) => m[1]));

const codes = LANGUAGES.map((language) => language.code).filter((code) => code !== "en");
const catalogues = import.meta.glob("./locales/*/index.ts", { eager: true }) as Record<string, { default: Record<string, string> }>;
const messagesOf = (code: string) => catalogues[`./locales/${code}/index.ts`].default;

const english = englishMessages as Record<string, string>;
const bases = [...new Set(Object.keys(english).map(base))];
const pluralBases = new Set(Object.keys(english).filter((key) => PLURAL.test(key)).map(base));
// What every English variant of a message fills in, by its base key.
const wantedPlaceholders = new Map<string, Set<string>>();
for (const [key, message] of Object.entries(english)) {
  const names = wantedPlaceholders.get(base(key)) ?? new Set<string>();
  for (const name of placeholders(message)) names.add(name);
  wantedPlaceholders.set(base(key), names);
}

describe("the English catalogue", () => {
  it("writes a plural message with an other variant", () => {
    for (const key of pluralBases) expect(english[`${key}.other`], key).toBeTypeOf("string");
  });

  it("is used: every key appears as a string literal in the source", () => {
    const sources = import.meta.glob(["../../**/*.ts", "../../**/*.svelte", "!../../**/*.test.ts", "!./locales/**"], {
      eager: true,
      query: "?raw",
      import: "default",
    }) as Record<string, string>;
    const text = Object.values(sources).join("\n");
    const unused = bases.filter((key) => !text.includes(`"${key}"`) && !text.includes(`'${key}'`) && !text.includes(`\`${key}\``));
    expect(unused).toEqual([]);
  });
});

describe.each(codes)("the %s catalogue", (code) => {
  const messages = () => messagesOf(code);

  it("has every message and no other", () => {
    const own = new Set(Object.keys(messages()).map(base));
    expect(bases.filter((key) => !own.has(key))).toEqual([]);
    expect([...own].filter((key) => !bases.includes(key))).toEqual([]);
  });

  it("has the plural variants of its language", () => {
    const categories = new Intl.PluralRules(code === "pt-br" ? "pt-BR" : code).resolvedOptions().pluralCategories;
    const missing: string[] = [];
    for (const key of pluralBases) {
      for (const category of categories) if (typeof messages()[`${key}.${category}`] !== "string") missing.push(`${key}.${category}`);
    }
    expect(missing).toEqual([]);
    for (const key of Object.keys(messages())) {
      if (!pluralBases.has(base(key))) expect(PLURAL.test(key), key).toBe(false);
    }
  });

  it("keeps the placeholders", () => {
    const wrong: string[] = [];
    for (const [key, message] of Object.entries(messages())) {
      const wanted = wantedPlaceholders.get(base(key)) ?? new Set<string>();
      const own = placeholders(message);
      const plain = !pluralBases.has(base(key));
      if ([...own].some((name) => !wanted.has(name)) || (plain && [...wanted].some((name) => !own.has(name)))) wrong.push(key);
    }
    expect(wrong).toEqual([]);
  });

  it("is not empty and not English by accident", () => {
    const same = Object.entries(messages()).filter(([key, message]) => message === "" || (message === english[key] && message.length > 40));
    expect(same.map(([key]) => key)).toEqual([]);
  });

  it("keeps key-group labels distinct", () => {
    for (const prefix of ["devices.keys.group.", "devices.keyGroup.", "devices.remap."]) {
      const entries = Object.entries(messages()).filter(([key]) =>
        prefix === "devices.remap."
          ? ["devices.remap.keys", "devices.remap.modifiers", "devices.remap.media"].includes(key)
          : key.startsWith(prefix),
      );
      const values = entries.map(([, value]) => value);
      expect(new Set(values).size, `${code}: ${prefix}`).toBe(values.length);
    }
  });
});

describe("t", () => {
  afterEach(() => loadLanguage("en"));

  it("fills placeholders and leaves unknown ones", () => {
    expect(fill("{a} and {b}", { a: 1 })).toBe("1 and {b}");
  });

  it("picks the plural variant of the language", () => {
    expect(plural("en", 1)).toBe("one");
    expect(plural("en", 2)).toBe("other");
    expect(plural("pl", 5)).toBe("many");
    expect(plural("pl", 2)).toBe("few");
    expect(plural("pt-br", 0)).toBe("one");
  });

  it("falls back to the key when nothing is known", () => {
    // @ts-expect-error not a real key
    expect(t("nothing.here")).toBe("nothing.here");
  });

  it("switches language", async () => {
    await loadLanguage("it");
    expect(currentLanguage()).toBe("it");
    expect(document.documentElement.lang).toBe("it");
  });
});

describe("detectLanguage", () => {
  it("takes the first language we have", () => {
    expect(detectLanguage(["ja-JP", "de-AT", "en"])).toBe("de");
    expect(detectLanguage(["pt-PT"])).toBe("pt-br");
    expect(detectLanguage(["pt_BR"])).toBe("pt-br");
    expect(detectLanguage(["it"])).toBe("it");
    expect(detectLanguage(["zh-CN"])).toBe("zh");
    expect(detectLanguage(["zh_TW", "en"])).toBe("zh");
  });
  it("is English otherwise", () => {
    expect(detectLanguage(["ja", "ko"])).toBe("en");
    expect(detectLanguage([])).toBe("en");
  });
});
