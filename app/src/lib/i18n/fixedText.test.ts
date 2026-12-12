import { describe, expect, it } from "vitest";

// A message that is not in a catalogue is never translated, and the catalogue tests cannot see it: they
// only check the keys that exist. This looks for English words written straight into the templates of
// the pages and components that were moved to the catalogues, so that they do not creep back.
const sources = import.meta.glob(
  [
    "../../components/LogitechGKeys.svelte",
    "../../components/UpdateNotice.svelte",
    "../../pages/DeviceReport.svelte",
    "../../pages/LogitechDevice.svelte",
  ],
  { eager: true, query: "?raw", import: "default" },
) as Record<string, string>;

/** Words that are not translated on purpose: names and what the GitHub form calls its own fields. */
const KEPT = new Set(["What PeriHub saw", "HID++", "Easy-Switch", "PeriHub", "USBPcap", "DPI"]);

/** The text between tags and the titles of the elements, without the script, the style and the comments. */
function fixedText(source: string): string[] {
  const template = source
    .replace(/<script[\s\S]*?<\/script>/g, "")
    .replace(/<style[\s\S]*?<\/style>/g, "")
    .replace(/<!--[\s\S]*?-->/g, "");
  const found: string[] = [];
  for (const match of template.matchAll(/>([^<>{}]*)(?=<)/g)) found.push(match[1].trim());
  for (const match of template.matchAll(/\b(?:title|aria-label|placeholder|alt)="([^"{}]*)"/g)) found.push(match[1].trim());
  return found.filter((text) => /[A-Za-z]{3,}/.test(text) && !KEPT.has(text));
}

describe("the templates of translated pages", () => {
  for (const [path, source] of Object.entries(sources)) {
    it(`${path.split("/").pop()} has no English text written in it`, () => {
      expect(fixedText(source)).toEqual([]);
    });
  }
});
