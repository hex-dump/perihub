import { parse } from "svelte/compiler";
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

/** The text written in the template and the titles of its elements. Svelte's own parser finds them, so the
 * script, the style and the comments are left out by construction. Text that touches a {expression} is a
 * sentence the catalogue already builds, and is skipped as before. */
function fixedText(source: string): string[] {
  const found: string[] = [];
  const visit = (node: unknown): void => {
    if (Array.isArray(node)) {
      node.forEach(visit);
      return;
    }
    if (!node || typeof node !== "object") return;
    const n = node as Record<string, unknown>;
    if (n.type === "Fragment") {
      const nodes = n.nodes as Array<{ type: string; data?: string }>;
      nodes.forEach((child, i) => {
        const touchesExpression = [nodes[i - 1], nodes[i + 1]].some((next) => next?.type === "ExpressionTag");
        if (child.type === "Text" && !touchesExpression) found.push((child.data ?? "").trim());
      });
    } else if (n.type === "Attribute" && ["title", "aria-label", "placeholder", "alt"].includes(n.name as string)) {
      const value = n.value;
      if (Array.isArray(value) && value.every((part) => part.type === "Text")) found.push(value.map((part) => part.data).join("").trim());
    }
    for (const [key, child] of Object.entries(n)) if (key !== "type") visit(child);
  };
  visit(parse(source, { modern: true }).fragment);
  return found.filter((text) => /[A-Za-z]{3,}/.test(text) && !KEPT.has(text));
}

describe("the templates of translated pages", () => {
  for (const [path, source] of Object.entries(sources)) {
    it(`${path.split("/").pop()} has no English text written in it`, () => {
      expect(fixedText(source)).toEqual([]);
    });
  }
});
