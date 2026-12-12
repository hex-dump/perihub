// The issue for a form as PeriHub fills it in today, written the way GitHub writes an issue made from that form:
// "### Label", then the answer. tools/triage.py reads issues by those headings, so an issue sent from the app is read
// as one made in the browser (the form's labels are not set through the API: the triage bot sets them).
//
// For now: the one place that makes the issue's title and body. It is to be replaced by issueDraft() of
// reportWizard.ts (with the machine-readable block) once that lands.
import type { Form } from "./reportWizard";
import type { IssueDraft } from "./githubSend";

interface Question {
  id: string;
  /** As the form's YAML names it. */
  label: string;
  /** "text": a box GitHub shows as a code block; "boxes": checkboxes, which the app does not tick. */
  kind?: "text" | "boxes";
}

/** .github/ISSUE_TEMPLATE/01_test_report.yml, in order. */
export const TEST_QUESTIONS: Question[] = [
  { id: "device-type", label: "Device type" },
  { id: "brand", label: "Brand" },
  { id: "model", label: "Device" },
  { id: "usb-id", label: "USB ID (vendor:product)" },
  { id: "connection", label: "Connection" },
  { id: "version", label: "PeriHub version" },
  { id: "os", label: "Operating system" },
  { id: "report", label: "Test report", kind: "text" },
  { id: "matches", label: "What PeriHub shows correctly", kind: "boxes" },
  { id: "saving", label: "Saving, if you tried it", kind: "boxes" },
  { id: "notices", label: "Messages and errors" },
  { id: "details", label: "What is wrong or missing" },
];

/** .github/ISSUE_TEMPLATE/device_request.yml, in order. */
export const REQUEST_QUESTIONS: Question[] = [
  { id: "model", label: "Device model" },
  { id: "device-type", label: "Device type" },
  { id: "brand", label: "Brand" },
  { id: "usb-id", label: "USB ID (vendor:product)" },
  { id: "details", label: "What PeriHub saw", kind: "text" },
  { id: "can-do", label: "What the device can do in its official software", kind: "boxes" },
  { id: "features", label: "Anything else it can do" },
  { id: "software", label: "Official software it uses" },
  { id: "os", label: "Operating system" },
  { id: "testing", label: "Testing", kind: "boxes" },
];

const NO_ANSWER = "_No response_";

/** A code block that the text cannot end early: its fence is longer than any run of backticks in it. */
function codeBlock(text: string): string {
  const longest = Math.max(0, ...(text.match(/`+/g) ?? []).map((run) => run.length));
  const fence = "`".repeat(Math.max(3, longest + 1));
  return `${fence}text\n${text}\n${fence}`;
}

/** "Windows" or "Linux", as the request form's dropdown has them, from the app's system ("linux x86_64"). */
function systemName(system: string): string {
  if (/^windows/i.test(system)) return "Windows";
  if (/^linux/i.test(system)) return "Linux";
  return "";
}

/** The issue for a form of the app, with every answer it has. `system`: the app's, for the request form's
 * Operating system, which its link leaves out. */
export function draftFromForm(form: Form, system: string): IssueDraft {
  const request = form.base.includes("template=device_request.yml");
  const values = new Map(form.fields);
  const sections = (request ? REQUEST_QUESTIONS : TEST_QUESTIONS).map((q) => {
    const value = (values.get(q.id) ?? (q.id === "os" ? systemName(system) : "")).trim();
    const answer = !value || q.kind === "boxes" ? NO_ANSWER : q.kind === "text" ? codeBlock(value) : value;
    return `### ${q.label}\n\n${answer}`;
  });
  return { form: request ? "request" : "test", title: values.get("title") ?? "", body: sections.join("\n\n") };
}
