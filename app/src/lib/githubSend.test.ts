import { describe, expect, it, vi } from "vitest";
import { MAX_ISSUE_BODY, fitsIssue, githubErrorText, sendToGithub, type GithubIo, type IssueDraft, type SendState } from "./githubSend";

const draft: IssueDraft = { form: "test", title: "Test report: ASUS ROG Keris", body: "### Device type\n\nMouse" };
const issue = { number: 12, url: "https://github.com/hex-dump/perihub/issues/12" };

function io(signedIn: boolean, configured = true) {
  return {
    githubStatus: vi.fn().mockResolvedValue({ configured, signed_in: signedIn, remembered: signedIn }),
    githubSignInStart: vi.fn().mockResolvedValue({ user_code: "WDJB-MJHT", verification_uri: "https://github.com/login/device", expires_in: 900 }),
    githubSignInWait: vi.fn().mockResolvedValue(undefined),
    githubCreateIssue: vi.fn().mockResolvedValue(issue),
    githubCreateComment: vi.fn().mockResolvedValue({ number: 12, url: "https://github.com/hex-dump/perihub/issues/12#issuecomment-1" }),
    githubOpen: vi.fn().mockResolvedValue(undefined),
  } satisfies GithubIo;
}

describe("sending to GitHub", () => {
  it("sends at once when signed in", async () => {
    const app = io(true);
    const states: SendState[] = [];
    expect(await sendToGithub(draft, app, (s) => states.push(s))).toEqual(issue);
    expect(app.githubCreateIssue).toHaveBeenCalledWith(draft.title, draft.body);
    expect(app.githubSignInStart).not.toHaveBeenCalled();
    expect(states.map((s) => s.kind)).toEqual(["checking", "sending", "sent"]);
  });

  it("shows the code and opens GitHub's page, then sends once the user typed it", async () => {
    const app = io(false);
    const states: SendState[] = [];
    await sendToGithub(draft, app, (s) => states.push(s));
    expect(states[1]).toEqual({ kind: "code", code: "WDJB-MJHT", again: false });
    expect(app.githubOpen).toHaveBeenCalledWith("device");
    expect(app.githubSignInWait).toHaveBeenCalled();
    expect(app.githubCreateIssue).toHaveBeenCalledTimes(1);
  });

  it("signs in again once when GitHub no longer takes the sign-in (revoked token)", async () => {
    const app = io(true);
    app.githubCreateIssue.mockRejectedValueOnce({ code: "signed_out", detail: "Bad credentials (401)" });
    const states: SendState[] = [];
    expect(await sendToGithub(draft, app, (s) => states.push(s))).toEqual(issue);
    expect(states).toContainEqual({ kind: "code", code: "WDJB-MJHT", again: true });
    expect(app.githubCreateIssue).toHaveBeenCalledTimes(2);
  });

  it("does not loop when the new sign-in is refused too", async () => {
    const app = io(true);
    app.githubCreateIssue.mockRejectedValue({ code: "signed_out", detail: "" });
    await expect(sendToGithub(draft, app, () => {})).rejects.toEqual({ code: "signed_out", detail: "" });
    expect(app.githubCreateIssue).toHaveBeenCalledTimes(2);
  });

  it("stops when the user refuses on GitHub", async () => {
    const app = io(false);
    app.githubSignInWait.mockRejectedValue({ code: "denied", detail: "access_denied" });
    await expect(sendToGithub(draft, app, () => {})).rejects.toMatchObject({ code: "denied" });
    expect(app.githubCreateIssue).not.toHaveBeenCalled();
  });

  it("sends nothing too long for one issue, and nothing from a build without the app", async () => {
    const app = io(true);
    const long = { ...draft, body: "x".repeat(MAX_ISSUE_BODY + 1) };
    expect(fitsIssue(long)).toBe(false);
    expect(fitsIssue({ ...draft, body: "é".repeat(MAX_ISSUE_BODY) })).toBe(true);
    await expect(sendToGithub(long, app, () => {})).rejects.toMatchObject({ code: "too_long" });
    await expect(sendToGithub(draft, io(true, false), () => {})).rejects.toMatchObject({ code: "not_configured" });
    expect(app.githubStatus).not.toHaveBeenCalled();
  });

  it("words the errors, with what GitHub said", () => {
    expect(githubErrorText({ code: "issues_off", detail: "Issues are disabled (410)" })).toBe(
      "Issues are turned off on PeriHub's repository right now. Open the form instead. (Issues are disabled (410))",
    );
    expect(githubErrorText({ code: "network", detail: "" })).toContain("could not reach GitHub");
    expect(githubErrorText({ code: "something new", detail: "x" })).toContain("GitHub answered with an error");
    expect(githubErrorText({ code: "not_found", detail: "Not Found (404)" })).toContain("Issue not found");
    expect(githubErrorText("plain")).toBe("plain");
  });

  it("posts a comment on an existing issue when commentOn is given, retrying once on signed_out", async () => {
    const app = io(true);
    const comment = { number: 42, url: "https://github.com/hex-dump/perihub/issues/42#issuecomment-9" };
    app.githubCreateComment
      .mockRejectedValueOnce({ code: "signed_out", detail: "Bad credentials (401)" })
      .mockResolvedValueOnce(comment);
    const states: SendState[] = [];
    expect(await sendToGithub(draft, app, (s) => states.push(s), 42)).toEqual(comment);
    expect(app.githubCreateIssue).not.toHaveBeenCalled();
    expect(app.githubCreateComment).toHaveBeenCalledTimes(2);
    expect(app.githubCreateComment).toHaveBeenCalledWith(42, draft.body);
    expect(states).toContainEqual({ kind: "code", code: "WDJB-MJHT", again: true });
    expect(states.at(-1)).toEqual({ kind: "sent", issue: comment });
  });

  it("surfaces not_found and refuses invalid comment targets", async () => {
    const app = io(true);
    app.githubCreateComment.mockRejectedValueOnce({ code: "not_found", detail: "Not Found (404)" });
    await expect(sendToGithub(draft, app, () => {}, 999)).rejects.toEqual({ code: "not_found", detail: "Not Found (404)" });
    await expect(sendToGithub(draft, app, () => {}, 0)).rejects.toMatchObject({ code: "rejected" });
  });
});
