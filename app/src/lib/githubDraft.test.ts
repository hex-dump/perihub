import { describe, expect, it } from "vitest";
import { REQUEST_QUESTIONS, TEST_QUESTIONS } from "./githubDraft";
import { issueDraft, prepareForm, type Form } from "./reportWizard";
import { splitMachineReport } from "./machineReport";
import { deviceRequestAddress } from "./testReport";
import type { ReportDevice } from "./api";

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

const block = '<!-- perihub:report\n{"v":1,"form":"test","usb":"0b05:195c"}\n-->';
const testForm: Form = {
  base: "https://github.com/hex-dump/perihub/issues/new?template=01_test_report.yml&",
  fields: [
    ["title", "ASUS ROG Keris test report"],
    ["device-type", "Mouse"],
    ["report", "PeriHub 0.12.0 on linux x86_64\nDevice: ASUS ROG Keris"],
  ],
  textField: "report",
  hidden: [],
  block,
};

const keyboard = {
  vendor_id: 0x0c45, product_id: 0x8006, manufacturer: "SONiX", product: "USB Keyboard", bus: "USB",
  collections: [{ interface: 0, usage_page: 1, usage: 6 }], release: 0x0105, usb_interfaces: 2,
  descriptors: [{ interface: 0, hex: "05010906a101", collections: null }], feature_reports: [],
} as unknown as ReportDevice;

/** The headings of an issue, as tools/triage.py finds them (fields). */
const headings = (body: string) => [...body.matchAll(/^### (.+)$/gm)].map((m) => m[1]);

describe("the issue sent from the app", () => {
  it("asks the questions of the short forms on GitHub, in their order and with their labels", () => {
    expect(questions(template("01_test_report"))).toEqual(TEST_QUESTIONS);
    expect(questions(template("device_request"))).toEqual(REQUEST_QUESTIONS);
  });

  it("is written as GitHub writes an issue made from the test form, with the block after everything", () => {
    const draft = issueDraft(testForm);
    expect(draft.form).toBe("test");
    expect(draft.title).toBe("ASUS ROG Keris test report");
    expect(headings(draft.body)).toEqual(TEST_QUESTIONS.map((q) => q.label));
    expect(draft.body).toContain("### Device type\n\nMouse\n\n### Test report");
    expect(draft.body).toContain("### Test report\n\n```text\nPeriHub 0.12.0 on linux x86_64\nDevice: ASUS ROG Keris\n```");
    expect(draft.body).toContain("### What is wrong or missing\n\n_No response_");
    expect(draft.body).toContain("### Attachments\n\n_No response_");
    expect(draft.body.endsWith("_No response_\n\n" + block)).toBe(true);
    expect(draft.body).not.toContain("### Title");
    expect(issueDraft(testForm, "The DPI button does nothing").body).toContain("### What is wrong or missing\n\nThe DPI button does nothing");
  });

  it("keeps a report with backticks in one code block", () => {
    const form = { ...testForm, fields: testForm.fields.map(([n, v]) => [n, n === "report" ? "a ``` b ```` c" : v] as [string, string]) };
    expect(issueDraft(form).body).toContain("`````text\na ``` b ```` c\n`````");
  });

  it("sends a whole device request with the form's headings, its block taken out of the details and put last", () => {
    const form = prepareForm(deviceRequestAddress(keyboard, "0.12.0", "windows x86_64", null, "SONiX Tool"), "", []);
    const draft = issueDraft(form);
    expect(draft.form).toBe("request");
    expect(draft.title).toBe("Device request: SONiX USB Keyboard");
    expect(headings(draft.body)).toEqual(REQUEST_QUESTIONS.map((q) => q.label));
    expect(draft.body.startsWith("### Device model\n\nSONiX USB Keyboard")).toBe(true);
    expect(draft.body).toContain("### USB ID (vendor:product)\n\n0c45:8006");
    expect(draft.body).toContain("### What PeriHub saw\n\n```text\nPeriHub 0.12.0 on windows x86_64");
    expect(draft.body).toContain("### What the device can do in its official software\n\n_No response_");
    expect(draft.body).toContain("### Anything else it can do, and its official software\n\nOfficial software: SONiX Tool");
    // Once, and last, outside the code block.
    expect(draft.body.split("perihub:report")).toHaveLength(2);
    const { text, block: last } = splitMachineReport(draft.body);
    expect(draft.body.endsWith("```\n\n### What the device can do in its official software\n\n_No response_\n\n### Anything else it can do, and its official software\n\nOfficial software: SONiX Tool\n\n" + last)).toBe(true);
    expect(text).not.toContain("perihub:report");
    expect(JSON.parse(last.split("\n")[1])).toMatchObject({
      v: 1, form: "request", usb: "0c45:8006", kind: "keyboard", os: "Windows", software: "SONiX Tool",
      answers: { software_changes_settings: "yes" },
    });
  });
});
