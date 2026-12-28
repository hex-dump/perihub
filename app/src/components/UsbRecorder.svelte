<script lang="ts">
  // "Record the official software": PeriHub records what the device's official software sends it while
  // the user changes one setting at a time, and gives the text for the device request
  // (perihub_core::usbcap, docs/captures.md). It never sends anything: the user sends the request.
  import { onDestroy, onMount } from "svelte";
  import {
    api,
    errorText,
    type ReportDevice,
    type UsbRecorderInfo,
    type UsbRecordProgress,
    type UsbRecordQuality,
    type UsbRecordSummary,
  } from "../lib/api";
  import {
    autoIncludesRecording,
    capabilities,
    isDiagnosticQuality,
    partialReason,
    recordingSteps,
    stepName,
    type PartialReason,
  } from "../lib/usbRecording";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    device: ReportDevice;
    info: UsbRecorderInfo;
    /** The recording as text, for the request. */
    onrecorded: (text: string) => void;
    onclose: () => void;
    /** Called when a recording starts or ends (true while one runs). */
    onbusy?: (busy: boolean) => void;
    /** The button the end of the recording points to, and what it does. */
    nextButton?: string;
    nextAction?: string;
  }

  let { device, info, onrecorded, onclose, onbusy, nextButton, nextAction }: Props = $props();

  type Phase = "setup" | "starting" | "recording" | "finishing" | "done" | "failed" | "cancelled";
  let phase = $state<Phase>("setup");
  let picked = $state<string[]>([]);
  let other = $state("");
  let understood = $state(false);
  let steps = $state<string[]>([]);
  let current = $state(0);
  let note = $state("");
  /** When each step started, and its name once it is done. */
  let started: number[] = [];
  let names: string[] = [];
  let status = $state("");
  let cleanup = $state<string[]>([]);
  let result = $state<string | null>(null);
  let summary = $state<UsbRecordSummary | null>(null);
  let included = $state(false);
  let error = $state<string | null>(null);

  const planned = $derived(recordingSteps(picked, other));
  const busy = $derived(phase === "starting" || phase === "recording" || phase === "finishing");
  const quality = $derived<UsbRecordQuality>(summary?.quality ?? "partial");
  const isDiagnostic = $derived(isDiagnosticQuality(quality));
  const isPartial = $derived(quality === "partial");
  const reason = $derived<PartialReason>(summary ? partialReason(summary) : "review");
  $effect(() => onbusy?.(busy));

  function partialMessage(r: PartialReason): string {
    if (r === "truncated") return t("settings.usb.quality.partialCut");
    if (r === "read_only") return t("settings.usb.quality.partialReadOnly");
    if (r === "failed_only") return t("settings.usb.quality.partialFailed");
    if (r === "before_steps") return t("settings.usb.quality.partialBeforeSteps");
    return t("settings.usb.quality.partialReview");
  }

  function diagnosticMessage(q: UsbRecordQuality): string {
    if (q === "device_not_found") return t("settings.usb.quality.deviceNotFound");
    if (q === "empty") return t("settings.usb.quality.empty");
    return t("settings.usb.quality.enumerationOnly");
  }

  function includeResult() {
    if (result === null) return;
    included = true;
    onrecorded(result);
  }

  function retry() {
    phase = "setup";
    result = null;
    summary = null;
    included = false;
    error = null;
    cleanup = [];
  }

  function toggle(id: string, on: boolean) {
    picked = on ? [...picked, id] : picked.filter((p) => p !== id);
  }

  function received(p: UsbRecordProgress) {
    // The removal of a leftover USBPcap (App.svelte) speaks on the same channel.
    if (!busy) return;
    if (p.state === "status") status = p.text;
    else if (p.state === "cleanup") cleanup = [...cleanup, p.text];
    else if (p.state === "recording") {
      phase = "recording";
      current = 0;
      started = [Date.now()];
      names = [];
      status = "";
    } else if (p.state === "done") {
      result = p.text;
      summary = p.summary ?? null;
      phase = "done";
      if (autoIncludesRecording(p.summary)) {
        included = true;
        onrecorded(p.text);
      } else {
        included = false;
      }
    } else if (p.state === "cancelled") phase = "cancelled";
    else if (p.state === "failed") {
      error = p.text;
      phase = "failed";
    }
  }

  let unlisten: (() => void) | null = null;
  onMount(() => {
    api.onUsbRecord(received).then((u) => (unlisten = u));
  });
  onDestroy(() => {
    unlisten?.();
    // Leaving the page ends a recording: USBPcap is removed all the same.
    if (busy) api.usbRecordCancel().catch(() => {});
  });

  async function start() {
    steps = planned;
    cleanup = [];
    result = null;
    summary = null;
    included = false;
    error = null;
    status = info.windows ? t("settings.usb.waitAdmin") : t("settings.usb.waitPassword");
    phase = "starting";
    try {
      await api.usbRecordStart(device);
    } catch (e) {
      error = errorText(e);
      phase = "failed";
    }
  }

  async function next() {
    names[current] = stepName(steps[current], note);
    note = "";
    if (current < steps.length - 1) {
      current += 1;
      started[current] = Date.now();
      return;
    }
    phase = "finishing";
    status = t("settings.usb.finishing");
    try {
      await api.usbRecordStop(started.map((at_ms, i) => ({ at_ms, name: names[i] ?? stepName(steps[i], "") })));
    } catch (e) {
      error = errorText(e);
      phase = "failed";
    }
  }

  function cancel() {
    status = t("settings.usb.cancelling");
    phase = "finishing";
    api.usbRecordCancel().catch((e) => {
      error = errorText(e);
      phase = "failed";
    });
  }
