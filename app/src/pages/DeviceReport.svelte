<script lang="ts">
  // The connected devices PeriHub does not know, each with a device request filled in for it.
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, type ReportDevice, type UsbRecorderInfo } from "../lib/api";
  import {
    deviceDetails,
    deviceRequestAddress,
    deviceRequestLink,
    fitsInBox,
    reportDeviceName,
    reportVersion,
    requestBlock,
    reportUsbId as usbId,
  } from "../lib/testReport";
  import { requestVerdict } from "../lib/requestFilter";
  import { uniqueBy } from "../lib/unique";
  import { currentLanguage, t } from "../lib/i18n/index.svelte";
  import UsbRecorder from "../components/UsbRecorder.svelte";
  import ManualCopy from "../components/ManualCopy.svelte";
  import NoChannel from "../components/NoChannel.svelte";
  import { copyText } from "../lib/clipboard";
  import GithubSend from "../components/GithubSend.svelte";
  import { issueDraft, prepareForm } from "../lib/reportWizard";
  import { userNames } from "../lib/redact";
  import { isGenericDeviceName } from "../lib/genericDeviceName";

  interface Props {
    /** No supported device is connected: this page is all the sidebar shows. */
    alone: boolean;
    /** "vvvv:pppp" of the devices PeriHub lists by other means (QMK keyboards). */
    shown: string[];
  }

  const BLANK_FORM = "https://github.com/hex-dump/perihub/issues/new?template=device_request.yml&";
  /** The list is taken again while the page is open, as devices come and go. */
  const REFRESH_MS = 2000;
  const COPIED_MS = 3000;

  let { alone, shown }: Props = $props();
  let devices = $state<ReportDevice[] | null>(null);
  let version = $state("");
  let system = $state("");
  let copied = $state<string | null>(null);
  let error = $state<string | null>(null);
  /** What "Record the official software" can do here; null until asked. */
  let recorder = $state<UsbRecorderInfo | null>(null);
  /** The device whose recorder is open. A copy, kept apart from the list: its USB devices disconnect for a
   * moment when a recording starts on Windows, and the recording must not end with its row. */
  let recording = $state<ReportDevice | null>(null);
  const recordingId = $derived(recording ? usbId(recording) : null);
  /** Finished recordings, by USB id: they go into that device's request. */
  let recordings = $state<Record<string, string>>({});
  /** Said after a request whose recording did not fit in the link (or a copy too long for one box on GitHub):
   * the device, the size of the whole report, and whether it has to go in as a file. */
  let pasteHint = $state<{ id: string; size: number; file: boolean; copied: boolean } | null>(null);
  /** A report no clipboard took, shown to select and copy by hand. */
  let manual = $state<string | null>(null);
  /** Where the report file was saved, for the device it was saved for. */
  let saved = $state<{ id: string; path: string } | null>(null);
  /** The program a user named for a device PeriHub sees no settings channel on, by USB id: its request opens with it. */
  let sure = $state<Record<string, string>>({});
  /** Retail brand/model and official software typed for devices whose USB name is generic. */
  let exactModels = $state<Record<string, string>>({});
  let officialSoftware = $state<Record<string, string>>({});
  const effectiveModel = (id: string) => (exactModels[id] ?? "").trim();
  const effectiveSoftware = (id: string) => (officialSoftware[id] ?? sure[id] ?? "").trim();
  /** User names to hide in what is sent, as the test wizard hides them. */
  let names = $state<string[]>([]);
  /** This build can send a request from the app (it has the GitHub App's client id). */
  let githubReady = $state(false);
  /** The device whose request is open for sending from the app. */
  let sending = $state<string | null>(null);
  /** The USB id of a single newly connected requestable device. */
  let recentId = $state<string | null>(null);

  const all = $derived(
    uniqueBy(
      (devices ?? []).filter((d) => !shown.includes(usbId(d))),
      usbId,
    ),
  );
  const verdicts = $derived(new Map(all.map((d) => [usbId(d), requestVerdict(d)])));
  /** The devices a request can be made for, or is held back for until the user says its software changes settings. */
  const listed = $derived(all.filter((d) => verdicts.get(usbId(d))?.kind !== "not-input"));
  /** Not a mouse, keyboard or receiver: listed with why there is nothing to request (a headset is not listed at all). */
  const ignored = $derived(
    all.filter((d) => {
      const verdict = verdicts.get(usbId(d));
      return verdict?.kind === "not-input" && !verdict.headset;
    }),
  );
  const held = (device: ReportDevice) => verdicts.get(usbId(device))?.kind === "no-channel" && sure[usbId(device)] === undefined;

  /** The list as last shown: the same list again changes nothing on screen, so it is not set again. */
  let shownJson = "";
  let loading = false;
  let seenIds: Set<string> | null = null;

  async function load() {
    if (loading) return;
    loading = true;
    try {
      const next = await api.devicesForReport();
      const json = JSON.stringify(next);
      if (json !== shownJson) {
        shownJson = json;
        devices = next;
        const previous = seenIds;
        seenIds = new Set(listed.map(usbId));
        if (previous) {
          const added = [...seenIds].filter((id) => !previous.has(id));
          if (added.length || (recentId && !seenIds.has(recentId))) {
            recentId = added.length === 1 ? added[0] : null;
          }
        }
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      loading = false;
    }
  }

  onMount(() => {
    load();
    api.usbRecordInfo().then((i) => (recorder = i), () => {});
    getVersion().then((v) => (version = version || v));
    Promise.resolve()
      .then(() => api.githubStatus())
      .then((s) => (githubReady = s.configured), () => (githubReady = false));
    api
      .appSettings()
      .then(async (s) => {
        system = s.system;
        version = reportVersion(await getVersion(), s.build);
        names = userNames([s.config_dir, s.log_dir]);
      })
      .catch(() => (system = "unknown system"));
    // Not while the window is minimized: nobody sees the list.
    const timer = setInterval(() => document.hidden || load(), REFRESH_MS);
    return () => clearInterval(timer);
  });

  /** The whole report of a device: the raw descriptors and its USB recording, if there is one. */
  const whole = (device: ReportDevice) =>
    (effectiveModel(usbId(device)) ? "Device model: " + effectiveModel(usbId(device)) + "\n" : "") +
    deviceDetails(device, version, system, true, recordings[usbId(device)] ?? null, true, requestBlock(device, version, system, effectiveSoftware(usbId(device))));

  const needsModel = (device: ReportDevice) =>
    isGenericDeviceName(reportDeviceName(device)) && isGenericDeviceName(effectiveModel(usbId(device)));

  async function request(device: ReportDevice | null) {
    if (device && needsModel(device)) return;
    pasteHint = null;
    const id = device ? usbId(device) : "";
    const recorded = device ? (recordings[id] ?? null) : null;
    const text = device && recorded ? whole(device) : "";
    // A report too long for one box on GitHub cannot be pasted: it goes in as a file.
    const file = !fitsInBox(text);
    const link = device
      ? deviceRequestLink(device, version, system, recorded, file, effectiveSoftware(id), effectiveModel(id))
      : { url: BLANK_FORM, shortened: false };
    // A recording that does not fit in the link is copied whole, for the user to paste.
    if (device && recorded && link.shortened) {
      let done = false;
      if (!file) {
        try {
          await copyText(text);
          done = true;
          manual = null;
        } catch (e) {
          error = errorText(e);
          manual = text;
        }
      }
      // Said whatever happened: the buttons of the notice can copy or save it again.
      pasteHint = { id: usbId(device), size: text.length, file, copied: done };
    }
    api.openTestForm(link.url).catch((e) => (error = errorText(e)));
  }

  async function copy(device: ReportDevice) {
    // The whole text, with the raw descriptors, which the link may have had to leave out.
    const text = whole(device);
    try {
      await copyText(text);
      error = null;
      manual = null;
      copied = usbId(device);
      setTimeout(() => (copied = null), COPIED_MS);
      // Too long for one box on GitHub: it can be copied, but not pasted into the form whole.
      if (!fitsInBox(text)) pasteHint = { id: usbId(device), size: text.length, file: true, copied: true };
    } catch (e) {
      error = errorText(e);
      manual = text;
    }
  }

  /** The request as it is sent from the app: every detail and the whole recording, private details hidden, the same
   * headings as the form and the block last (issueDraft). */
  const draftFor = (device: ReportDevice) => {
    const id = usbId(device);
    return issueDraft(
      prepareForm(
        deviceRequestAddress(device, version, system, recordings[id] ?? null, effectiveSoftware(id), effectiveModel(id)),
        "",
        names,
      ),
    );
  };

  /** The whole report in a text file, to attach to the request. */
  async function saveFile(device: ReportDevice) {
    try {
      const path = await api.saveReportFile(whole(device), "perihub-report-" + usbId(device).replace(":", "-"));
      error = null;
      if (path) saved = { id: usbId(device), path };
    } catch (e) {
      error = errorText(e);
    }
  }
</script>

<header class="page-head">
  <h1>{t("settings.report.title")}</h1>
</header>

<p class="lead">
  {#if alone}<b>{t("settings.report.none")}</b>{/if}
  {t("settings.report.quick")}
</p>
<details class="privacy small muted">
  <summary>{t("settings.report.privacy")}</summary>
  <p>{t("settings.report.lead.a")}<b>{t("settings.usb.title")}</b>{t("settings.report.lead.b")}</p>
</details>
{#if error}<div class="notice error" role="alert">{error}</div>{/if}
{#if manual}<ManualCopy text={manual} />{/if}

{#if devices === null}
  <p class="loading">{t("settings.report.looking")}</p>
{:else if listed.length === 0}
  <div class="card col">
    <p>{t("settings.report.noOther")}</p>
    <button type="button" class="self-start" disabled={!version} onclick={() => request(null)}>{t("settings.report.empty")}</button>
  </div>
{:else}
  <p class="muted small hint">
    {t("settings.report.chipHint")}
  </p>
  <div class="col list">
    {#each listed as device (usbId(device))}
      <div class="card row wrap device" data-recent={recentId === usbId(device)}>
        {#if recentId === usbId(device)}<strong class="recent" role="status">{t("settings.report.recent")}</strong>{/if}
        <span class="col tight grow">
          <b>{reportDeviceName(device)}</b>
          <span class="muted small">
            {t("settings.report.deviceLine", { id: usbId(device), bus: device.bus, collections: t("settings.report.collections", { count: device.collections.length }) })}
          </span>
        </span>
        {#if held(device)}
          <div class="held">
            <NoChannel onsure={(software) => (sure = { ...sure, [usbId(device)]: software })} />
          </div>
        {:else}
          {#if isGenericDeviceName(reportDeviceName(device))}
            <div class="col generic-fields">
              <span class="small muted">{t("settings.report.genericHint")}</span>
              <div class="row wrap generic-inputs">
                <label class="col grow">
                  <span class="small">{t("settings.report.exactModel")}</span>
                  <input
                    type="text"
                    maxlength="80"
                    required
                    bind:value={exactModels[usbId(device)]}
                    placeholder={t("settings.report.exactModelPlaceholder")}
                  />
                </label>
                {#if !sure[usbId(device)]}
                  <label class="col grow">
                    <span class="small">{t("settings.report.officialSoftware")}</span>
                    <input
                      type="text"
                      maxlength="80"
                      bind:value={officialSoftware[usbId(device)]}
                      placeholder={t("settings.report.officialSoftwarePlaceholder")}
                    />
                  </label>
                {/if}
              </div>
            </div>
          {/if}
          {#if recorder && device.bus === "USB" && !recordings[usbId(device)]}
            <span class="small muted">{t("settings.report.captureHint")}</span>
          {/if}
          <div class="row wrap actions">
            {#if recorder && device.bus === "USB" && recordingId !== usbId(device)}
              <button type="button" class="tiny" disabled={recording !== null} onclick={() => (recording = $state.snapshot(device))}>
                {recordings[usbId(device)] ? t("settings.usb.again") : t("settings.usb.title")}
              </button>
            {/if}
            <button type="button" class="tiny" disabled={!version} onclick={() => copy(device)}>
              {copied === usbId(device) ? t("settings.testReport.copied") : t("settings.report.copy")}
            </button>
            {#if recordings[usbId(device)]}
              <button type="button" class="tiny" disabled={!version} onclick={() => saveFile(device)}>{t("settings.report.saveFile")}</button>
            {/if}
            <button
              type="button"
              disabled={!version || needsModel(device) || recordingId === usbId(device)}
              class="primary"
              aria-expanded={githubReady ? sending === usbId(device) : undefined}
              onclick={() => (githubReady ? (sending = sending === usbId(device) ? null : usbId(device)) : request(device))}
            >
              {t("settings.report.request")}
            </button>
          </div>
        {/if}
      </div>
      {#if sure[usbId(device)]}
        <span class="muted small recorded">{t("settings.report.sureNote", { software: sure[usbId(device)] })}</span>
      {/if}
      {#if githubReady && sending === usbId(device) && version && !needsModel(device) && recordingId !== usbId(device)}
        <div class="card col send-panel">
          {#snippet byForm(primary: boolean, busy: boolean)}
            <button type="button" class:primary disabled={busy} onclick={() => request(device)}>
              {primary ? t("settings.wizard.openForm") : t("settings.github.formInstead")}
            </button>
          {/snippet}
          <GithubSend draft={draftFor(device)} deviceKey={usbId(device)} fallback={byForm} previewOpen />
        </div>
      {/if}
      {#if recordings[usbId(device)] && recordingId !== usbId(device)}
        <span class="muted small recorded">{t("settings.report.recordingGoes")}</span>
      {/if}
      {#if pasteHint?.id === usbId(device)}
        <div class="notice warn col" role="status">
          {#if pasteHint.file}
            <span>
              {t("settings.report.tooLong.a", { size: pasteHint.size.toLocaleString(currentLanguage()) })}<b>{t("settings.report.saveFile")}</b>{t("settings.report.tooLong.b")}
            </span>
          {:else}
            <span>
              {t("settings.report.cutShort")}
              {#if pasteHint.copied}
                <!-- "What PeriHub saw" is the label of that field in GitHub's form, which is in English. -->
                {t("settings.report.hint.a")}<b>What PeriHub saw</b>{t("settings.report.hint.b")}
              {:else}
                {t("settings.report.notCopied.a")}<b>{t("settings.report.copyWhole")}</b>{t("settings.report.notCopied.b")}<b>{t("settings.report.saveFile")}</b>{t("settings.report.notCopied.c")}
              {/if}
            </span>
          {/if}
          <span class="row">
            {#if !pasteHint.file}
              <button type="button" class="tiny" onclick={() => copy(device)}>
                {copied === usbId(device) ? t("settings.testReport.copied") : t("settings.report.copyWhole")}
              </button>
            {/if}
            <button type="button" class="tiny" onclick={() => saveFile(device)}>{t("settings.report.saveFile")}</button>
          </span>
          {#if saved?.id === usbId(device)}<span class="small">{t("settings.report.savedTo", { path: saved.path })}</span>{/if}
        </div>
      {/if}
    {/each}
  </div>
{/if}

{#if devices !== null && ignored.length > 0}
  <h2 class="ignored-title">{t("settings.report.notInputTitle")}</h2>
  <div class="col list">
    {#each ignored as device (usbId(device))}
      <div class="card col tight ignored">
        <b>{reportDeviceName(device)}</b>
        <span class="muted small">{t("settings.report.deviceLine", { id: usbId(device), bus: device.bus, collections: t("settings.report.collections", { count: device.collections.length }) })}</span>
        <span class="muted small">{t("settings.report.notInput")}</span>
      </div>
    {/each}
  </div>
{/if}

{#if recorder && recording}
  {@const device = recording}
  <div class="recorder-slot">
    <UsbRecorder
      {device}
      info={recorder}
      onrecorded={(text) => (recordings = { ...recordings, [usbId(device)]: text })}
      onclose={() => (recording = null)}
    />
  </div>
{/if}

<style>
  .recorder-slot {
    margin-top: 10px;
  }

  .privacy {
    margin: 8px 0 16px;
  }

  summary {
    cursor: pointer;
    width: fit-content;
  }

  .device[data-recent="true"] {
    border-color: var(--accent);
  }

  .recent {
    border-inline-start: 3px solid var(--accent);
    padding-inline-start: 8px;
  }

  .actions {
    margin-inline-start: auto;
    gap: 8px;
  }

  .generic-fields {
    gap: 8px;
    flex: 1 0 100%;
    min-width: 0;
  }

  .hint {
    margin: 12px 0 10px;
  }

  .list {
    gap: 10px;
  }

  .device {
    gap: 12px;
  }

  .self-start {
    align-self: flex-start;
  }

  .recorded {
    margin: -4px 0 0 4px;
  }

  .held {
    flex: 1 0 100%;
  }

  .ignored-title {
    margin: 22px 0 10px;
    font-size: 14px;
    color: var(--muted);
  }

  .ignored {
    opacity: 0.85;
  }

  .send-panel {
    gap: 10px;
  }

  .generic-inputs {
    gap: 10px;
  }

  .generic-inputs label {
    gap: 4px;
    min-width: 180px;
  }
</style>
