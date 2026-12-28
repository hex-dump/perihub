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
  it("shows preview and routing info with no fallback or target picker, then signs in and creates an issue", async () => {
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    const onsent = vi.fn();
    render(GithubSend, { props: { draft, previewOpen: true, onsent } });
    await settle();
    expect(document.body.textContent).toContain("Test report: ASUS ROG Keris");
    expect(document.body.textContent).toContain(t("settings.github.routing"));
    expect(document.querySelector("pre")?.textContent).toBe(draft.body);
    expect(screen.queryByRole("button", { name: /open the form/i })).toBeNull();
    expect(screen.queryByRole("radio")).toBeNull();
    expect(screen.queryByRole("button", { name: /existing issue/i })).toBeNull();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByLabelText("Code to type on GitHub").textContent).toBe("WDJB-MJHT");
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

  it("cancels the sign-in, without an error", async () => {
    api.githubSignInWait.mockReturnValue(new Promise(() => {}));
    render(GithubSend, { props: { draft } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await click("Cancel");
    expect(api.githubSignInCancel).toHaveBeenCalled();
    expect(screen.queryByLabelText("Code to type on GitHub")).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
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
    const view = render(GithubSend, { props: { draft: withBlock, deviceKey: "0b05:195c", previewOpen: true } });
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
    await view.rerender({ draft: withBlock, deviceKey: "046d:c08b", previewOpen: true });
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
});
