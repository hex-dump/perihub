import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  githubStatus: vi.fn(),
  githubSignInStart: vi.fn(),
  githubSignInWait: vi.fn(),
  githubSignInCancel: vi.fn(),
  githubSubmitReport: vi.fn(),
  githubOpen: vi.fn(),
  githubOpenIssue: vi.fn(),
  copyText: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import { t } from "../lib/i18n/index.svelte";
import GithubSend, { resetGithubSendForTest } from "./GithubSend.svelte";

const draft = { form: "test" as const, title: "Test report: ASUS ROG Keris", body: "### Test report\n\n```text\nPeriHub 0.12.0\n```" };
const settle = () => vi.advanceTimersByTimeAsync(0);
const click = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));

/** A promise the test resolves or rejects when it wants. */
function later<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((a, b) => ((resolve = a), (reject = b)));
  return { promise, resolve, reject };
}

beforeEach(() => {
  localStorage.clear();
  vi.useFakeTimers();
  vi.clearAllMocks();
  resetGithubSendForTest();
  api.githubStatus.mockResolvedValue({ configured: true, signed_in: false, remembered: false });
  api.githubSignInStart.mockResolvedValue({ user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device", expires_in: 900 });
  api.githubSignInCancel.mockResolvedValue(undefined);
  api.githubOpen.mockResolvedValue(undefined);
  api.githubOpenIssue.mockResolvedValue(undefined);
  api.copyText.mockResolvedValue(undefined);
  api.githubSubmitReport.mockResolvedValue({ number: 312, url: "https://github.com/hex-dump/perihub/issues/312", commented: false });
});
afterEach(async () => {
  cleanup();
  await vi.runAllTimersAsync();
  vi.useRealTimers();
});

describe("Send to GitHub", () => {
  it("starts with collapsed preview before Send, keeps public notice and collapsed preview after code actions on sign-in, and creates an issue", async () => {
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    const scrollIntoView = vi.fn();
    Element.prototype.scrollIntoView = scrollIntoView;
    const onsent = vi.fn();
    render(GithubSend, { props: { draft, onsent } });
    await settle();
    expect(document.body.textContent).toContain(t("settings.github.intro"));
    expect(document.body.textContent).toContain(t("settings.github.routing"));
    const details = document.querySelector("details") as HTMLDetailsElement;
    expect(details).toBeTruthy();
    expect(details.open).toBe(false);
    expect(screen.queryByRole("textbox", { name: "Comment (optional)" })).toBeNull();
    expect(document.querySelectorAll("button.primary").length).toBe(1);
    const sendBtn = screen.getByRole("button", { name: "Send to GitHub" });
    expect(sendBtn.classList.contains("primary")).toBe(true);
    expect(details.compareDocumentPosition(sendBtn) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(document.body.textContent).toContain("Test report: ASUS ROG Keris");
    expect(document.querySelector("pre")?.textContent).toBe(draft.body);
    expect(screen.queryByRole("button", { name: /open the form/i })).toBeNull();
    expect(screen.queryByRole("radio")).toBeNull();
    expect(screen.queryByRole("button", { name: /existing issue/i })).toBeNull();

    await click("Send to GitHub");
    await settle();
    const codeEl = screen.getByLabelText("Code to type on GitHub");
    expect(codeEl.textContent).toBe("WDJB-MJHT");
    expect(document.activeElement).toBe(codeEl);
    expect(scrollIntoView).toHaveBeenCalledWith({ block: "nearest" });
    // Public identity notice and collapsed preview stay available on login without an extra card;
    // send/note actions are hidden while signing in.
    expect(document.body.textContent).toContain(t("settings.github.intro"));
    expect(document.querySelector(".card")).toBeNull();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Sending…" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Add a comment with the report" })).toBeNull();
    // Copy, open, and cancel stay visible right next to the code, followed by the collapsed preview.
    const codePanel = codeEl.closest("[role='region']") as HTMLElement;
    expect(codePanel).toBeTruthy();
    expect(codePanel.contains(screen.getByRole("button", { name: "Copy code" }))).toBe(true);
    expect(codePanel.contains(screen.getByRole("button", { name: "Open github.com/login/device" }))).toBe(true);
    expect(codePanel.contains(screen.getByRole("button", { name: "Cancel" }))).toBe(true);
    const signInDetails = document.querySelector("details") as HTMLDetailsElement;
    expect(signInDetails).toBeTruthy();
    expect(signInDetails.open).toBe(false);
    expect(codePanel.compareDocumentPosition(signInDetails) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(signInDetails.textContent).toContain(draft.title);
    expect(signInDetails.querySelector("pre")?.textContent).toBe(draft.body);

    expect(api.githubOpen).toHaveBeenCalledWith("device");
    await click("Copy code");
    expect(api.copyText).toHaveBeenCalledWith("WDJB-MJHT");
    expect(api.githubSubmitReport).not.toHaveBeenCalled();
    wait.resolve();
    await settle();
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledWith(draft.title, draft.body);
    expect(onsent).toHaveBeenCalledWith({ number: 312, url: "https://github.com/hex-dump/perihub/issues/312", commented: false });
    expect(document.body.textContent).toContain("Sent: issue #312 is on GitHub");
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.queryByRole("button", { name: /open the form/i })).toBeNull();
    const sentDetails = document.querySelector("details") as HTMLDetailsElement;
    expect(sentDetails).toBeTruthy();
    expect(sentDetails.open).toBe(false);
    const open = screen.getByRole("button", { name: "Open issue #312" });
    expect(open.classList.contains("primary")).toBe(true);
    await click("Open issue #312");
    expect(api.githubOpenIssue).toHaveBeenCalledWith(312);
  });

  it("shows the commented receipt when the backend comments on an existing issue and remembers it across reopens", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const result = { number: 455, url: "https://github.com/hex-dump/perihub/issues/455#issuecomment-2", commented: true };
    api.githubSubmitReport.mockResolvedValueOnce(result);
    const onsent = vi.fn();
    const view = render(GithubSend, { props: { draft, onsent } });
    await settle();
    await click("Send to GitHub");
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledWith(draft.title, draft.body);
    expect(onsent).toHaveBeenCalledWith(result);
    expect(document.body.textContent).toContain("your comment was added to issue #455");
    expect(screen.getByRole("button", { name: "Open issue #455" }).classList.contains("primary")).toBe(true);
    view.unmount();
    render(GithubSend, { props: { draft: { ...draft } } });
    await settle();
    expect(document.body.textContent).toContain("your comment was added to issue #455");
    expect(screen.getByRole("button", { name: "Open issue #455" })).toBeTruthy();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(1);
  });

  it("blocks back-to-back clicks and remembers the sent issue across panel reopens", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const view = render(GithubSend, { props: { draft } });
    await settle();
    const button = screen.getByRole("button", { name: "Send to GitHub" });
    button.click();
    button.click();
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.getByRole("button", { name: "Open issue #312" }).classList.contains("primary")).toBe(true);
    // Closing and reopening the panel even after RESEND_DELAY still remembers the sent issue.
    view.unmount();
    await vi.advanceTimersByTimeAsync(5000);
    render(GithubSend, { props: { draft: { ...draft } } });
    await settle();
    expect(document.body.textContent).toContain("issue #312 is on GitHub");
    expect(screen.getByRole("button", { name: "Open issue #312" }).classList.contains("primary")).toBe(true);
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(1);
  });

  it("allows sending normally when the draft changes", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const view = render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByRole("button", { name: "Open issue #312" })).toBeTruthy();
    api.githubSubmitReport.mockResolvedValueOnce({ number: 313, url: "https://github.com/hex-dump/perihub/issues/313", commented: false });
    await view.rerender({ draft: { ...draft, body: `${draft.body}\nExtra note` } });
    await settle();
    expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy();
    await click("Send to GitHub");
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("button", { name: "Open issue #313" }).classList.contains("primary")).toBe(true);
  });

  it("shares a pending POST across panels and remembers the result after remounting", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const post = later<{ number: number; url: string; commented: boolean }>();
    api.githubSubmitReport.mockReturnValueOnce(post.promise);
    const view = render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    view.unmount();
    const reopened = render(GithubSend, { props: { draft: { ...draft } } });
    await vi.advanceTimersByTimeAsync(5000);
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    await click("Sending…");
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(1);
    post.resolve({ number: 314, url: "https://github.com/hex-dump/perihub/issues/314", commented: false });
    await vi.advanceTimersByTimeAsync(2100);
    expect(screen.getByRole("button", { name: "Open issue #314" }).classList.contains("primary")).toBe(true);
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    reopened.unmount();
    render(GithubSend, { props: { draft: { ...draft } } });
    await settle();
    expect(screen.getByRole("button", { name: "Open issue #314" })).toBeTruthy();
  });

  it("does not automatically retry a lost response and warns before another send", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubSubmitReport.mockRejectedValueOnce({ code: "network", detail: "timeout" });
    render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("may already have received");
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    await vi.advanceTimersByTimeAsync(1999);
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(1);
    const retry = screen.getByRole("button", { name: "Send again" }) as HTMLButtonElement;
    expect(retry.disabled).toBe(false);
    await click("Send again");
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("button", { name: "Open issue #312" }).classList.contains("primary")).toBe(true);
  });

  it("ignores a successful sign-in arriving after cancellation", async () => {
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await click("Cancel");
    wait.resolve();
    await settle();
    expect(api.githubSubmitReport).not.toHaveBeenCalled();
  });

  it("asks for a new code when GitHub no longer takes the sign-in (revoked token)", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubSubmitReport.mockRejectedValueOnce({ code: "signed_out", detail: "Bad credentials (401)" });
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await settle();
    expect(document.body.textContent).toContain("no longer accepts PeriHub's sign-in");
    expect(screen.getByLabelText("Code to type on GitHub").textContent).toBe("WDJB-MJHT");
    wait.resolve();
    await settle();
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(document.body.textContent).toContain("issue #312");
  });

  it("shows errors without any browser form fallback and keeps Send to GitHub available", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubSubmitReport.mockRejectedValue({ code: "issues_off", detail: "Issues are disabled for this repo (410)" });
    render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("Issues are turned off");
    expect(screen.getByRole("alert").textContent).toContain("(410)");
    expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: /open the form/i })).toBeNull();
  });

  it("cancels the sign-in, restores draft and note without error, and returns focus to Send to GitHub", async () => {
    api.githubSignInWait.mockReturnValue(new Promise(() => {}));
    render(GithubSend, { props: { draft } });
    await settle();
    await click("Add a comment with the report");
    const note = screen.getByRole("textbox", { name: "Comment (optional)" }) as HTMLTextAreaElement;
    expect(document.activeElement).toBe(note);
    await fireEvent.input(note, { target: { value: "Tested on USB-C port" } });

    await click("Send to GitHub");
    await settle();
    const codeEl = screen.getByLabelText("Code to type on GitHub");
    expect(document.activeElement).toBe(codeEl);
    expect(screen.queryByRole("textbox", { name: "Comment (optional)" })).toBeNull();
    const signInDetails = document.querySelector("details") as HTMLDetailsElement;
    expect(signInDetails).toBeTruthy();
    expect(signInDetails.open).toBe(false);
    expect(signInDetails.querySelector("pre")?.textContent).toContain("Tested on USB-C port");

    await click("Cancel");
    await settle();
    expect(api.githubSignInCancel).toHaveBeenCalled();
    expect(screen.queryByLabelText("Code to type on GitHub")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
    const restoredNote = screen.getByRole("textbox", { name: "Comment (optional)" }) as HTMLTextAreaElement;
    expect(restoredNote.value).toBe("Tested on USB-C port");
    expect(document.querySelector("details")).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Send to GitHub" }));
  });

  it("restores draft and note with an error notice when sign-in fails", async () => {
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft } });
    await settle();
    await click("Add a comment with the report");
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), {
      target: { value: "Keep this comment after expiry" },
    });

    await click("Send to GitHub");
    await settle();
    expect(screen.getByLabelText("Code to type on GitHub")).toBeTruthy();
    const signInDetails = document.querySelector("details") as HTMLDetailsElement;
    expect(signInDetails).toBeTruthy();
    expect(signInDetails.open).toBe(false);

    wait.reject({ code: "expired", detail: "" });
    await settle();
    expect(screen.queryByLabelText("Code to type on GitHub")).toBeNull();
    expect(screen.getByRole("alert").textContent).toContain("code expired");
    expect((screen.getByRole("textbox", { name: "Comment (optional)" }) as HTMLTextAreaElement).value).toBe(
      "Keep this comment after expiry",
    );
    expect(document.querySelector("details")).toBeTruthy();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Send to GitHub" }));
  });

  it("ends a waiting sign-in when the page closes", async () => {
    api.githubSignInWait.mockReturnValue(new Promise(() => {}));
    const view = render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    view.unmount();
    expect(api.githubSignInCancel).toHaveBeenCalled();
  });

  it("shows the notConfigured error with no fallback in a build without the GitHub App", async () => {
    api.githubStatus.mockResolvedValue({ configured: false, signed_in: false, remembered: false });
    render(GithubSend, { props: { draft } });
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("not set up in this build");
    expect(screen.queryByRole("button", { name: /open the form/i })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });

  it("shows the tooLong error with no fallback for a report too long for one issue", async () => {
    render(GithubSend, { props: { draft: { ...draft, body: "x".repeat(65537) } } });
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("longer than GitHub takes in one issue");
    expect(screen.queryByRole("button", { name: /open the form/i })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });

  it("adds an optional user comment before the machine-readable block, updates preview and size checks, and resets on deviceKey change", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const block = '<!-- perihub:report\n{"v":1,"form":"test"}\n-->';
    const withBlock = { ...draft, body: `${draft.body}\n\n${block}` };
    const view = render(GithubSend, { props: { draft: withBlock, deviceKey: "0b05:195c" } });
    await settle();
    await click("Add a comment with the report");
    expect(screen.getByRole("textbox", { name: "Comment (optional)" })).toBeTruthy();
    // Empty note can be hidden cleanly.
    await click("Hide");
    expect(screen.queryByRole("textbox", { name: "Comment (optional)" })).toBeNull();
    await click("Add a comment with the report");
    const reopened = screen.getByRole("textbox", { name: "Comment (optional)" });
    await fireEvent.input(reopened, { target: { value: "  Tested on USB cable, no error seen.  " } });
    const expectedBody = `${draft.body}\n\n### Comment\n\nTested on USB cable, no error seen.\n\n${block}`;
    expect(document.querySelector("pre")?.textContent).toBe(expectedBody);
    expect(screen.queryByRole("button", { name: "Hide" })).toBeNull();
    expect(document.querySelectorAll("button.primary").length).toBe(1);

    // Switching deviceKey resets the note.
    await view.rerender({ draft: withBlock, deviceKey: "046d:c08b" });
    await settle();
    expect(screen.queryByRole("textbox", { name: "Comment (optional)" })).toBeNull();
    expect(document.querySelector("pre")?.textContent).toBe(withBlock.body);

    // Re-add note and submit.
    await click("Add a comment with the report");
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), {
      target: { value: "Tested on USB cable, no error seen." },
    });
    await click("Send to GitHub");
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledWith(withBlock.title, expectedBody);

    // Verify fitsIssue updates with the user note length and shows tooLong without fallback.
    cleanup();
    resetGithubSendForTest();
    render(GithubSend, { props: { draft: { ...draft, body: "a".repeat(65500) } } });
    await settle();
    await click("Add a comment with the report");
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), { target: { value: "x".repeat(50) } });
    expect(screen.getByRole("alert").textContent).toContain("longer than GitHub takes in one issue");
    expect(screen.queryByRole("button", { name: /open the form/i })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });

  it("recovers from rejected generic/disavowed model via focused inline input, live preview update, explicit retry, and resets on device change", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const block = '<!-- perihub:report\n{"v":1,"form":"test","usb":"258a:013b","answers":{"name":"no"}}\n-->';
    const genericDraft = {
      form: "test" as const,
      title: "USB Optical Mouse test report",
      body: `### Device type\n\nMouse\n\n### Test report\n\n\`\`\`text\nUSB ID: 258a:013b\n\`\`\`\n\n${block}`,
    };
    const exactModelError = {
      code: "rejected",
      detail: "cannot identify an exact device model for this report; enter the exact brand and model name before submitting",
    };

    // Other rejected errors must NOT show the exact-model input.
    api.githubSubmitReport.mockRejectedValueOnce({ code: "rejected", detail: "issue #42 is locked" });
    const view = render(GithubSend, { props: { draft: genericDraft, deviceKey: "258a:013b" } });
    await settle();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("issue #42 is locked");
    expect(screen.queryByRole("textbox", { name: t("settings.report.exactModel") })).toBeNull();

    // Add an optional note before triggering the exact-model rejection.
    await click("Add a comment with the report");
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), {
      target: { value: "Tested on Linux" },
    });

    // Trigger the exact rejected-model error.
    api.githubSubmitReport.mockRejectedValueOnce(exactModelError);
    await click("Send to GitHub");
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("alert").textContent).toContain("cannot identify an exact device model");

    const modelInput = screen.getByRole("textbox", { name: t("settings.report.exactModel") }) as HTMLInputElement;
    expect(modelInput.placeholder).toBe(t("settings.report.exactModelPlaceholder"));
    expect(document.activeElement).toBe(modelInput);

    // Send stays disabled while empty or generic, and no silent retry happens.
    const sendBtn = () => screen.getByRole("button", { name: "Send to GitHub" }) as HTMLButtonElement;
    expect(sendBtn().disabled).toBe(true);
    await fireEvent.input(modelInput, { target: { value: "USB Optical Mouse" } });
    await settle();
    expect(sendBtn().disabled).toBe(true);
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);

    // Enter a valid retail model (with markdown/tag/URL noise to verify sanitization):
    // preview updates live, draft stays inspectable, input stays visible, no silent retry.
    await fireEvent.input(modelInput, { target: { value: "### Keychron Q1 Pro @octocat https://evil.com" } });
    await settle();
    expect(sendBtn().disabled).toBe(false);
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("textbox", { name: t("settings.report.exactModel") })).toBe(modelInput);
    const details = document.querySelector("details") as HTMLDetailsElement;
    expect(details).toBeTruthy();
    expect(details.textContent).toContain("Keychron Q1 Pro test report");
    const previewBody = document.querySelector("pre")?.textContent ?? "";
    expect(previewBody.startsWith("### Device model\n\nKeychron Q1 Pro\n\n### Device type")).toBe(true);
    expect(previewBody).toContain("USB ID: 258a:013b");
    expect(previewBody).toContain("### Comment\n\nTested on Linux");
    expect(previewBody.endsWith(block)).toBe(true);
    expect(previewBody.match(/^### Device model$/gm)?.length).toBe(1);

    // Editing again updates without duplicating ### Device model.
    await fireEvent.input(modelInput, { target: { value: "Keychron Q1 Max" } });
    await settle();
    const updatedBody = document.querySelector("pre")?.textContent ?? "";
    expect(updatedBody.startsWith("### Device model\n\nKeychron Q1 Max\n\n### Device type")).toBe(true);
    expect(updatedBody.match(/^### Device model$/gm)?.length).toBe(1);

    // Explicit retry sends the updated canonical title and body, then hides the input on sent.
    await click("Send to GitHub");
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(3);
    expect(api.githubSubmitReport).toHaveBeenLastCalledWith("Keychron Q1 Max test report", updatedBody);
    expect(screen.queryByRole("textbox", { name: t("settings.report.exactModel") })).toBeNull();
    expect(screen.getByRole("button", { name: "Open issue #312" })).toBeTruthy();

    // Switching deviceKey resets and hides the exact-model input.
    api.githubSubmitReport.mockRejectedValueOnce(exactModelError);
    await view.rerender({ draft: genericDraft, deviceKey: "046d:c08b" });
    await settle();
    expect(screen.queryByRole("textbox", { name: t("settings.report.exactModel") })).toBeNull();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByRole("textbox", { name: t("settings.report.exactModel") })).toBeTruthy();
    await view.rerender({ draft: genericDraft, deviceKey: "1532:0098" });
    await settle();
    expect(screen.queryByRole("textbox", { name: t("settings.report.exactModel") })).toBeNull();
  });

  it("hides exact-model input during device-code sign-in and restores it if sign-in is cancelled", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubSubmitReport
      .mockRejectedValueOnce({
        code: "rejected",
        detail: "cannot identify an exact device model for this report",
      })
      .mockRejectedValueOnce({ code: "signed_out", detail: "Bad credentials (401)" });
    api.githubSignInWait.mockReturnValue(new Promise(() => {}));

    render(GithubSend, { props: { draft, deviceKey: "258a:013b" } });
    await settle();
    await click("Send to GitHub");
    await settle();
    const modelInput = screen.getByRole("textbox", { name: t("settings.report.exactModel") }) as HTMLInputElement;
    await fireEvent.input(modelInput, { target: { value: "Keychron V1 Max" } });
    await settle();

    await click("Send to GitHub");
    await settle();
    await settle();
    // During login code flow, input is hidden.
    expect(screen.getByLabelText("Code to type on GitHub")).toBeTruthy();
    expect(screen.queryByRole("textbox", { name: t("settings.report.exactModel") })).toBeNull();

    // Cancelling sign-in restores the input with its value intact.
    await click("Cancel");
    await settle();
    const restored = screen.getByRole("textbox", { name: t("settings.report.exactModel") }) as HTMLInputElement;
    expect(restored.value).toBe("Keychron V1 Max");
  });

  it("retains draft, edited model, and comment on temporary network failure and manually retries identical send without double-submitting", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const block = '<!-- perihub:report\n{"v":1,"form":"test","usb":"258a:013b","answers":{"dpi":"yes","polling":"no"}}\n-->';
    const genericDraft = {
      form: "test" as const,
      title: "USB Optical Mouse test report",
      body: `### Device type\n\nMouse\n\n### Test report\n\n\`\`\`text\nUSB ID: 258a:013b\n\`\`\`\n\n${block}`,
    };
    const retryPost = later<{ number: number; url: string; commented: boolean }>();
    api.githubSubmitReport
      .mockRejectedValueOnce({ code: "rejected", detail: "cannot identify an exact device model for this report" })
      .mockRejectedValueOnce({ code: "network", detail: "connection reset" })
      .mockReturnValueOnce(retryPost.promise);

    const onsent = vi.fn();
    render(GithubSend, { props: { draft: genericDraft, deviceKey: "258a:013b", onsent } });
    await settle();

    await click("Add a comment with the report");
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), {
      target: { value: "Tested on Linux 6.12" },
    });
    await click("Send to GitHub");
    await settle();

    const modelInput = screen.getByRole("textbox", { name: t("settings.report.exactModel") }) as HTMLInputElement;
    await fireEvent.input(modelInput, { target: { value: "Keychron Q1 Pro" } });
    await settle();

    const expectedTitle = "Keychron Q1 Pro test report";
    const expectedBody = document.querySelector("pre")?.textContent ?? "";
    expect(expectedBody).toContain("### Device model\n\nKeychron Q1 Pro");
    expect(expectedBody).toContain("### Comment\n\nTested on Linux 6.12");
    expect(expectedBody).toContain('"dpi":"yes","polling":"no"');

    await click("Send to GitHub");
    await settle();

    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(api.githubSubmitReport).toHaveBeenLastCalledWith(expectedTitle, expectedBody);
    expect(onsent).not.toHaveBeenCalled();
    expect(localStorage.length).toBe(0);
    expect(screen.getByRole("alert").textContent).toContain("may already have received");
    expect((screen.getByRole("textbox", { name: t("settings.report.exactModel") }) as HTMLInputElement).value).toBe("Keychron Q1 Pro");
    expect((screen.getByRole("textbox", { name: "Comment (optional)" }) as HTMLTextAreaElement).value).toBe("Tested on Linux 6.12");
    expect(document.querySelector("pre")?.textContent).toBe(expectedBody);

    // No automatic retry during or after the resend delay.
    await vi.advanceTimersByTimeAsync(1999);
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);

    await vi.advanceTimersByTimeAsync(1);
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    const retryBtn = screen.getByRole("button", { name: "Send again" }) as HTMLButtonElement;
    expect(retryBtn.disabled).toBe(false);
    expect((screen.getByRole("textbox", { name: t("settings.report.exactModel") }) as HTMLInputElement).disabled).toBe(false);
    expect((screen.getByRole("textbox", { name: "Comment (optional)" }) as HTMLTextAreaElement).disabled).toBe(false);

    // Rapid double-clicks on manual retry must only submit once with the identical payload.
    retryBtn.click();
    retryBtn.click();
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(3);
    expect(api.githubSubmitReport).toHaveBeenLastCalledWith(expectedTitle, expectedBody);
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);

    const issue = { number: 315, url: "https://github.com/hex-dump/perihub/issues/315", commented: false };
    retryPost.resolve(issue);
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(3);
    expect(onsent).toHaveBeenCalledTimes(1);
    expect(onsent).toHaveBeenCalledWith(issue);
    expect(screen.getByRole("button", { name: "Open issue #315" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(localStorage.length).toBe(0);
  });

  it("allows editing the model and comment after a temporary network failure before manually retrying", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const block = '<!-- perihub:report\n{"v":1,"form":"test","usb":"258a:013b","answers":{"dpi":"yes"}}\n-->';
    const genericDraft = {
      form: "test" as const,
      title: "USB Optical Mouse test report",
      body: `### Device type\n\nMouse\n\n### Test report\n\n\`\`\`text\nUSB ID: 258a:013b\n\`\`\`\n\n${block}`,
    };
    api.githubSubmitReport
      .mockRejectedValueOnce({ code: "rejected", detail: "cannot identify an exact device model for this report" })
      .mockRejectedValueOnce({ code: "network", detail: "timeout" })
      .mockResolvedValueOnce({ number: 316, url: "https://github.com/hex-dump/perihub/issues/316", commented: false });

    render(GithubSend, { props: { draft: genericDraft, deviceKey: "258a:013b" } });
    await settle();

    await click("Add a comment with the report");
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), {
      target: { value: "Initial note" },
    });
    await click("Send to GitHub");
    await settle();

    const modelInput = screen.getByRole("textbox", { name: t("settings.report.exactModel") }) as HTMLInputElement;
    await fireEvent.input(modelInput, { target: { value: "Keychron Q1 Pro" } });
    await settle();

    await click("Send to GitHub");
    await settle();
    await vi.advanceTimersByTimeAsync(2000);
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);

    // Edit both exact model and comment after the network failure.
    await fireEvent.input(screen.getByRole("textbox", { name: t("settings.report.exactModel") }), {
      target: { value: "Keychron Q1 Max" },
    });
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), {
      target: { value: "Retested on USB-C" },
    });
    await settle();

    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    const updatedBody = document.querySelector("pre")?.textContent ?? "";
    expect(updatedBody).toContain("### Device model\n\nKeychron Q1 Max");
    expect(updatedBody).toContain("### Comment\n\nRetested on USB-C");
    expect(updatedBody).toContain('"dpi":"yes"');

    await click("Send to GitHub");
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(3);
    expect(api.githubSubmitReport).toHaveBeenLastCalledWith("Keychron Q1 Max test report", updatedBody);
    expect(screen.getByRole("button", { name: "Open issue #316" })).toBeTruthy();
  });

  it("avoids double submission on rapid clicks during in-flight sign-in and preserves explicit sign-in and manual retry after network failure", async () => {
    const start = later<{ user_code: string; verification_uri: string; expires_in: number }>();
    const wait = later<void>();
    api.githubStatus
      .mockResolvedValueOnce({ configured: true, signed_in: false, remembered: false })
      .mockResolvedValueOnce({ configured: true, signed_in: false, remembered: false })
      .mockResolvedValueOnce({ configured: true, signed_in: true, remembered: true });
    api.githubSignInStart.mockReturnValueOnce(start.promise);
    api.githubSignInWait.mockReturnValueOnce(wait.promise);
    api.githubSubmitReport
      .mockRejectedValueOnce({ code: "network", detail: "timeout" })
      .mockResolvedValueOnce({ number: 317, url: "https://github.com/hex-dump/perihub/issues/317", commented: false });

    render(GithubSend, { props: { draft } });
    await settle();

    const sendBtn = screen.getByRole("button", { name: "Send to GitHub" }) as HTMLButtonElement;
    sendBtn.click();
    sendBtn.click();
    await settle();
    expect(api.githubSignInStart).toHaveBeenCalledTimes(1);
    expect(api.githubSubmitReport).not.toHaveBeenCalled();

    start.resolve({ user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device", expires_in: 900 });
    await settle();
    expect(screen.getByLabelText("Code to type on GitHub").textContent).toBe("WDJB-MJHT");
    expect(api.githubSubmitReport).not.toHaveBeenCalled();

    wait.resolve();
    await settle();
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(1);
    expect(api.githubSubmitReport).toHaveBeenLastCalledWith(draft.title, draft.body);
    expect(screen.getByRole("alert").textContent).toContain("may already have received");

    await vi.advanceTimersByTimeAsync(2000);
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(1);

    const retryBtn = screen.getByRole("button", { name: "Send again" }) as HTMLButtonElement;
    retryBtn.click();
    retryBtn.click();
    await settle();
    expect(api.githubSubmitReport).toHaveBeenCalledTimes(2);
    expect(api.githubSubmitReport).toHaveBeenLastCalledWith(draft.title, draft.body);
    expect(screen.getByRole("button", { name: "Open issue #317" })).toBeTruthy();
  });
});
