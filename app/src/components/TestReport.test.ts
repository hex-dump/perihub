import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { MouseInfo, WriteEntry } from "../lib/api";
import type { IssueDraft } from "../lib/githubSend";

const api = vi.hoisted(() => ({
  appSettings: vi.fn(),
  writeLog: vi.fn(),
  openTestForm: vi.fn(),
}));
const copyText = vi.hoisted(() => vi.fn());
const githubSendProps = vi.hoisted(() => [] as Array<Record<string, unknown>>);

vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));
vi.mock("../lib/clipboard", () => ({ copyText }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: async () => "0.14.0" }));
vi.mock("./GithubSend.svelte", () => ({
  default: (anchor: Comment, props: Record<string, unknown>) => {
    githubSendProps.push({
      draft: props.draft,
      previewOpen: props.previewOpen,
      hasFallback: "fallback" in props && props.fallback !== undefined,
    });
    const el = document.createElement("div");
    el.dataset.testid = "github-send";
    const draft = props.draft as IssueDraft | null;
    el.textContent = draft ? `${draft.title}\n${draft.body}` : "";
    anchor.parentNode?.insertBefore(el, anchor);
  },
}));

import { splitMachineReport } from "../lib/machineReport";
import { readOnly } from "../lib/readOnly.svelte";
import TestReport from "./TestReport.svelte";
import { buildMouseReportDraft } from "./testReportDraft";

const baseMouse = (overrides: Partial<MouseInfo> = {}): MouseInfo => ({
  model: "G502 HERO",
  name: "G502 HERO Gaming Mouse",
  product_id: 0xc08b,
  receiver: false,
  link: null,
  bluetooth: null,
  verified: false,
  experimental: true,
  writable: true,
  switches_back: false,
  writable_format: true,
  receiver_confirmed: false,
  cable_confirmed: false,
  bluetooth_confirmed: false,
  host_mode: false,
  profile_list: "own",
  pending_undo: false,
  firmware: [{ kind: 0, name: "MPM", version: "127.3.10" }],
  onboard: {
    profile_count: 5,
    button_count: 11,
    memory_model: 1,
    profile_format: 3,
    macro_format: 1,
    sector_count: 16,
    sector_size: 256,
    rom_profile_count: 3,
    has_gshift: true,
    has_dpi_shift: true,
  },
  dpi: { min: 100, max: 25600, step: 50, list: [] },
  report_rates_ms: [1, 2, 4, 8],
  led_zones: [],
  features: [],
  read_errors: [],
  ...overrides,
});

const writes: WriteEntry[] = [
  { time: Date.UTC(2026, 0, 1, 12, 0, 0), device: "G502 HERO", kind: "dpi", data: "", bytes: 16, result: "ok" },
];

beforeEach(() => {
  vi.clearAllMocks();
  githubSendProps.length = 0;
  readOnly.on = false;
  api.appSettings.mockResolvedValue({
    system: "linux x86_64",
    build: "test/g502@abc1234",
    config_dir: "/home/alice/.config/perihub",
    log_dir: "/home/alice/.local/share/perihub",
  });
  api.writeLog.mockResolvedValue(writes);
  api.openTestForm.mockResolvedValue(undefined);
  copyText.mockResolvedValue(undefined);
});

afterEach(() => {
  cleanup();
});

