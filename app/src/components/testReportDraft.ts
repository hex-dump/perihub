import type { MouseInfo, WriteEntry } from "../lib/api";
import type { IssueDraft } from "../lib/githubSend";
import { appFacts, type DeviceFacts, machineReport, machineReportBlock, VENDOR_BRANDS } from "../lib/machineReport";
import { writeLogLines } from "../lib/readOnly.svelte";
import { mergeHidden, redact, type Hidden } from "../lib/redact";
import { issueDraft, prepareForm, reportText } from "../lib/reportWizard";
import { deviceTestFormUrl, mouseUsbId, testFormUrl, type DeviceTestFields } from "../lib/testReport";

export interface PreparedReport {
  draft: IssueDraft;
  copyText: string;
  hidden: Hidden[];
}

export type InferredDeviceType = "Mouse" | "Keyboard" | "Receiver";

const USB_ID = /^[0-9a-f]{4}:[0-9a-f]{4}$/i;
const RECEIVER_LINE = /^Receiver: .*, USB ID ([0-9a-f]{4}:[0-9a-f]{4})\b/im;
const SLOT_LINE = /^Slot (\d+):/im;
const CONNECTION_LINE = /^Connection:\s*(.+)$/im;
const WIRELESS_LINK = /\breceiver\s+([0-9a-f]{4}):([0-9a-f]{4}),\s*slot\s+(\d+),\s*wireless id\s+([0-9a-f]{4})\b/i;
const USB_IN_TEXT = /\b([0-9a-f]{4}:[0-9a-f]{4})\b/i;
const SLOT_IN_TEXT = /\bslot\s+(\d+)\b/i;

const hex = (id: number) => id.toString(16).padStart(4, "0");

/** Infers the GitHub test form's Device type from PeriHub's own report text. */
export function inferDeviceType(report: string): InferredDeviceType | null {
  if (/^Mouse:/m.test(report)) return "Mouse";
  const deviceKind = /^Device: .*\((mouse|keyboard)\)/im.exec(report);
  if (deviceKind) return deviceKind[1].toLowerCase() === "mouse" ? "Mouse" : "Keyboard";
  const kind = /^Kind:\s*(mouse|trackball|keyboard|numpad)\b/im.exec(report);
  if (kind) return /^(mouse|trackball)$/i.test(kind[1]) ? "Mouse" : "Keyboard";
  if (/^Receiver:/m.test(report) && !/^Kind:/m.test(report)) return "Receiver";
  return null;
}

function brandFromUsb(usb: string): string {
  const vendor = Number.parseInt(usb.slice(0, 4), 16);
  return VENDOR_BRANDS[vendor] ?? "Other";
}

function deviceKindOf(deviceType: InferredDeviceType | null): DeviceFacts["kind"] {
  if (deviceType === "Mouse") return "mouse";
  if (deviceType === "Keyboard") return "keyboard";
  if (deviceType === "Receiver") return "receiver";
  return "other";
}

function inferDeviceLink(
  fields: DeviceTestFields,
  usbId: string,
  kind: DeviceFacts["kind"],
): Pick<DeviceFacts, "usb" | "receiver" | "slot" | "connection"> {
  const usb = usbId.toLowerCase();
  const receiverLine = RECEIVER_LINE.exec(fields.report);
  if (receiverLine) {
    const receiver = receiverLine[1].toLowerCase();
    const slotMatch = SLOT_LINE.exec(fields.report);
    return {
      usb,
      receiver,
      slot: slotMatch ? Number(slotMatch[1]) : null,
      connection: kind === "receiver" ? "usb" : "receiver",
    };
  }

  const connLine = CONNECTION_LINE.exec(fields.report)?.[1]?.trim() || fields.connection.trim();
  const wireless = WIRELESS_LINK.exec(connLine);
  if (wireless) {
    const vendor = wireless[1].toLowerCase();
    const receiverPid = wireless[2].toLowerCase();
    const wirelessPid = wireless[4].toLowerCase();
    return {
      usb: `${vendor}:${wirelessPid}`,
      receiver: `${vendor}:${receiverPid}`,
      slot: Number(wireless[3]),
      connection: "receiver",
    };
  }
  if (/bluetooth/i.test(connLine)) {
    return { usb, receiver: null, slot: null, connection: "bluetooth" };
  }
  if (/receiver/i.test(connLine)) {
    const rxMatch = USB_IN_TEXT.exec(connLine);
    const slotMatch = SLOT_IN_TEXT.exec(connLine);
    return {
      usb,
      receiver: rxMatch ? rxMatch[1].toLowerCase() : null,
      slot: slotMatch ? Number(slotMatch[1]) : null,
      connection: "receiver",
    };
  }
  return { usb, receiver: null, slot: null, connection: "usb" };
}

