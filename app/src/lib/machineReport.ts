// The machine-readable block at the end of every test report and device request: what the triage bot and the tools
// read, where the text above it is for people. It is an HTML comment, so GitHub does not show it where the issue is
// rendered (inside a form's code block it is shown as it is, as the last lines). This file is the only place that
// writes it (machineReport, machineReportBlock) and the only place in the app that reads it back (splitMachineReport);
// tools/triage.py reads it with read_block.
//
//   <!-- perihub:report
//   {"v":1,"form":"request","usb":"1b80:b50c",...}
//   -->

/** What a user answered: yes, no, not sure, or the question was not asked. */
export type Answer = "yes" | "no" | "unsure" | "skipped";
/** What the app checked itself. */
export type CheckResult = "passed" | "failed" | "skipped" | "n/a";

/** What the block says about the device itself. */
export interface DeviceFacts {
  /** The device's own USB id, or its receiver's when the device has none of its own. */
  usb: string;
  /** The receiver's USB id for a device behind one. */
  receiver: string | null;
  slot: number | null;
  kind: "mouse" | "keyboard" | "receiver" | "other";
  brand: string;
  name: string;
  connection: "usb" | "receiver" | "bluetooth";
}

/** The app that writes the report: the version alone, the test build apart ("test/x@abc1234", null for a release),
 * and the system as the app names it ("linux x86_64"). */
export interface AppFacts {
  version: string;
  build: string | null;
  system: string;
}

export interface MachineReport extends DeviceFacts {
  v: 1;
  /** A test report ("test") or a device request ("request"). */
  form: "test" | "request";
  version: string;
  build: string | null;
  os: "Windows" | "Linux" | "Other";
  answers: Record<string, Answer>;
  checks: Record<string, CheckResult>;
  /** The family of the save test, when the device has one. */
  family?: string;
  /** The program the user named as the one that changes the settings of a device PeriHub sees no settings channel on. */
  software?: string;
}

/** The brands the forms list, by USB vendor id. */
export const VENDOR_BRANDS: Record<number, string> = {
  0x046d: "Logitech", 0x1038: "SteelSeries", 0x1b1c: "Corsair", 0x1532: "Razer", 0x0b05: "ASUS",
};

/** "0.9.5 (test build test/x@abc1234)" as reportVersion writes it, taken apart. */
export function splitVersion(text: string): { version: string; build: string | null } {
  const m = /^(\S+) \(test build (\S+)\)$/.exec(text.trim());
  return m ? { version: m[1], build: m[2] } : { version: text.trim(), build: null };
}

/** The app's facts from the version as the report's first line says it and the system. */
export function appFacts(version: string, system: string): AppFacts {
  return { ...splitVersion(version), system };
}

/** "windows x86_64", "Windows 11 x86_64" or "linux x86_64" as the report's first line says it, by name. */
export function osName(system: string): MachineReport["os"] {
  if (/windows/i.test(system)) return "Windows";
  if (/linux/i.test(system)) return "Linux";
  return "Other";
}

/** The block's contents, for a test report or a request alike. */
export function machineReport(
  form: MachineReport["form"],
  device: DeviceFacts,
  app: AppFacts,
  answers: Record<string, Answer>,
  checks: Record<string, CheckResult>,
  more: { family?: string; software?: string } = {},
): MachineReport {
  return {
    v: 1,
    form,
    ...device,
    version: app.version,
    build: app.build,
    os: osName(app.system),
    answers,
    checks,
    ...(more.family ? { family: more.family } : {}),
    ...(more.software ? { software: more.software } : {}),
  };
}

/** What may not stand in the block as it is: a name comes from the device, so nothing in it may close the comment. */
const UNSAFE = /[<>&\u{2028}\u{2029}]/gu;

/** The block: one line of JSON between the two comment marks. <, > and & are written as unicode escapes, which
 * JSON reads back as the same characters. */
export function machineReportBlock(report: MachineReport): string {
  const json = JSON.stringify(report).replace(UNSAFE, (c) => "\\u" + c.codePointAt(0)!.toString(16).padStart(4, "0"));
  return "<!-- perihub:report\n" + json + "\n-->";
}

const BLOCK = /\n*<!-- perihub:report\n[^\n]*\n-->/;

/** A text with its block taken out (the last lines of a request's details, or the end of a report), and the block,
 * "" when it has none. The text around it is joined again as it was. */
export function splitMachineReport(text: string): { text: string; block: string } {
  const m = BLOCK.exec(text);
  if (!m) return { text, block: "" };
  const block = m[0].replace(/^\n+/, "");
  return { text: text.slice(0, m.index) + text.slice(m.index + m[0].length), block };
}
