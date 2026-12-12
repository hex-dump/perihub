// The questions of PeriHub's two forms on GitHub, as their YAML has them: an issue sent from the app (issueDraft in
// reportWizard.ts) is written the way GitHub writes an issue made from the form, "### Label" and then the answer, so
// that tools/triage.py reads both the same way (the form's labels are not set through the API: the triage bot sets
// them). githubDraft.test.ts checks these lists against the YAML files.

export interface FormQuestion {
  id: string;
  /** As the form's YAML names it. */
  label: string;
  /** "text": a box GitHub shows as a code block; "boxes": checkboxes, which the app does not tick. */
  kind?: "text" | "boxes";
}

/** .github/ISSUE_TEMPLATE/01_test_report.yml, in order. */
export const TEST_QUESTIONS: FormQuestion[] = [
  { id: "device-type", label: "Device type" },
  { id: "report", label: "Test report", kind: "text" },
  { id: "details", label: "What is wrong or missing" },
  { id: "attachments", label: "Attachments" },
];

/** .github/ISSUE_TEMPLATE/device_request.yml, in order. */
export const REQUEST_QUESTIONS: FormQuestion[] = [
  { id: "model", label: "Device model" },
  { id: "device-type", label: "Device type" },
  { id: "usb-id", label: "USB ID (vendor:product)" },
  { id: "details", label: "What PeriHub saw", kind: "text" },
  { id: "can-do", label: "What the device can do in its official software", kind: "boxes" },
  { id: "features", label: "Anything else it can do, and its official software" },
];
