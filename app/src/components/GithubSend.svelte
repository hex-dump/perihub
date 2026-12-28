<script module lang="ts">
  import { SvelteMap } from "svelte/reactivity";
  import type { GithubIssue } from "../lib/api";
  import type { SendState } from "../lib/githubSend";

  // Closing a panel cannot cancel a POST already on the wire. Share its progress
  // and remember issues already sent in this session across reopened panels for
  // the same payload. Never persist report contents.
  const RESEND_DELAY = 2000;
  class Submission {
    state = $state<SendState | null>(null);
    error = $state<string | null>(null);
    uncertain = $state(false);
    cancelled = false;
    readonly key: string;

    constructor(key: string) {
      this.key = key;
    }

    release() {
      if (pending.get(this.key) === this) pending.delete(this.key);
    }
  }
  const pending = new SvelteMap<string, Submission>();
  const sentIssues = new SvelteMap<string, GithubIssue>();

  export function resetGithubSendForTest() {
    pending.clear();
    sentIssues.clear();
  }
</script>

<script lang="ts">
  // "Send to GitHub": the report goes to PeriHub's repository in the user's name through the single
  // authenticated route (github_submit_report), after signing in with a code typed on github.com
  // (the first time, or when GitHub no longer takes the old sign-in).
  import { onDestroy, onMount } from "svelte";
  import { api } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { copyText } from "../lib/clipboard";
  import { errorCode, fitsIssue, githubErrorText, sendToGithub, withUserNote, type IssueDraft } from "../lib/githubSend";

  interface Props {
    /** The issue exactly as it is sent; null while it is not ready. */
    draft: IssueDraft | null;
    /** Optional device key used to reset the optional note when switching devices. */
    deviceKey?: string;
    /** The text of the issue shown open from the start (a page with no other preview of it). */
    previewOpen?: boolean;
    /** Whether sending from the app is possible here, for the page's own notices. */
    available?: boolean;
    onsent?: (issue: GithubIssue) => void;
  }

  const COPIED_MS = 3000;

  const uid = $props.id();
  let { draft, deviceKey, previewOpen = false, available = $bindable(false), onsent }: Props = $props();
  let configured = $state<boolean | null>(null);
  let noteOpen = $state(false);
  let userNote = $state("");
  let loadedDeviceKey: string | undefined = undefined;
  $effect(() => {
    if (deviceKey !== loadedDeviceKey) {
      loadedDeviceKey = deviceKey;
      noteOpen = false;
      userNote = "";
    }
  });
  const effectiveDraft = $derived(draft ? withUserNote(draft, userNote) : null);
  // Key by draft payload so reopening the panel with the exact same report still shows it as sent.
  const key = $derived(effectiveDraft ? JSON.stringify([effectiveDraft.title, effectiveDraft.body]) : "");
  let last = $state.raw<Submission | null>(null);
  const active = $derived(pending.get(key));
  const submission = $derived(active ?? (last?.key === key ? last : null));
  const sendState = $derived(submission?.state);
  // Keep the result visible here after the shared double-click guard expires.
  $effect(() => {
    if (active) last = active;
  });
  let own: Submission | undefined;
  let error = $state<string | null>(null);
  let copied = $state(false);
  let alive = true;

  const fits = $derived(effectiveDraft ? fitsIssue(effectiveDraft) : false);
  const busy = $derived(active !== undefined);
  const sent = $derived(sendState?.kind === "sent" ? sendState.issue : (key ? (sentIssues.get(key) ?? null) : null));
  $effect(() => {
    available = configured === true && fits;
  });

  onMount(() => {
    Promise.resolve()
      .then(() => api.githubStatus())
      .then(
        (s) => (configured = s.configured),
        () => (configured = false),
      );
  });

  onDestroy(() => {
    alive = false;
    if (own?.state?.kind === "code" || own?.state?.kind === "checking") cancel(own);
  });

  async function send() {
    if (!effectiveDraft || !configured || !fits || pending.has(key) || sentIssues.has(key)) return;
    const sendKey = key;
    const attempt = new Submission(sendKey);
    own = attempt;
    pending.set(sendKey, attempt);
    error = null;
    let issue: GithubIssue;
    try {
      issue = await sendToGithub(
        $state.snapshot(effectiveDraft),
        api,
        (state) => {
          // A cancelled sign-in can still resolve while the next attempt is starting.
          if (attempt.cancelled || (!alive && state.kind === "code")) throw { code: "cancelled" };
          attempt.state = state;
        },
      );
    } catch (e) {
      if (attempt.cancelled) return;
      const code = errorCode(e);
      const uncertain = attempt.state?.kind === "sending" && (code === "network" || code === "github");
      attempt.state = null;
      attempt.uncertain = uncertain;
      if (code !== "cancelled") attempt.error = uncertain ? t("settings.github.uncertain") : githubErrorText(e);
      if (uncertain) setTimeout(() => attempt.release(), RESEND_DELAY);
      else attempt.release();
      return;
    }
    sentIssues.set(sendKey, issue);
    attempt.release();
    if (alive) onsent?.(issue);
  }

  function cancel(attempt: Submission) {
    attempt.cancelled = true;
    if (attempt.state?.kind === "code") api.githubSignInCancel().catch(() => {});
    attempt.state = null;
    attempt.release();
  }

  async function copyCode(code: string) {
    try {
      await copyText(code);
      copied = true;
      setTimeout(() => (copied = false), COPIED_MS);
    } catch {
      // The code is on screen, large enough to type.
    }
  }

  const openDevicePage = () => api.githubOpen("device").catch((e) => (error = githubErrorText(e)));
  const openIssue = (issue: GithubIssue) => api.githubOpenIssue(issue.number).catch((e) => (error = githubErrorText(e)));
