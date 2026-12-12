<script lang="ts">
  // A guided test report: pick the device, read it (only reads), see exactly what the report holds,
  // tick what was tried, and send it through PeriHub's form on GitHub.
  import { onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, type DeviceStatus, type ReportDevice, type UsbRecorderInfo, type WriteEntry } from "../lib/api";
    import { t } from "../lib/i18n/index.svelte";
  import UsbRecorder from "../components/UsbRecorder.svelte";
  import ManualCopy from "../components/ManualCopy.svelte";
  import NoChannel from "../components/NoChannel.svelte";
  import { copyText } from "../lib/clipboard";
  import { userNames } from "../lib/redact";
  import { reportVersion } from "../lib/testReport";
  import { stateStatus } from "../lib/status";
  import Status from "../components/Status.svelte";
  import { readOnly, writeLogLines } from "../lib/readOnly.svelte";
  import {
    candidates, checkText, checklist, checklistText, formAddress, formUrl, needsPaste, prepareForm, readDevice, reportText, stateText,
    type Answer, type Candidate, type Probed, type Reading,
  } from "../lib/reportWizard";

  interface Props {
    status: DeviceStatus;
    /** A device of the list to start with, as the prompt for an unconfirmed device asks: it is read at once. */
    start?: string | null;
  }

  type Step = "pick" | "read" | "record" | "preview" | "tried" | "send";

  const titles = (): Record<Step, string> => ({
    pick: t("settings.wizard.step.pick"),
    read: t("settings.wizard.step.read"),
    record: t("settings.wizard.step.record"),
    preview: t("settings.wizard.step.preview"),
    tried: t("settings.wizard.step.tried"),
    send: t("settings.wizard.step.send"),
  });
  /** Names of the fields of the forms, as the form shows them. */
  const FIELD_NAMES: Record<string, string> = {
    title: "Title",
    "device-type": "Device type",
    brand: "Brand",
    model: "Device",
    "usb-id": "USB ID",
    connection: "Connection",
    version: "PeriHub version",
    os: "System",
    report: "Test report",
    details: "Details",
    software: "Official software it uses",
  };
  /** The list of other devices is taken again while the first step is open, as devices come and go. */
  const REFRESH_MS = 2000;
  const COPIED_MS = 3000;

  let { status, start = null }: Props = $props();
  let step = $state<Step>("pick");
  let unknown = $state<ReportDevice[] | null>(null);
  let pickedId = $state<string | null>(null);
  let version = $state("");
  let system = $state("");
  let names = $state<string[]>([]);
  let probed = $state<Probed | null>(null);
  let readings = $state<Reading[]>([]);
  let reading = $state(false);
  let answers = $state<Record<string, Answer>>({});
  /** The writes of this session, for the end of the report like the other test reports. */
  let writes = $state<WriteEntry[] | null>(null);
  let copied = $state(false);
  let opened = $state(false);
  let error = $state<string | null>(null);
  /** The report, when no clipboard took it: shown to select and copy by hand. */
  let manual = $state<string | null>(null);
  /** What "Record the official software" can do here; null until asked. */
  let recorder = $state<UsbRecorderInfo | null>(null);
  /** The device being recorded, a copy: on Windows its USB devices disconnect for a moment when a recording starts. */
  let recordingDevice = $state<ReportDevice | null>(null);
  /** A recording is running: leaving the step would cancel it. */
  let recorderBusy = $state(false);
  /** The finished recording of the picked device, for its request. */
  let recorded = $state<string | null>(null);
  /** Only the latest reading counts: the user may go back and pick another device. */
  let readId = 0;
  /** The program a user named for a device PeriHub sees no settings channel on, by device: with it, the device can be picked. */
  let sure = $state<Record<string, string>>({});

  const list = $derived(candidates(status, unknown ?? []));
  /** A device that shows only standard interfaces: not picked until the user says its software changes settings. */
  const held = (c: Candidate) => c.request?.kind === "no-channel" && sure[c.id] === undefined;
  const pickable = $derived(list.filter((c) => !held(c)));
  const heldList = $derived(list.filter(held));
  const picked = $derived(list.find((c) => c.id === pickedId) ?? null);
  const items = $derived(probed ? checklist(probed.candidate) : []);
  /** A USB device PeriHub does not know: its request can carry a recording of the official software. Here
   * and not only on the Send a report page, which the sidebar shows only when no known device is there. */
  const unknownDevice = $derived(picked?.target.type === "unknown" && picked.target.device.bus === "USB" ? picked.target.device : null);
  /** Nothing to tick for a device PeriHub does not know: that step is left out, and the recording comes instead. */
  const steps = $derived<Step[]>(
    items.length > 0
      ? ["pick", "read", "preview", "tried", "send"]
      : unknownDevice && recorder
        ? ["pick", "read", "record", "preview", "send"]
        : ["pick", "read", "preview", "send"],
  );
  const form = $derived(
    probed && version
      ? prepareForm(
          formAddress(probed.candidate, probed.live, version, system, unknownDevice ? recorded : null, sure[probed.candidate.id] ?? ""),
          checklistText(items, answers),
          names,
          writes ? writeLogLines(writes, readOnly.on) : [],
        )
      : null,
  );
  const paste = $derived(form ? needsPaste(form) : false);

  async function loadUnknown() {
    try {
      unknown = await api.devicesForReport();
    } catch (e) {
      error = errorText(e);
    }
  }

  onMount(() => {
    loadUnknown();
    api.usbRecordInfo().then((i) => (recorder = i), () => {});
    // Asked for one device that is there: nothing to pick, the first reading starts.
    if (start && list.some((c) => c.id === start)) {
      pickedId = start;
      go("read");
    }
    getVersion().then((v) => (version = version || v));
    api
      .appSettings()
      .then(async (s) => {
        system = s.system;
        version = reportVersion(await getVersion(), s.build);
        names = userNames([s.config_dir, s.log_dir]);
      })
      .catch(() => (system = "unknown system"));
    // Not while the window is minimized, and only while the list is on screen.
    const timer = setInterval(() => step === "pick" && !document.hidden && loadUnknown(), REFRESH_MS);
    return () => clearInterval(timer);
  });

  async function read() {
    const id = ++readId;
    const target = picked;
    if (!target) return;
    reading = true;
    probed = null;
    readings = [];
    const result = await readDevice(target, api, (r) => id === readId && (readings = r));
    if (id !== readId) return;
    readings = result.readings;
    // A device that is gone cannot be reported: stay here until it is back.
    probed = result.readings[0].state === "ok" ? result : null;
    reading = false;
  }

  /** Read again when the report is shown, so the preview holds what is sent. */
  async function loadWrites() {
    try {
      writes = await api.writeLog();
    } catch {
      // The report goes without them.
    }
  }

  function go(next: Step) {
    error = null;
    step = next;
    if (next === "read") read();
    if (next === "preview") loadWrites();
    if (next === "pick") readId++;
  }

  const move = (by: number) => go(steps[steps.indexOf(step) + by]);

  function pick(id: string) {
    if (id !== pickedId) {
      pickedId = id;
      probed = null;
      answers = {};
      recorded = null;
      recordingDevice = null;
      copied = opened = false;
    }
  }

  async function copy() {
    if (!form) return;
    const text = reportText(form);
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

  async function openForm() {
    if (!form) return;
    // Too long for an address: the report goes to the clipboard first, and is pasted into the form.
    if (paste) {
      const text = reportText(form);
      try {
        await copyText(text);
        manual = null;
        copied = true;
        setTimeout(() => (copied = false), COPIED_MS);
      } catch (e) {
        error = errorText(e);
        manual = text;
        return;
      }
    }
    try {
      await api.openTestForm(formUrl(form, !paste));
      error = null;
      opened = true;
    } catch (e) {
      error = errorText(e);
    }
  }

  const fieldName = (name: string) => FIELD_NAMES[name] ?? name;
  const hiddenText = (hidden: { what: string; count: number }[]) =>
    hidden.map((h) => `${h.count} ${h.what}${h.count === 1 ? "" : "s"}`).join(", ");
</script>

{#snippet preview()}
  {#if form}
    <div class="card col">
      <dl>
        {#each form.fields.filter(([name]) => name !== form.textField) as [name, value] (name)}
          <dt>{fieldName(name)}</dt>
          <dd>{value}</dd>
        {/each}
      </dl>
      <b class="small">{fieldName(form.textField)}</b>
      <pre class="report">{reportText(form)}</pre>
    </div>
    {#if form.hidden.length > 0}
      <div class="notice ok">
        <b>{t("settings.wizard.hidden")}</b>{t("settings.wizard.hiddenList", { list: hiddenText(form.hidden) })}
      </div>
    {:else}
      <div class="notice info">{t("settings.wizard.nothingPrivate")}</div>
    {/if}
  {/if}
{/snippet}

<header class="page-head">
  <h1>{t("settings.wizard.title")}</h1>
</header>

<ol class="steps">
  {#each steps as s, i (s)}
    <li class:current={s === step} class:done={steps.indexOf(step) > i}>
      <span class="number">{steps.indexOf(step) > i ? "✓" : i + 1}</span>
      <span class="title">{titles()[s]}</span>
    </li>
  {/each}
</ol>

{#if error}<div class="notice error" role="alert">{error}</div>{/if}
{#if manual}<ManualCopy text={manual} />{/if}

{#if step === "pick"}
  <p class="lead">
    {t("settings.wizard.lead")}
  </p>
  {#if !status.scanned || (unknown === null && list.length === 0)}
    <p class="loading">{t("settings.wizard.looking")}</p>
  {:else if list.length === 0}
    <div class="card col">
      <p>
        {t("settings.wizard.noDevice")}
      </p>
    </div>
  {:else}
    <div class="col list" role="radiogroup" aria-label={t("settings.wizard.devices")}>
      {#each pickable as c (c.id)}
        <button
          type="button"
          class="card row device"
          class:picked={c.id === pickedId}
          role="radio"
          aria-checked={c.id === pickedId}
          onclick={() => pick(c.id)}
        >
          <span class="col tight grow">
            <b>{c.name}</b>
            <span class="muted small">{c.kind === "other" ? t("settings.wizard.kindOther") : c.kind === "mouse" ? t("settings.wizard.kindMouse") : t("settings.wizard.kindKeyboard")}</span>
          </span>
          <Status kind={stateStatus(c.state)} label={stateText(c.state)} chip />
        </button>
      {/each}
    </div>
    {#if heldList.length > 0}
      <div class="col list">
        {#each heldList as c (c.id)}
          <div class="card col device held">
            <b>{c.name}</b>
            <NoChannel onsure={(software) => { sure = { ...sure, [c.id]: software }; pick(c.id); }} />
          </div>
        {/each}
      </div>
    {/if}
  {/if}
  <div class="row nav">
    <button type="button" class="primary" disabled={!picked || !version} onclick={() => move(1)}>{t("settings.wizard.next")}</button>
  </div>
{:else if step === "read"}
  <div class="notice info">
    {t("settings.wizard.readNote", { name: picked?.name ?? t("settings.wizard.theDevice") })}
  </div>
  <div class="card col">
    {#each readings as r (r.label)}
      <div class="row reading">
        <span class="mark" class:ok={r.state === "ok"} class:fail={r.state === "fail"}>
          {r.state === "ok" ? "✓" : r.state === "fail" ? "✗" : r.state === "skip" ? "–" : r.state === "run" ? "…" : ""}
        </span>
        <span class="col tight">
          <span>{r.label}</span>
          {#if r.detail}<span class="small muted">{r.detail}</span>{/if}
        </span>
      </div>
    {/each}
    {#if readings.length === 0}<p class="muted">{t("settings.wizard.starting")}</p>{/if}
  </div>
  {#if !reading && !probed}
    <div class="notice error" role="alert">{t("settings.wizard.cannotReport")}</div>
  {:else if !reading && readings.some((r) => r.state === "fail" || r.state === "skip")}
    <div class="notice warn">
      {t("settings.wizard.partial")}
    </div>
  {/if}
  <div class="row nav">
    <button type="button" onclick={() => move(-1)}>{t("settings.wizard.back")}</button>
    <button type="button" disabled={reading} onclick={read}>{t("settings.wizard.readAgain")}</button>
    <button type="button" class="primary" disabled={reading || !probed} onclick={() => move(1)}>{t("settings.wizard.next")}</button>
  </div>
{:else if step === "record"}
  <div class="notice info">
    {t("settings.wizard.record.a", { name: picked?.name ?? t("settings.wizard.thisDevice") })}<b>{t("settings.wizard.next")}</b>{t("settings.wizard.record.b")}
  </div>
  {#if recordingDevice && recorder}
    <UsbRecorder
      device={recordingDevice}
      info={recorder}
      nextButton={t("settings.wizard.next")}
      nextAction={t("settings.wizard.seeIt")}
      onrecorded={(text) => (recorded = text)}
      onbusy={(b) => (recorderBusy = b)}
      onclose={() => (recordingDevice = null)}
    />
  {:else}
    {#if recorded}<div class="notice ok">{t("settings.wizard.recordingGoes")}</div>{/if}
    <button
      type="button"
      class="self-start"
      disabled={!unknownDevice}
      onclick={() => unknownDevice && (recordingDevice = $state.snapshot(unknownDevice))}
    >
      {recorded ? t("settings.usb.again") : t("settings.usb.title")}
    </button>
  {/if}
  <div class="row nav">
    <!-- Only while a recording runs: once it is done (or not started), the recorder may close with the step. -->
    <button type="button" disabled={recorderBusy} onclick={() => move(-1)}>{t("settings.wizard.back")}</button>
    <button type="button" class="primary" disabled={recorderBusy} onclick={() => move(1)}>{t("settings.wizard.next")}</button>
  </div>
{:else if step === "preview"}
  <div class="notice info">
    {t("settings.wizard.previewNote")}
  </div>
  {@render preview()}
  <div class="row nav">
    <button type="button" onclick={() => move(-1)}>{t("settings.wizard.back")}</button>
    <button type="button" class="primary" onclick={() => move(1)}>{t("settings.wizard.next")}</button>
  </div>
{:else if step === "tried"}
  <div class="notice info">
    {t("settings.wizard.triedNote", { name: probed?.candidate.name ?? "" })}
  </div>
  <div class="card col">
    {#each items as item (item.id)}
      <label class="row check">
        <select bind:value={answers[item.id]} aria-label={checkText(item.label)}>
          <option value="">{t("settings.wizard.notTried")}</option>
          <option value="worked">{t("settings.wizard.worked")}</option>
          <option value="failed">{t("settings.wizard.failed")}</option>
        </select>
        <span>{checkText(item.label)}</span>
      </label>
    {/each}
  </div>
  <div class="row nav">
    <button type="button" onclick={() => move(-1)}>{t("settings.wizard.back")}</button>
    <button type="button" class="primary" onclick={() => move(1)}>{t("settings.wizard.next")}</button>
  </div>
{:else if step === "send"}
  {#if paste}
    <div class="notice warn">
      <b>{t("settings.wizard.long.a")}</b>{t("settings.wizard.long.b", { field: form ? fieldName(form.textField) : t("settings.wizard.theReport") })}
    </div>
  {:else}
    <div class="notice info">
      {t("settings.wizard.opens")}
    </div>
  {/if}
  {@render preview()}
  <div class="row wrap nav">
    <button type="button" onclick={() => move(-1)}>{t("settings.wizard.back")}</button>
    <button type="button" disabled={!form} onclick={copy}>{copied ? t("settings.testReport.copied") : t("settings.report.copy")}</button>
    <button type="button" class="primary" disabled={!form} onclick={openForm}>
      {paste ? t("settings.wizard.copyOpen") : t("settings.wizard.openForm")}
    </button>
  </div>
  {#if opened}
    <div class="notice ok">
      {paste ? t("settings.wizard.openedPaste") : t("settings.wizard.opened")}
    </div>
  {/if}
{/if}

<style>
  .steps {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    list-style: none;
    margin: 14px 0 18px;
    padding: 0;
    color: var(--faint);
    font-size: 13px;
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .number {
    display: inline-grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 1px solid var(--line-strong);
    font-size: 12px;
    font-weight: 600;
  }

  .steps .current {
    color: var(--text);
    font-weight: 600;
  }

  .steps .current .number {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }

  .steps .done .number {
    color: var(--ok);
    border-color: var(--ok);
  }

  .notice {
    margin-bottom: 14px;
  }

  .list {
    gap: 10px;
    margin-bottom: 14px;
  }

  .device {
    gap: 12px;
    text-align: left;
    width: 100%;
  }

  .device.picked {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .tight {
    gap: 1px;
  }

  .nav {
    margin-top: 16px;
    gap: 10px;
  }

  .reading {
    gap: 12px;
    align-items: flex-start;
  }

  .mark {
    width: 16px;
    text-align: center;
    color: var(--muted);
  }

  .mark.ok {
    color: var(--ok);
  }

  .mark.fail {
    color: var(--bad);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0;
    font-size: 14px;
  }

  dt {
    color: var(--muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  .report {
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

  .check {
    gap: 12px;
  }

  .check select {
    flex: none;
    width: 140px;
  }

  .self-start {
    align-self: flex-start;
  }
</style>
