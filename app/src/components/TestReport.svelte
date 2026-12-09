<script lang="ts">
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, type MouseInfo, type WriteEntry } from "../lib/api";
  import { reportVersion, testFormUrl, testReport } from "../lib/testReport";
  import { fitsGithubLink } from "../lib/githubLink";
  import { copyText } from "../lib/clipboard";
  import ManualCopy from "./ManualCopy.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { readOnly, withWriteLog } from "../lib/readOnly.svelte";

  interface Props {
    mouse: MouseInfo;
    /** In the notice at the top of a page: "Send test report" as the main button, the copy beside it. */
    compact?: boolean;
  }

  const COPIED_MS = 3000;

  let { mouse, compact = false }: Props = $props();
  let version = $state("");
  let system = $state("");
  let copied = $state(false);
  let error = $state<string | null>(null);
  /** The report, when no clipboard took it: shown to select and copy by hand. */
  let manual = $state<string | null>(null);
  /** The report was too long for the form's address: it went to the clipboard instead. */
  let pasted = $state(false);
  /** The writes of this session, for the end of the report: read again before a click. */
  let writes = $state<WriteEntry[]>([]);

  async function loadWrites() {
    try {
      writes = await api.writeLog();
    } catch {
      // The report goes without them.
    }
  }

  const report = () => withWriteLog(testReport(mouse, version, system), writes, readOnly.on);

  onMount(async () => {
    loadWrites();
    const v = await getVersion();
    const settings = await api.appSettings();
    version = reportVersion(v, settings.build);
    system = settings.system;
  });

  async function copy() {
    const text = report();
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

  // The writes were read when the pointer or the focus came to the button: no waiting before the
  // clipboard. A report too long for the address (a long transcript) is pasted into the form.
  async function openForm() {
    const text = report();
    let url = testFormUrl(mouse, version, system, text);
    pasted = false;
    if (!fitsGithubLink(url)) {
      try {
        await copyText(text);
        manual = null;
      } catch (e) {
        error = errorText(e);
        manual = text;
        return;
      }
      url = testFormUrl(mouse, version, system, "");
      pasted = true;
    }
    api.openTestForm(url).catch((e) => (error = errorText(e)));
  }
</script>

<div class="row wrap" class:compact>
  {#if compact}
    <button type="button" class="primary" disabled={!version} onpointerenter={loadWrites} onfocus={loadWrites} onclick={openForm}>
      {t("settings.testReport.send")}
    </button>
    <button type="button" class="ghost" disabled={!version} onpointerenter={loadWrites} onfocus={loadWrites} onclick={copy}>
      {copied ? t("settings.testReport.copied") : t("settings.testReport.copy")}
    </button>
  {:else}
    <button type="button" disabled={!version} onpointerenter={loadWrites} onfocus={loadWrites} onclick={copy}>
      {copied ? t("settings.testReport.copied") : t("settings.testReport.copy")}
    </button>
    <button type="button" disabled={!version} onpointerenter={loadWrites} onfocus={loadWrites} onclick={openForm}>
      {t("settings.testReport.open")}
    </button>
  {/if}
</div>
{#if pasted}
  <div class="notice info report-note">{t("settings.testReport.pasted")}</div>
{/if}
{#if error}<div class="notice error report-note" role="alert">{error}</div>{/if}
{#if manual}<ManualCopy text={manual} />{/if}

<style>
  .compact {
    gap: 8px;
  }

  .compact button {
    padding: 5px 14px;
    font-size: 13px;
  }

  .compact ~ .report-note {
    flex: 1 0 100%;
  }
</style>
