<script lang="ts">
  // Copy test report / Open test form for Corsair devices and the G300 (the device test form).
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, type WriteEntry } from "../lib/api";
  import { deviceTestFormUrl, reportVersion, type DeviceTestFields } from "../lib/testReport";
  import { fitsGithubLink } from "../lib/githubLink";
  import { copyText } from "../lib/clipboard";
  import ManualCopy from "./ManualCopy.svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { readOnly, withWriteLog } from "../lib/readOnly.svelte";

  interface Props {
    /** What PeriHub knows about the device, for this version and system. */
    fields: (version: string, system: string) => DeviceTestFields;
    /** In the notice at the top of a page: "Send test report" as the main button, the copy beside it. */
    compact?: boolean;
  }

  const COPIED_MS = 3000;

  let { fields, compact = false }: Props = $props();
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

  function report(): DeviceTestFields {
    const f = fields(version, system);
    return { ...f, report: withWriteLog(f.report, writes, readOnly.on) };
  }

  onMount(async () => {
    loadWrites();
    const v = await getVersion();
    version = v;
    try {
      const settings = await api.appSettings();
      system = settings.system;
      version = reportVersion(v, settings.build);
    } catch {
      system = "unknown system";
    }
  });

  async function copy() {
    const text = report().report;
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
    const fields = report();
    let url = deviceTestFormUrl(fields, version, system);
    pasted = false;
    if (!fitsGithubLink(url)) {
      try {
        await copyText(fields.report);
        manual = null;
      } catch (e) {
        error = errorText(e);
        manual = fields.report;
        return;
      }
      url = deviceTestFormUrl({ ...fields, report: "" }, version, system);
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
    <button type="button" class="tiny" disabled={!version} onpointerenter={loadWrites} onfocus={loadWrites} onclick={copy}>
      {copied ? t("settings.testReport.copied") : t("settings.testReport.copy")}
    </button>
    <button type="button" class="tiny" disabled={!version} onpointerenter={loadWrites} onfocus={loadWrites} onclick={openForm}>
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
  .wrap {
    gap: 8px;
    flex-wrap: wrap;
  }

  .compact button {
    padding: 5px 14px;
    font-size: 13px;
  }

  /* In the notice's row of buttons, a message takes its own line. */
  .compact ~ .report-note {
    flex: 1 0 100%;
  }
</style>
