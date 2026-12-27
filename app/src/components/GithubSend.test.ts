import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  githubStatus: vi.fn(),
  githubSignInStart: vi.fn(),
  githubSignInWait: vi.fn(),
  githubSignInCancel: vi.fn(),
  githubCreateIssue: vi.fn(),
  githubCreateComment: vi.fn(),
  githubOpen: vi.fn(),
  githubOpenIssue: vi.fn(),
  copyText: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

import { lastIssue, rememberIssue } from "../lib/githubIssues";
import GithubSend, { resetGithubSendForTest } from "./GithubSend.svelte";

const draft = { form: "test" as const, title: "Test report: ASUS ROG Keris", body: "### Test report\n\n```text\nPeriHub 0.12.0\n```" };
const fallback = createRawSnippet((primary: () => boolean) => ({
  render: () => `<button type="button">${primary() ? "Open the form" : "Open the form instead"}</button>`,
}));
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
  api.githubCreateIssue.mockResolvedValue({ number: 312, url: "https://github.com/hex-dump/perihub/issues/312" });
  api.githubCreateComment.mockResolvedValue({ number: 312, url: "https://github.com/hex-dump/perihub/issues/312#issuecomment-1" });
});
afterEach(async () => {
  cleanup();
  await vi.runAllTimersAsync();
  vi.useRealTimers();
});

