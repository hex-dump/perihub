<script lang="ts">
  // "Record the official software": PeriHub records what the device's official software sends it while
  // the user changes one setting at a time, and gives the text for the device request
  // (perihub_core::usbcap, docs/captures.md). It never sends anything: the user sends the request.
  import { onDestroy, onMount } from "svelte";
  import { api, errorText, type ReportDevice, type UsbRecorderInfo, type UsbRecordProgress } from "../lib/api";
  import { capabilities, recordingSteps, stepName } from "../lib/usbRecording";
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
  let error = $state<string | null>(null);

  const planned = $derived(recordingSteps(picked, other));
  const busy = $derived(phase === "starting" || phase === "recording" || phase === "finishing");
  $effect(() => onbusy?.(busy));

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
      phase = "done";
      onrecorded(p.text);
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
      <div class="notice warn">{t("settings.usb.unavailable", { reason: info.reason ?? "" })}</div>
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
    <div class="notice ok">{t("settings.usb.done.a")}<b>{nextButton ?? t("settings.usb.nextButton")}</b>{t("settings.usb.done.b", { action: nextAction ?? t("settings.usb.nextAction") })}</div>
    <details>
      <summary class="small">{t("settings.usb.see")}</summary>
      <pre class="term recording">{result}</pre>
    </details>
  {:else if phase === "cancelled"}
    <div class="notice info">{t("settings.usb.cancelled")}</div>
  {:else if phase === "failed"}
    <div class="notice error" role="alert">{t("settings.usb.failed", { error: error ?? "" })}</div>
    {#if info.windows}
      <p class="small muted">
        Nothing is sent anywhere. You can still send the request without a recording. To try again, install USBPcap
        yourself (from desowin.org/usbpcap, or with Wireshark) and restart Windows: PeriHub then uses it and leaves it
        installed. PeriHub's log (Settings, Open log folder) has the details.
      </p>
    {/if}
  {/if}

  {#each cleanup as line, i (i)}
    <div class="notice small" class:ok={line.startsWith("USBPcap was removed:")} class:warn={!line.startsWith("USBPcap was removed:")}>
      {line}
    </div>
  {/each}

  {#if phase === "done" || phase === "failed" || phase === "cancelled"}
    <button class="ghost self-start" onclick={() => (phase = "setup")}>{t("settings.usb.again")}</button>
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
