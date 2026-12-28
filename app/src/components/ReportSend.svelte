<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, type WriteEntry } from "../lib/api";
  import { copyText } from "../lib/clipboard";
  import { t } from "../lib/i18n/index.svelte";
  import { userNames } from "../lib/redact";
  import { reportVersion } from "../lib/testReport";
  import GithubSend from "./GithubSend.svelte";
  import ManualCopy from "./ManualCopy.svelte";
  import type { PreparedReport } from "./testReportDraft";

  interface Props {
    /** In the notice at the top of a page: "Send test report" as the main button, the copy beside it. */
    compact?: boolean;
    /** Smaller button style for inline device notices when not compact. */
    tiny?: boolean;
    /** Builds the redacted issue draft and local copy text from the loaded app metadata and session writes. */
    build: (version: string, system: string, writes: WriteEntry[], names: string[]) => PreparedReport;
  }

  const COPIED_MS = 3000;

  let { compact = false, tiny = false, build }: Props = $props();
  let version = $state("");
  let system = $state("");
  let names = $state<string[]>([]);
  let copied = $state(false);
  let error = $state<string | null>(null);
  /** The report, when no clipboard took it: shown to select and copy by hand. */
  let manual = $state<string | null>(null);
  /** Whether the preview + authenticated GitHub send panel is open. */
  let open = $state(false);
  /** The writes of this session, for the end of the report: read again before a click. */
  let writes = $state<WriteEntry[]>([]);

  async function loadWrites() {
    try {
      writes = await api.writeLog();
    } catch {
      // The report goes without them.
    }
  }

  const prepared = $derived(version ? build(version, system, writes, names) : null);
  const draft = $derived(prepared?.draft ?? null);
  const hiddenText = (hidden: { what: string; count: number }[]) =>
    hidden.map((h) => `${h.count} ${h.what}${h.count === 1 ? "" : "s"}`).join(", ");

  onMount(async () => {
    loadWrites();
    const v = await getVersion();
    version = v;
    try {
      const settings = await api.appSettings();
      system = settings.system;
      version = reportVersion(v, settings.build);
      names = userNames([settings.config_dir, settings.log_dir].filter((p): p is string => Boolean(p)));
    } catch {
      system = "unknown system";
    }
  });

  // The writes were read when the pointer or the focus came to the button: no waiting before the clipboard.
  async function copy() {
    if (!prepared) return;
    const text = prepared.copyText;
    try {
      await copyText(text);
      error = null;
      manual = null;
      copied = true;
      setTimeout(() => (copied = false), COPIED_MS);
    } catch (e) {
      error = errorText(e);
      manual = text;
    }
  }

  async function toggleSend() {
    if (open) {
      open = false;
      return;
    }
    error = null;
    await loadWrites();
    open = true;
  }
</script>

{#snippet controls()}
  <div class={["row wrap", { compact }]}>
    {#if compact}
      <button
        type="button"
        class="primary"
        disabled={!version}
        aria-expanded={open}
        onpointerenter={loadWrites}
        onfocus={loadWrites}
        onclick={toggleSend}
      >
        {t("settings.testReport.send")}
      </button>
      <button
        type="button"
        class="ghost"
        disabled={!version}
        onpointerenter={loadWrites}
        onfocus={loadWrites}
        onclick={copy}
      >
        {copied ? t("settings.testReport.copied") : t("settings.testReport.copy")}
      </button>
    {:else}
      <button
        type="button"
        class={{ tiny }}
        disabled={!version}
        onpointerenter={loadWrites}
        onfocus={loadWrites}
        onclick={copy}
      >
        {copied ? t("settings.testReport.copied") : t("settings.testReport.copy")}
      </button>
      <button
        type="button"
        class={{ tiny }}
        disabled={!version}
        aria-expanded={open}
        onpointerenter={loadWrites}
        onfocus={loadWrites}
        onclick={toggleSend}
      >
        {t("settings.testReport.send")}
      </button>
    {/if}
  </div>
  {#if open && prepared}
    <div class="col report-note send-panel">
      <div class="row wrap panel-head">
        <span class="small muted grow">
          {#if prepared.hidden.length}
            <b>{t("settings.wizard.hidden")}</b>{t("settings.wizard.hiddenList", { list: hiddenText(prepared.hidden) })}
          {:else}
            {t("settings.wizard.nothingPrivate")}
          {/if}
        </span>
        <button type="button" class="ghost tiny" onclick={() => (open = false)}>
          {t("settings.common.close")}
        </button>
      </div>
      <GithubSend {draft} previewOpen />
    </div>
  {/if}
  {#if error}<div class="notice error report-note" role="alert">{error}</div>{/if}
  {#if manual}<ManualCopy text={manual} />{/if}
{/snippet}

{#if compact}
  {@render controls()}
{:else}
  <div class="col report-stack">
    {@render controls()}
  </div>
{/if}

<style>
  .report-stack {
    width: 100%;
    gap: 10px;
  }

  .wrap {
    gap: 8px;
    flex-wrap: wrap;
  }

  .compact {
    gap: 8px;
  }

  .compact button {
    padding: 5px 14px;
    font-size: 13px;
  }

  .compact ~ .report-note {
    flex: 1 0 100%;
    min-width: 0;
  }

  .send-panel {
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--panel);
    gap: 10px;
  }

  .panel-head {
    align-items: center;
    gap: 8px;
  }

  .tiny {
    padding: 4px 10px;
    font-size: 13px;
  }
</style>
