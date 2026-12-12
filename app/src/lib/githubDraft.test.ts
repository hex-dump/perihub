import { describe, expect, it } from "vitest";
import { REQUEST_QUESTIONS, TEST_QUESTIONS, draftFromForm } from "./githubDraft";
import type { Form } from "./reportWizard";

const templates = import.meta.glob("../../../.github/ISSUE_TEMPLATE/{01_test_report,device_request}.yml", {
  eager: true,
  query: "?raw",
  import: "default",
}) as Record<string, string>;
const template = (name: string) => templates[`../../../.github/ISSUE_TEMPLATE/${name}.yml`];

/** The questions of a form's YAML: id, label and whether GitHub shows the answer as a code block or as checkboxes. */
function questions(yaml: string) {
  const out: { id: string; label: string; kind?: string }[] = [];
  for (const block of yaml.split(/\n  - type: /).slice(1)) {
    const type = block.split("\n")[0].trim();
    if (type === "markdown") continue;
    const id = /\n    id: (\S+)/.exec(block)?.[1] ?? "";
    const label = /\n      label: (.+)/.exec(block)?.[1].trim().replace(/^"(.*)"$/, "$1") ?? "";
    const kind = type === "checkboxes" ? "boxes" : /\n      render: text/.test(block) ? "text" : undefined;
    out.push({ id, label, ...(kind ? { kind } : {}) });
  }
  return out;
}

const testForm: Form = {
  base: "https://github.com/hex-dump/perihub/issues/new?template=01_test_report.yml&",
  fields: [
    ["title", "Test report: ASUS ROG Keris"],
    ["device-type", "Mouse"],
    ["brand", "ASUS"],
    ["model", "ASUS ROG Keris"],
    ["usb-id", "0b05:195c"],
    ["connection", "USB cable"],
    ["version", "0.12.0"],
    ["os", "Linux"],
    ["report", "PeriHub 0.12.0 on linux x86_64\nDevice: ASUS ROG Keris"],
  ],
  textField: "report",
  hidden: [],
  block: "",
};

describe("the issue sent from the app", () => {
  it("asks the questions of the forms on GitHub, in their order and with their labels", () => {
    expect(questions(template("01_test_report"))).toEqual(TEST_QUESTIONS);
    expect(questions(template("device_request"))).toEqual(REQUEST_QUESTIONS);
  });

  it("is written as GitHub writes an issue made from the test form", () => {
    const draft = draftFromForm(testForm, "linux x86_64");
    expect(draft.form).toBe("test");
    expect(draft.title).toBe("Test report: ASUS ROG Keris");
    expect(draft.body).toContain("### Device type\n\nMouse\n\n### Brand\n\nASUS");
    expect(draft.body).toContain("### Test report\n\n```text\nPeriHub 0.12.0 on linux x86_64\nDevice: ASUS ROG Keris\n```");
    // The headings tools/triage.py tells the kind of issue by (form_type), and the boxes the app does not tick.
    expect(draft.body).toContain("### What PeriHub shows correctly\n\n_No response_");
    expect(draft.body).toContain("### What is wrong or missing\n\n_No response_");
    expect(draft.body).not.toContain("### Title");
  });

  it("keeps a report with backticks in one code block", () => {
    const form = { ...testForm, fields: testForm.fields.map(([n, v]) => [n, n === "report" ? "a ``` b ```` c" : v] as [string, string]) };
    expect(draftFromForm(form, "linux").body).toContain("`````text\na ``` b ```` c\n`````");
  });

  it("fills in the operating system of a device request, which its link leaves out", () => {
    const form: Form = {
      base: "https://github.com/hex-dump/perihub/issues/new?template=device_request.yml&",
      fields: [
        ["title", "Device request: SONiX USB Keyboard"],
        ["model", "SONiX USB Keyboard"],
        ["device-type", "Keyboard"],
        ["brand", "Other"],
        ["usb-id", "0c45:8006"],
        ["details", "PeriHub 0.12.0 on windows x86_64"],
      ],
      textField: "details",
      hidden: [],
      block: "",
    };
    const draft = draftFromForm(form, "windows x86_64");
    expect(draft.form).toBe("request");
    expect(draft.body.startsWith("### Device model\n\nSONiX USB Keyboard")).toBe(true);
    expect(draft.body).toContain("### Operating system\n\nWindows");
    expect(draft.body).toContain("### What the device can do in its official software\n\n_No response_");
    expect(draft.body).toContain("### What PeriHub saw\n\n```text\nPeriHub 0.12.0 on windows x86_64\n```");
  });
});