function buildPreparedReport(
  address: string,
  model: string,
  usbId: string,
  version: string,
  system: string,
  deviceFacts: (redactedModel: string, redactedUsbId: string) => DeviceFacts | null,
  writes: WriteEntry[],
  readOnlyOn: boolean,
  names: string[],
): PreparedReport {
  const redactedModel = redact(model.trim(), names);
  const redactedUsbId = redact(usbId.trim(), names);
  const redactedVersion = redact(version, names);
  const facts = deviceFacts(redactedModel.text, redactedUsbId.text);
  const block =
    facts && USB_ID.test(facts.usb) && facts.name
      ? machineReportBlock(machineReport("test", facts, appFacts(redactedVersion.text, system), {}, {}))
      : "";
  const form = prepareForm(address, "", names, writeLogLines(writes, readOnlyOn), block);
  const baseDraft = issueDraft(form);
  const prefix: string[] = [];
  if (redactedModel.text) prefix.push(`### Device model\n\n${redactedModel.text}`);
  if (redactedUsbId.text) prefix.push(`### USB ID (vendor:product)\n\n${redactedUsbId.text}`);
  const body = prefix.length ? `${prefix.join("\n\n")}\n\n${baseDraft.body}` : baseDraft.body;
  return {
    draft: { ...baseDraft, body },
    copyText: reportText(form),
    hidden: mergeHidden([form.hidden, redactedModel.hidden, redactedUsbId.hidden]),
  };
}

/** Builds a full, untruncated, privacy-redacted GitHub issue draft and local copy text for a Logitech mouse. */
export function buildMouseReportDraft(
  mouse: MouseInfo,
  version: string,
  system: string,
  writes: WriteEntry[],
  readOnlyOn: boolean,
  names: string[],
): PreparedReport {
  const model = mouse.model.startsWith("Logitech ") ? mouse.model : `Logitech ${mouse.model}`;
  const usb = mouseUsbId(mouse);
  const bluetooth = typeof mouse.bluetooth === "number";
  const link = bluetooth ? null : mouse.link;
  return buildPreparedReport(
    testFormUrl(mouse, version, system),
    model,
    usb,
    version,
    system,
    (redactedModel, redactedUsbId) => ({
      usb: (link?.wireless_id ? `046d:${hex(link.wireless_id)}` : redactedUsbId).toLowerCase(),
      receiver: link ? `046d:${hex(link.receiver_id)}` : null,
      slot: link?.slot ?? null,
      kind: "mouse",
      brand: "Logitech",
      name: redactedModel,
      connection: bluetooth ? "bluetooth" : link || mouse.receiver ? "receiver" : "usb",
    }),
    writes,
    readOnlyOn,
    names,
  );
}

/** Builds a full, untruncated, privacy-redacted GitHub issue draft and local copy text for any other device test report. */
export function buildDeviceReportDraft(
  fields: DeviceTestFields,
  version: string,
  system: string,
  writes: WriteEntry[],
  readOnlyOn: boolean,
  names: string[],
): PreparedReport {
  const baseUrl = deviceTestFormUrl(fields, version, system);
  const deviceType = inferDeviceType(fields.report);
  const address = deviceType ? `${baseUrl}&device-type=${encodeURIComponent(deviceType)}` : baseUrl;
  const kind = deviceKindOf(deviceType);
  return buildPreparedReport(
    address,
    fields.model,
    fields.usbId,
    version,
    system,
    (redactedModel, redactedUsbId) => {
      const link = inferDeviceLink(fields, redactedUsbId, kind);
      return {
        ...link,
        kind,
        brand: brandFromUsb(link.usb),
        name: redactedModel,
      };
    },
    writes,
    readOnlyOn,
    names,
  );
}