describe("Send to GitHub", () => {
  it("shows exactly what is sent, then the code to type, then the issue made", async () => {
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft, fallback, previewOpen: true } });
    await settle();
    expect(document.body.textContent).toContain("Test report: ASUS ROG Keris");
    expect(document.querySelector("pre")?.textContent).toBe(draft.body);
    expect(screen.getByRole("button", { name: "Open the form instead" })).toBeTruthy();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByLabelText("Code to type on GitHub").textContent).toBe("WDJB-MJHT");
    expect(api.githubOpen).toHaveBeenCalledWith("device");
    await click("Copy code");
    expect(api.copyText).toHaveBeenCalledWith("WDJB-MJHT");
    expect(api.githubCreateIssue).not.toHaveBeenCalled();
    wait.resolve();
    await settle();
    await settle();
    expect(api.githubCreateIssue).toHaveBeenCalledWith(draft.title, draft.body);
    expect(document.body.textContent).toContain("Sent: issue #312 is on GitHub");
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    const open = screen.getByRole("button", { name: "Open issue #312" });
    expect(open.classList.contains("primary")).toBe(true);
    await click("Open issue #312");
    expect(api.githubOpenIssue).toHaveBeenCalledWith(312);
  });

  it("blocks back-to-back clicks and remembers the sent issue across panel reopens", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const view = render(GithubSend, { props: { draft, fallback } });
    await settle();
    const button = screen.getByRole("button", { name: "Send to GitHub" });
    button.click();
    button.click();
    await settle();
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    expect(screen.getByRole("button", { name: "Open issue #312" }).classList.contains("primary")).toBe(true);
    // Closing and reopening the panel even after RESEND_DELAY still remembers the sent issue.
    view.unmount();
    await vi.advanceTimersByTimeAsync(5000);
    render(GithubSend, { props: { draft: { ...draft }, fallback } });
    await settle();
    expect(document.body.textContent).toContain("issue #312 is on GitHub");
    expect(screen.getByRole("button", { name: "Open issue #312" }).classList.contains("primary")).toBe(true);
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(1);
  });

  it("allows sending normally when the draft changes", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const view = render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByRole("button", { name: "Open issue #312" })).toBeTruthy();
    api.githubCreateIssue.mockResolvedValueOnce({ number: 313, url: "https://github.com/hex-dump/perihub/issues/313" });
    await view.rerender({ draft: { ...draft, body: `${draft.body}\nExtra note` }, fallback });
    await settle();
    expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open the form instead" })).toBeTruthy();
    await click("Send to GitHub");
    await settle();
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("button", { name: "Open issue #313" }).classList.contains("primary")).toBe(true);
  });

  it("shares a pending POST across panels and remembers the result after remounting", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    const post = later<{ number: number; url: string }>();
    api.githubCreateIssue.mockReturnValueOnce(post.promise);
    const view = render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    view.unmount();
    const reopened = render(GithubSend, { props: { draft: { ...draft }, fallback } });
    await vi.advanceTimersByTimeAsync(5000);
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    await click("Sending…");
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(1);
    post.resolve({ number: 314, url: "https://github.com/hex-dump/perihub/issues/314" });
    await vi.advanceTimersByTimeAsync(2100);
    expect(screen.getByRole("button", { name: "Open issue #314" }).classList.contains("primary")).toBe(true);
    expect(screen.queryByRole("button", { name: "Send again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open the form instead" })).toBeNull();
    reopened.unmount();
    render(GithubSend, { props: { draft: { ...draft }, fallback } });
    await settle();
    expect(screen.getByRole("button", { name: "Open issue #314" })).toBeTruthy();
  });

  it("does not automatically retry a lost response and warns before another send", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubCreateIssue.mockRejectedValueOnce({ code: "network", detail: "timeout" });
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("may already have received");
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    await vi.advanceTimersByTimeAsync(1999);
    expect((screen.getByRole("button", { name: "Sending…" }) as HTMLButtonElement).disabled).toBe(true);
    await vi.advanceTimersByTimeAsync(1);
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(1);
    const retry = screen.getByRole("button", { name: "Send again" }) as HTMLButtonElement;
    expect(retry.disabled).toBe(false);
    await click("Send again");
    await settle();
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(2);
    expect(screen.getByRole("button", { name: "Open issue #312" }).classList.contains("primary")).toBe(true);
  });

  it("ignores a successful sign-in arriving after cancellation", async () => {
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await click("Cancel");
    wait.resolve();
    await settle();
    expect(api.githubCreateIssue).not.toHaveBeenCalled();
  });

  it("asks for a new code when GitHub no longer takes the sign-in (revoked token)", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubCreateIssue.mockRejectedValueOnce({ code: "signed_out", detail: "Bad credentials (401)" });
    const wait = later<void>();
    api.githubSignInWait.mockReturnValue(wait.promise);
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await settle();
    expect(document.body.textContent).toContain("no longer accepts PeriHub's sign-in");
    expect(screen.getByLabelText("Code to type on GitHub").textContent).toBe("WDJB-MJHT");
    wait.resolve();
    await settle();
    await settle();
    expect(api.githubCreateIssue).toHaveBeenCalledTimes(2);
    expect(document.body.textContent).toContain("issue #312");
  });

  it("says what went wrong, and the form is still there", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubCreateIssue.mockRejectedValue({ code: "issues_off", detail: "Issues are disabled for this repo (410)" });
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    await settle();
    expect(screen.getByRole("alert").textContent).toContain("Issues are turned off");
    expect(screen.getByRole("alert").textContent).toContain("(410)");
    expect(screen.getByRole("button", { name: "Send to GitHub" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open the form instead" })).toBeTruthy();
  });

  it("cancels the sign-in, without an error", async () => {
    api.githubSignInWait.mockReturnValue(new Promise(() => {}));
    render(GithubSend, { props: { draft, fallback } });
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
    const view = render(GithubSend, { props: { draft, fallback } });
    await settle();
    await click("Send to GitHub");
    await settle();
    view.unmount();
    expect(api.githubSignInCancel).toHaveBeenCalled();
  });

  it("offers only the form in a build without the GitHub App", async () => {
    api.githubStatus.mockResolvedValue({ configured: false, signed_in: false, remembered: false });
    render(GithubSend, { props: { draft, fallback } });
    await settle();
    expect(screen.getByRole("button", { name: "Open the form" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });

  it("offers only the form for a report too long for one issue", async () => {
    render(GithubSend, { props: { draft: { ...draft, body: "x".repeat(65537) }, fallback } });
    await settle();
    expect(document.body.textContent).toContain("longer than GitHub takes in one issue");
    expect(screen.getByRole("button", { name: "Open the form" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });

  it("defaults to sending in the saved issue for the device with one primary button and allows switching to a new issue", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    rememberIssue("0b05:195c", { number: 312, url: "https://github.com/hex-dump/perihub/issues/312" });
    const withBlock = { ...draft, body: `${draft.body}\n\n<!-- perihub:report\n{"v":1,"form":"test"}\n-->` };
    render(GithubSend, { props: { draft: withBlock, deviceKey: "0b05:195c", fallback, previewOpen: true } });
    await settle();
    const savedRadio = screen.getByRole("radio", { name: "Send a new report in issue #312" }) as HTMLInputElement;
    const newRadio = screen.getByRole("radio", { name: "Open a new issue" }) as HTMLInputElement;
    expect(savedRadio.checked).toBe(true);
    expect(newRadio.checked).toBe(false);
    expect(document.querySelectorAll("button.primary").length).toBe(1);
    expect(document.body.textContent).not.toContain("Test report: ASUS ROG Keris");
    await click("Send report to #312");
    await settle();
    expect(api.githubCreateComment).toHaveBeenCalledWith(312, withBlock.body);
    expect(api.githubCreateIssue).not.toHaveBeenCalled();
    expect(document.body.textContent).toContain("your comment was added to issue #312");
  });

  it("lets the user switch from a saved issue to another issue number and hides Title when manual is invalid", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    rememberIssue("046d:c08b", { number: 312, url: "https://github.com/hex-dump/perihub/issues/312" });
    render(GithubSend, { props: { draft, deviceKey: "046d:c08b", fallback, previewOpen: true } });
    await settle();
    await click("Use another issue #...");
    const input = screen.getByRole("textbox", { name: "Existing issue number" });
    expect(document.body.textContent).not.toContain("Test report: ASUS ROG Keris");
    expect(document.querySelectorAll("button.primary").length).toBe(1);
    await fireEvent.input(input, { target: { value: "abc" } });
    expect(document.body.textContent).toContain("Enter a positive issue number");
    expect((screen.getByRole("button", { name: "Send to GitHub" }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.click(screen.getByRole("radio", { name: "Open a new issue" }));
    expect(document.body.textContent).toContain("Test report: ASUS ROG Keris");
  });

  it("lets the user comment on a manually entered issue number and saves it for next time", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    api.githubCreateComment.mockResolvedValueOnce({ number: 455, url: "https://github.com/hex-dump/perihub/issues/455#issuecomment-2" });
    render(GithubSend, { props: { draft, deviceKey: "046d:c08b", fallback, previewOpen: true } });
    await settle();
    await click("Send in an existing issue #...");
    const input = screen.getByRole("textbox", { name: "Existing issue number" });
    expect(document.body.textContent).not.toContain("Test report: ASUS ROG Keris");
    await fireEvent.input(input, { target: { value: "abc" } });
    expect(document.body.textContent).toContain("Enter a positive issue number");
    expect((screen.getByRole("button", { name: "Send to GitHub" }) as HTMLButtonElement).disabled).toBe(true);
    await fireEvent.input(input, { target: { value: "#455" } });
    await click("Send report to #455");
    await settle();
    expect(api.githubCreateComment).toHaveBeenCalledWith(455, draft.body);
    expect(lastIssue("046d:c08b")?.number).toBe(455);
    expect(document.body.textContent).toContain("your comment was added to issue #455");
  });

  it("adds an optional user comment before the machine-readable block and updates preview and size checks", async () => {
    api.githubStatus.mockResolvedValue({ configured: true, signed_in: true, remembered: true });
    rememberIssue("0b05:195c", { number: 551, url: "https://github.com/hex-dump/perihub/issues/551" });
    const block = '<!-- perihub:report\n{"v":1,"form":"test"}\n-->';
    const withBlock = { ...draft, body: `${draft.body}\n\n${block}` };
    render(GithubSend, { props: { draft: withBlock, deviceKey: "0b05:195c", fallback, previewOpen: true } });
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
    await click("Send report to #551");
    await settle();
    expect(api.githubCreateComment).toHaveBeenCalledWith(551, expectedBody);

    // Verify fitsIssue updates with the user note length.
    cleanup();
    resetGithubSendForTest();
    render(GithubSend, { props: { draft: { ...draft, body: "a".repeat(65500) }, fallback } });
    await settle();
    await click("Add a comment with the report");
    await fireEvent.input(screen.getByRole("textbox", { name: "Comment (optional)" }), { target: { value: "x".repeat(50) } });
    expect(document.body.textContent).toContain("longer than GitHub takes in one issue");
    expect(screen.getByRole("button", { name: "Open the form" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Send to GitHub" })).toBeNull();
  });
});
