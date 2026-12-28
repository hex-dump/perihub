<script lang="ts">
  // The connected devices PeriHub does not know, each with a device request filled in for it.
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, type ReportDevice, type UsbRecorderInfo } from "../lib/api";
  import {
    deviceRequestAddress,
    reportDeviceName,
    reportVersion,
    reportUsbId as usbId,
  } from "../lib/testReport";
  import { requestVerdict } from "../lib/requestFilter";
  import { uniqueBy } from "../lib/unique";
  import { t } from "../lib/i18n/index.svelte";
  import UsbRecorder from "../components/UsbRecorder.svelte";
  import ManualCopy from "../components/ManualCopy.svelte";
  import NoChannel from "../components/NoChannel.svelte";
  import { copyText } from "../lib/clipboard";
  import GithubSend from "../components/GithubSend.svelte";
  import { fitsIssue } from "../lib/githubSend";
  import { issueDraft, prepareForm } from "../lib/reportWizard";
  import { userNames } from "../lib/redact";
  import { isGenericDeviceName } from "../lib/genericDeviceName";

  interface Props {
    /** No supported device is connected: this page is all the sidebar shows. */
    alone: boolean;
    /** "vvvv:pppp" of the devices PeriHub lists by other means (QMK keyboards). */
    shown: string[];
  }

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
  /** A recording is actively running: block sending only while it runs, not after it finishes. */
  let recorderBusy = $state(false);
  /** Finished recordings, by USB id: they go into that device's request. */
  let recordings = $state<Record<string, string>>({});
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

  const needsModel = (device: ReportDevice) =>
    isGenericDeviceName(reportDeviceName(device)) && isGenericDeviceName(effectiveModel(usbId(device)));

  /** The prepared, redacted request for a device: every detail, the whole recording, exact model and machine block. */
  const formFor = (device: ReportDevice) => {
    const id = usbId(device);
    return prepareForm(
      deviceRequestAddress(device, version, system, recordings[id] ?? null, effectiveSoftware(id), effectiveModel(id)),
      "",
      names,
    );
  };

  /** The request as it is sent, copied or saved: same complete redacted draft with exact model and machine block. */
  const draftFor = (device: ReportDevice) => issueDraft(formFor(device));

  async function copy(device: ReportDevice) {
    const text = draftFor(device).body;
    try {
      await copyText(text);
      error = null;
      manual = null;
      copied = usbId(device);
      setTimeout(() => (copied = null), COPIED_MS);
    } catch (e) {
      error = errorText(e);
      manual = text;
    }
  }

  /** The whole report in a text file, for local diagnostics or when too long for one GitHub issue. */
  async function saveFile(device: ReportDevice) {
    try {
      const path = await api.saveReportFile(draftFor(device).body, "perihub-report-" + usbId(device).replace(":", "-"));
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
              <button type="button" class="tiny" disabled={recorderBusy} onclick={() => (recording = $state.snapshot(device))}>
                {recordings[usbId(device)] ? t("settings.usb.again") : t("settings.usb.title")}
              </button>
            {/if}
            <button type="button" class="tiny" disabled={!version} onclick={() => copy(device)}>
              {copied === usbId(device) ? t("settings.testReport.copied") : t("settings.report.copy")}
            </button>
            {#if recordings[usbId(device)] || (version && !fitsIssue(draftFor(device)))}
              <button type="button" class="tiny" disabled={!version} onclick={() => saveFile(device)}>{t("settings.report.saveFile")}</button>
            {/if}
            <button
              type="button"
              disabled={!version || needsModel(device) || (recorderBusy && recordingId === usbId(device))}
              class="primary"
              aria-expanded={sending === usbId(device)}
              onclick={() => (sending = sending === usbId(device) ? null : usbId(device))}
            >
              {t("settings.report.request")}
            </button>
          </div>
        {/if}
      </div>
      {#if sure[usbId(device)]}
        <span class="muted small recorded">{t("settings.report.sureNote", { software: sure[usbId(device)] })}</span>
      {/if}
      {#if sending === usbId(device) && version && !needsModel(device) && !(recorderBusy && recordingId === usbId(device))}
        <div class="card col send-panel">
          <GithubSend draft={draftFor(device)} deviceKey={usbId(device)} previewOpen />
        </div>
      {/if}
      {#if recordings[usbId(device)] && !(recorderBusy && recordingId === usbId(device))}
        <span class="muted small recorded">{t("settings.report.recordingGoes")}</span>
      {/if}
      {#if saved?.id === usbId(device)}
        <div class="notice ok" role="status">{t("settings.report.savedTo", { path: saved.path })}</div>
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
      onbusy={(b) => {
        recorderBusy = b;
        if (b) {
          const id = usbId(device);
          if (recordings[id] !== undefined) {
            const { [id]: _, ...rest } = recordings;
            recordings = rest;
          }
        }
      }}
      onclose={() => {
        recording = null;
        recorderBusy = false;
      }}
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
