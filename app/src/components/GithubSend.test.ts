import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { createRawSnippet } from "svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const api = vi.hoisted(() => ({
  githubStatus: vi.fn(),
  githubSignInStart: vi.fn(),
  githubSignInWait: vi.fn(),
  githubSignInCancel: vi.fn(),
  githubCreateIssue: vi.fn(),
  githubOpen: vi.fn(),
  githubOpenIssue: vi.fn(),
  copyText: vi.fn(),
}));
vi.mock("../lib/api", async (original) => ({ ...(await original<typeof import("../lib/api")>()), api }));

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
});