</script>

{#if configured === null}
  <!-- Asked at once; nothing to show for that moment. -->
{:else if !configured}
  <div class="col send">
    <div class="notice error" role="alert">{t("settings.github.error.notConfigured")}</div>
  </div>
{:else if effectiveDraft}
  <div class="col send">
    <div class="notice info col intro">
      <span>{t("settings.github.intro")}</span>
      <span>{t("settings.github.routing")}</span>
    </div>
    {#if !sent}
      <div class="col note-box">
        {#if noteOpen}
          <div class="row note-head">
            <label class="small muted grow" for={`github-note-${uid}`}>{t("settings.github.noteLabel")}</label>
            {#if !userNote.trim()}
              <button type="button" class="link-btn" onclick={() => { userNote = ""; noteOpen = false; }}>
                {t("settings.github.hideNote")}
              </button>
            {/if}
          </div>
          <textarea
            id={`github-note-${uid}`}
            class="note-input"
            rows="3"
            bind:value={userNote}
            placeholder={t("settings.github.notePlaceholder")}
          ></textarea>
        {:else}
          <button type="button" class="tiny note-toggle" onclick={() => (noteOpen = true)}>
            {t("settings.github.addNote")}
          </button>
        {/if}
      </div>
    {/if}
    <details class="issue" open={previewOpen}>
      <summary class="small">{t("settings.github.preview")}</summary>
      <div class="col">
        <span class="small muted">{t("settings.github.previewTitle")}</span>
        <b class="title">{effectiveDraft.title}</b>
        <pre class="body">{effectiveDraft.body}</pre>
      </div>
    </details>
    {#if !fits}
      <div class="notice error" role="alert">{t("settings.github.error.tooLong")}</div>
    {:else}
      {#if sendState?.kind === "code"}
        <div class="card col code-card" role="status">
          <span>{sendState.again ? t("settings.github.code.again") : t("settings.github.code.lead")}</span>
          <code class="code" aria-label={t("settings.github.code.label")}>{sendState.code}</code>
          <div class="row wrap">
            <button type="button" onclick={() => sendState?.kind === "code" && copyCode(sendState.code)}>
              {copied ? t("settings.testReport.copied") : t("settings.github.code.copy")}
            </button>
            <button type="button" onclick={openDevicePage}>{t("settings.github.code.open")}</button>
            <button type="button" onclick={() => active && cancel(active)}>{t("settings.github.cancel")}</button>
          </div>
          <span class="small muted">{t("settings.github.code.waiting")}</span>
        </div>
      {/if}
      {#if error || submission?.error}<div class="notice error" role="alert">{error ?? submission?.error}</div>{/if}
      {#if sent}
        <div class="notice ok" role="status">
          {sent.commented ? t("settings.github.sentComment", { number: sent.number }) : t("settings.github.sent", { number: sent.number })}
        </div>
        <div class="row wrap actions">
          <button type="button" class="primary" onclick={() => openIssue(sent)}>
            {t("settings.github.openIssue", { number: sent.number })}
          </button>
        </div>
      {:else}
        <div class="row wrap actions">
          <button
            type="button"
            class="primary"
            disabled={busy}
            onclick={send}
            onkeydown={(e) => { if (e.key === "Enter" && e.repeat) e.preventDefault(); }}
          >
            {busy
              ? t("settings.github.sending")
              : submission?.uncertain
                ? t("settings.github.resend")
                : t("settings.github.send")}
          </button>
        </div>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .send {
    gap: 12px;
  }

  .intro {
    gap: 6px;
  }

  .issue summary {
    cursor: pointer;
  }

  .issue .col {
    gap: 4px;
    margin-top: 8px;
  }

  .title {
    overflow-wrap: anywhere;
  }

  .body {
    margin: 0;
    max-height: 320px;
    overflow: auto;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--field);
    font-size: 12.5px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .code-card {
    gap: 10px;
    align-items: flex-start;
  }

  .code {
    font-family: ui-monospace, "Cascadia Mono", Consolas, monospace;
    font-size: 30px;
    font-weight: 700;
    letter-spacing: 0.12em;
    padding: 6px 14px;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--field);
    user-select: all;
  }

  .actions {
    gap: 10px;
  }

  .tiny {
    padding: 4px 10px;
    font-size: 13px;
  }

  .note-box {
    gap: 6px;
  }

  .note-head {
    gap: 8px;
  }

  .note-toggle {
    align-self: flex-start;
  }

  .note-input {
    width: 100%;
    resize: vertical;
  }

  .link-btn {
    padding: 0;
    border: 0;
    background: none;
    font: inherit;
    font-size: 13px;
    color: var(--accent-2);
    text-decoration: underline;
    cursor: pointer;
  }
</style>