describe("buildMouseReportDraft", () => {
  it("builds a full untruncated, redacted draft with Device model, USB ID and test headings", () => {
    const longTranscript = Array.from({ length: 400 }, (_, i) => `tx ${i}: 10 ff 00 01 02 03 04 05`).join("\n");
    const mouse = baseMouse({
      name: "Alice's G502 at /home/alice/dev serial: SN12345678",
      transcript: longTranscript,
    });
    const prepared = buildMouseReportDraft(mouse, "0.14.0", "linux x86_64", writes, false, ["alice"]);

    expect(prepared.draft.form).toBe("test");
    expect(prepared.draft.title).toBe("G502 HERO test report");
    expect(prepared.draft.body).toContain("### Device model\n\nLogitech G502 HERO");
    expect(prepared.draft.body).toContain("### USB ID (vendor:product)\n\n046d:c08b");
    expect(prepared.draft.body).toContain("### Device type\n\nMouse");
    expect(prepared.draft.body).toContain("### Test report\n\n```text\n");
    expect(prepared.draft.body).toContain("### What is wrong or missing\n\n_No response_");
    expect(prepared.draft.body).toContain("### Attachments\n\n_No response_");
    // Full untruncated transcript is preserved (far beyond 8 KB URL limit).
    expect(prepared.draft.body).toContain("tx 399: 10 ff 00 01 02 03 04 05");
    expect(prepared.draft.body).toContain("Writes this session: 1 sent, 0 refused:");
    // Privacy redaction applies to both draft and local copy.
    expect(prepared.draft.body).not.toContain("/home/alice/");
    expect(prepared.draft.body).not.toContain("SN12345678");
    expect(prepared.draft.body).toContain("/home/[user]/dev");
    expect(prepared.draft.body).toContain("serial: [id hidden]");
    expect(prepared.copyText).not.toContain("/home/alice/");
    expect(prepared.copyText).not.toContain("SN12345678");
    expect(prepared.hidden.length).toBeGreaterThan(0);

    const parsedDraft = splitMachineReport(prepared.draft.body);
    const parsedCopy = splitMachineReport(prepared.copyText);
    expect(parsedDraft.block).toBeTruthy();
    expect(parsedCopy.block).toBe(parsedDraft.block);
    expect(prepared.draft.body.endsWith(`\n\n${parsedDraft.block}`)).toBe(true);
    expect(prepared.draft.body.split("perihub:report").length).toBe(2);
    expect(JSON.parse(parsedDraft.block.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "046d:c08b",
      receiver: null,
      slot: null,
      kind: "mouse",
      brand: "Logitech",
      name: "Logitech G502 HERO",
      connection: "usb",
      version: "0.14.0",
      build: null,
      os: "Linux",
      answers: {},
      checks: {},
    });
  });

  it("sets receiver, slot, wireless usb id, bluetooth transport, and redacted values in machineReportBlock", () => {
    const wirelessMouse = baseMouse({
      model: "alice's G903 HERO serial: SN99887766",
      product_id: 0xc091,
      receiver: true,
      link: { receiver_id: 0xc539, slot: 1, wireless_id: 0x4087 },
    });
    const wireless = buildMouseReportDraft(
      wirelessMouse,
      "0.14.0 (test build test/g903@abc1234)",
      "windows x86_64",
      writes,
      false,
      ["alice"],
    );
    const wirelessBlock = splitMachineReport(wireless.draft.body).block;
    expect(wirelessBlock).not.toContain("alice");
    expect(wirelessBlock).not.toContain("SN99887766");
    expect(JSON.parse(wirelessBlock.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "046d:4087",
      receiver: "046d:c539",
      slot: 1,
      kind: "mouse",
      brand: "Logitech",
      name: "Logitech [user]'s G903 HERO serial: [id hidden]",
      connection: "receiver",
      version: "0.14.0",
      build: "test/g903@abc1234",
      os: "Windows",
      answers: {},
      checks: {},
    });

    const btMouse = baseMouse({
      model: "G604",
      product_id: 0xc539,
      receiver: false,
      link: null,
      bluetooth: 0xb024,
    });
    const bt = buildMouseReportDraft(btMouse, "0.14.0", "linux x86_64", writes, false, []);
    const btBlock = splitMachineReport(bt.draft.body).block;
    expect(JSON.parse(btBlock.split("\n")[1])).toEqual({
      v: 1,
      form: "test",
      usb: "046d:b024",
      receiver: null,
      slot: null,
      kind: "mouse",
      brand: "Logitech",
      name: "Logitech G604",
      connection: "bluetooth",
      version: "0.14.0",
      build: null,
      os: "Linux",
      answers: {},
      checks: {},
    });
  });
});

describe("TestReport", () => {
  it("opens preview-first GithubSend without fallback or browser issue forms", async () => {
    render(TestReport, { props: { mouse: baseMouse(), compact: true } });

    const sendButton = screen.getByRole("button", { name: "Send test report" });
    await waitFor(() => expect(sendButton.hasAttribute("disabled")).toBe(false));
    expect(screen.queryByTestId("github-send")).toBeNull();
    expect(screen.queryByRole("button", { name: "Open test form" })).toBeNull();

    await fireEvent.click(sendButton);

    await waitFor(() => expect(screen.getByTestId("github-send")).toBeTruthy());
    expect(api.openTestForm).not.toHaveBeenCalled();
    expect(githubSendProps).toHaveLength(1);
    expect(githubSendProps[0].previewOpen).toBe(true);
    expect(githubSendProps[0].hasFallback).toBe(false);
    const draft = githubSendProps[0].draft as IssueDraft;
    expect(draft.form).toBe("test");
    expect(draft.title).toBe("G502 HERO test report");
    expect(draft.body).toContain("### Device model\n\nLogitech G502 HERO");
    expect(draft.body).toContain("### USB ID (vendor:product)\n\n046d:c08b");
    expect(draft.body).toContain("PeriHub 0.14.0 (test build test/g502@abc1234) on linux x86_64");
  });

  it("keeps local copy for diagnostics with privacy redaction and ManualCopy fallback", async () => {
    const mouse = baseMouse({ read_errors: ["failed reading /home/alice/foo"] });
    render(TestReport, { props: { mouse } });

    const copyButton = screen.getByRole("button", { name: "Copy test report" });
    await waitFor(() => expect(copyButton.hasAttribute("disabled")).toBe(false));

    await fireEvent.click(copyButton);
    await waitFor(() => expect(copyText).toHaveBeenCalledTimes(1));
    const copiedText = copyText.mock.calls[0][0] as string;
    expect(copiedText).toContain("Mouse: G502 HERO");
    expect(copiedText).toContain("/home/[user]/foo");
    expect(copiedText).not.toContain("/home/alice/");
    expect(api.openTestForm).not.toHaveBeenCalled();

    copyText.mockRejectedValueOnce(new Error("clipboard blocked"));
    await fireEvent.click(screen.getByRole("button", { name: /Copy|Copied/ }));
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("clipboard blocked"));
    expect(screen.getByLabelText("Report text, to copy by hand")).toBeTruthy();
  });
});