</script>

<div class="card col recorder" role="region" aria-label={t("settings.usb.title")}>
  <div class="row">
    <b class="grow">{t("settings.usb.title")}</b>
    {#if !busy}<button class="ghost tiny" onclick={onclose}>{t("settings.common.close")}</button>{/if}
  </div>

  {#if phase === "setup"}
    {#if !info.available}
      <div class="notice warn">{info.reason_code === "store" ? t("shell.recorder.store") : t("settings.usb.unavailable", { reason: info.reason ?? "" })}</div>
    {:else}
      <p class="small">
        {t("settings.usb.intro")}
      </p>
      <ul class="small">
        {#if info.windows}
          <li>
            {t("settings.usb.win.a")}<b>USBPcap</b>{t("settings.usb.win.b")}<b>{t("settings.usb.win.c")}</b>{t("settings.usb.win.d")}
          </li>
          <li>
            {t("settings.usb.disc.a")}<b>{t("settings.usb.disc.b")}</b>{t("settings.usb.disc.c")}
          </li>
        {:else}
          <li>
            {t("settings.usb.lin.a")}<b>usbmon</b>{t("settings.usb.lin.b")}
          </li>
        {/if}
        <li>
          {t("settings.usb.only.a")}<b>{t("settings.usb.only.b")}</b>{t("settings.usb.only.c")}
        </li>
        <li>{t("settings.usb.openSoftware")}</li>
      </ul>
      <span class="small muted">{t("settings.usb.whatChange")}</span>
      <div class="row wrap caps">
        {#each capabilities() as c (c.id)}
          <label class="row small">
            <input
              type="checkbox"
              checked={picked.includes(c.id)}
              onchange={(e) => toggle(c.id, (e.target as HTMLInputElement).checked)}
            />
            {c.label}
          </label>
        {/each}
      </div>
      <label class="field">
        {t("settings.usb.else")}
        <textarea rows="2" bind:value={other} placeholder={t("settings.usb.elsePlaceholder")}></textarea>
      </label>
      <label class="row small">
        <input type="checkbox" bind:checked={understood} />
        {info.windows
          ? t("settings.usb.understoodWin")
          : t("settings.usb.understood")}
      </label>
      <div class="row">
        <button disabled={!understood || planned.length === 0} onclick={start}>{t("settings.usb.start")}</button>
        {#if planned.length}<span class="small muted">{t("settings.usb.steps", { count: planned.length })}</span>{/if}
      </div>
    {/if}
  {:else if phase === "recording"}
    <div class="col tight">
      <span class="small muted">{t("settings.usb.stepOf", { n: current + 1, total: steps.length })}</span>
      <b>{steps[current]}</b>
      <span class="small muted">
        {t("settings.usb.makeChange")}
      </span>
    </div>
    <label class="field">
      {t("settings.usb.changed")}
      <input type="text" bind:value={note} maxlength="200" placeholder={t("settings.usb.changedPlaceholder")} />
    </label>
    <ol class="small steps">
      {#each steps as step, i (i)}
        <li class:done={i < current} class:current={i === current}>{step}</li>
      {/each}
    </ol>
    <div class="row">
      <button onclick={next}>{current < steps.length - 1 ? t("settings.usb.doneNext") : t("settings.usb.doneFinish")}</button>
      <button class="ghost" onclick={cancel}>{t("settings.common.cancel")}</button>
    </div>
  {:else if phase === "starting" || phase === "finishing"}
    <p class="loading">{status}</p>
    {#if phase === "starting"}<button class="ghost self-start" onclick={cancel}>{t("settings.common.cancel")}</button>{/if}
  {:else if phase === "done"}
    {#if quality === "captured"}
      <div class="notice ok">
        {t("settings.usb.done.a")}<b>{nextButton ?? t("settings.usb.nextButton")}</b>{t("settings.usb.done.b", { action: nextAction ?? t("settings.usb.nextAction") })}
        {t("settings.usb.quality.captured")}
      </div>
    {:else if isPartial && included}
      <div class="notice ok">
        {t("settings.usb.done.a")}<b>{nextButton ?? t("settings.usb.nextButton")}</b>{t("settings.usb.done.b", { action: nextAction ?? t("settings.usb.nextAction") })}
      </div>
    {:else if isPartial}
      <div class="notice warn" role="status">{partialMessage(reason)}</div>
    {:else if included}
      <div class="notice info">
        {t("settings.usb.includedDiagnostic.a")}<b>{nextButton ?? t("settings.usb.nextButton")}</b>{t("settings.usb.done.b", { action: nextAction ?? t("settings.usb.nextAction") })}
      </div>
    {:else}
      <div class="notice warn" role="status">
        {diagnosticMessage(quality)}{#if summary?.truncated} {t("settings.usb.alsoCut")}{/if}
      </div>
    {/if}

    {#if summary?.found}
      <p class="small muted">
        {t("settings.usb.stats", { transfers: summary.transfers, useful: summary.useful_ok_transfers })}
      </p>
      {#if summary.steps.length > 0}
        <ul class="small step-counts">
          {#each summary.steps as s, i (i)}
            <li>{t("settings.usb.stepCount", { name: s.name, transfers: s.transfers, useful: s.useful })}</li>
          {/each}
        </ul>
      {/if}
    {/if}

    <details open={isPartial && !included}>
      <summary class="small">{t("settings.usb.see")}</summary>
      <pre class="term recording">{result}</pre>
    </details>

    {#if !included && (isPartial || isDiagnostic)}
      <div class="row wrap">
        <button onclick={retry}>{t("settings.usb.again")}</button>
        <button class="ghost" onclick={includeResult}>
          {isPartial ? t("settings.usb.includePartial") : t("settings.usb.includeDiagnostic")}
        </button>
      </div>
    {/if}
  {:else if phase === "cancelled"}
    <div class="notice info">{t("settings.usb.cancelled")}</div>
  {:else if phase === "failed"}
    <div class="notice error" role="alert">{t("settings.usb.failed", { error: error ?? "" })}</div>
    {#if info.windows}
      <p class="small muted">{t("settings.usb.failedWindows")}</p>
    {/if}
  {/if}

  {#each cleanup as line, i (i)}
    <div class="notice small" class:ok={line.startsWith("USBPcap was removed:")} class:warn={!line.startsWith("USBPcap was removed:")}>
      {line}
    </div>
  {/each}

  {#if (phase === "done" && included) || phase === "failed" || phase === "cancelled"}
    <button class="ghost self-start" onclick={retry}>{t("settings.usb.again")}</button>
  {/if}
</div>

<style>
  .recorder ul {
    margin: 0;
    padding-left: 18px;
  }

  .caps {
    gap: 6px 16px;
  }

  .tight {
    gap: 4px;
  }

  .steps {
    margin: 0;
    padding-left: 20px;
  }

  .steps .done {
    color: var(--muted);
    text-decoration: line-through;
  }

  .steps .current {
    font-weight: 600;
  }

  .recording {
    max-height: 320px;
    overflow: auto;
    white-space: pre;
    font-size: 12px;
  }

  .self-start {
    align-self: flex-start;
  }
</style>
