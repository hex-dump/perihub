<script lang="ts">
  // A guided test report: pick the device, read it (only reads), answer a question for each value PeriHub read,
  // optionally let PeriHub try one small save and check it (the only part that writes, after the tester presses its
  // button), review the report, and send it through the authenticated GitHub integration.
  import { onDestroy, onMount } from "svelte";
  import { getVersion } from "@tauri-apps/api/app";
  import { api, errorText, type DeviceStatus, type ReportDevice, type UsbRecorderInfo, type WriteEntry } from "../lib/api";
  import { inEnglish, t } from "../lib/i18n/index.svelte";
  import UsbRecorder from "../components/UsbRecorder.svelte";
  import ManualCopy from "../components/ManualCopy.svelte";
  import NoChannel from "../components/NoChannel.svelte";
  import GithubSend from "../components/GithubSend.svelte";
  import TryTestBuildModal from "../components/TryTestBuildModal.svelte";
  import { copyText } from "../lib/clipboard";
  import { userNames } from "../lib/redact";
  import { machineReportBlock } from "../lib/machineReport";
  import { reportVersion } from "../lib/testReport";
  import { isGenericDeviceName } from "../lib/genericDeviceName";
  import { stateStatus } from "../lib/status";
  import Status from "../components/Status.svelte";
  import { readOnly, writeLogLines } from "../lib/readOnly.svelte";
  import {
    answerMap, answersText, candidates, deviceMeta, formAddress, issueDraft, prepareForm, questions, readDevice,
    reportMeta, stateText, type Answer, type Candidate, type Probed, type Reading,
  } from "../lib/reportWizard";
  import {
    changeText, initialChecks, protectionText, runSaveTest, saveTestPlan, valueText, type SaveTestOptions,
    type SaveTestResult, type StepId, type TestControl, type TestStep, type Waiting,
  } from "../lib/saveTest";
  import { deviceKey, earlierAnswers, lastReport, rememberReport, type MissingStep } from "../lib/testHistory";

  interface Props {
    status: DeviceStatus;
    /** A device of the list to start with, as the prompt for an unconfirmed device asks: it is read at once. */
    start?: string | null;
    /** What the prompt asks for: the wizard goes to that step once the device is read. */
    startAt?: MissingStep | null;
  }

  type Step = "pick" | "read" | "record" | "questions" | "save" | "review";
  type PhaseId = "pick" | "collect" | "review";

  const phases = (): { id: PhaseId; label: string }[] => [
    { id: "pick", label: t("settings.wizard.phase.pick") },
    { id: "collect", label: t("settings.wizard.phase.collect") },
    { id: "review", label: t("settings.wizard.phase.review") },
  ];
  const stepTitles = (): Record<StepId, string> => ({
    write: t("settings.wizard.save.step.write"),
    replug: t("settings.wizard.save.step.replug"),
    restore: t("settings.wizard.save.step.restore"),
    undo: t("settings.wizard.save.step.undo"),
  });

  const ANSWERS: Exclude<Answer, "skipped">[] = ["yes", "no", "unsure"];
  /** The list of other devices is taken again while the first step is open, as devices come and go. */
  const REFRESH_MS = 2000;
  const COPIED_MS = 3000;

  let { status, start = null, startAt = null }: Props = $props();
  let step = $state<Step>("pick");
  let unknown = $state<ReportDevice[] | null>(null);
  function navigateChoice(event: KeyboardEvent, index: number) {
    const count = pickable.length;
    const target = { ArrowRight: index + 1, ArrowDown: index + 1, ArrowLeft: index - 1,
      ArrowUp: index - 1, Home: 0, End: count - 1 }[event.key];
    if (target === undefined) return;
    event.preventDefault();
    const next = (target + count) % count;
    pick(pickable[next].id);
    (event.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLButtonElement>("button.device")[next]?.focus();
  }

  let pickedId = $state<string | null>(null);
  let version = $state("");
  /** The version alone and the test build, for the block. */
  let appVersion = $state("");
  let build = $state<string | null>(null);
  let system = $state("");
  let names = $state<string[]>([]);
  let probed = $state<Probed | null>(null);
  let readings = $state<Reading[]>([]);
  let reading = $state(false);
  let answers = $state<Record<string, Answer>>({});
  /** Some answers came from the last report of this device, for the same values. */
  let prefilled = $state(false);
  /** The writes of this session, for the end of the report like the other test reports. */
  let writes = $state<WriteEntry[] | null>(null);
  let copied = $state(false);
  let savedPath = $state<string | null>(null);
  let showTestBuilds = $state(false);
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
  /** The save test: what the tester chose, its steps while it runs, and how it went. */
  let saveOptions = $state<SaveTestOptions>({ replug: true, undo: true });
  let saveSteps = $state<TestStep[]>([]);
  let waiting = $state<Waiting>(null);
  let saveResult = $state<SaveTestResult | null>(null);
  /** Programs that drive the same device, found when the save test was about to start: it did not. */
  let otherPrograms = $state<string[]>([]);
  let testing = $state(false);
  /** A question of the save test about what the lights show, waiting for the tester. */
  let asking = $state<{ question: "colour" | "back"; resolve: (a: Answer) => void } | null>(null);
  let control: TestControl | null = null;
  /** Only the latest reading counts: the user may go back and pick another device. */
  let readId = 0;
  /** The program a user named for a device PeriHub sees no settings channel on, by device: with it, the device can be picked. */
  let sure = $state<Record<string, string>>({});
  /** Retail brand/model and official software typed for unknown devices with generic USB names. */
  let exactModels = $state<Record<string, string>>({});
  let officialSoftware = $state<Record<string, string>>({});
  const effectiveModel = (id: string) => (exactModels[id] ?? "").trim();
  const effectiveSoftware = (id: string) => (officialSoftware[id] ?? sure[id] ?? "").trim();

  const list = $derived(candidates(status, unknown ?? []));
  /** A device that shows only standard interfaces: not picked until the user says its software changes settings. */
  const held = (c: Candidate) => c.request?.kind === "no-channel" && sure[c.id] === undefined;
  const pickable = $derived(list.filter((c) => !held(c)));
  const heldList = $derived(list.filter(held));
  const picked = $derived(list.find((c) => c.id === pickedId) ?? null);
  const qs = $derived(probed ? questions(probed) : []);
  const planned = $derived(probed ? saveTestPlan(probed) : null);
  const plan = $derived(planned && "plan" in planned ? planned.plan : null);
  /** Why a device PeriHub tests has no save test: said on screen and in the report. */
  const noTest = $derived(
    planned && "none" in planned && probed && !["unknown", "receiver"].includes(probed.candidate.target.type) ? planned.none : null,
  );
  const deviceName = $derived(probed?.candidate.name ?? picked?.name ?? t("settings.wizard.theDevice"));
  /** A USB device PeriHub does not know: its request can carry a recording of the official software. Here
   * and not only on the Send a report page, which Devices shows only when no known device is there. */
  const unknownDevice = $derived(picked?.target.type === "unknown" && picked.target.device.bus === "USB" ? picked.target.device : null);
  const hasRecord = $derived(Boolean(unknownDevice && recorder));
  const hasQuestions = $derived(qs.length > 0);
  const hasSave = $derived(Boolean(plan));
  const phaseIndex = $derived(step === "pick" ? 0 : step === "review" ? 2 : 1);
  const checks = $derived(saveResult?.checks ?? initialChecks(plan));
  const extra = $derived(
    [
      answersText(qs, answers),
      saveResult?.lines.join("\n") ?? "",
      noTest ? "Save test: not offered (" + inEnglish(() => t(noTest)) + ")" : "",
    ]
      .filter(Boolean)
      .join("\n\n"),
  );
  /** The block of a test report. A request has its own in its details (testReport.ts, requestBlock), with what the app
   * checked before offering it: prepareForm takes that one out and puts it last. */
  const block = $derived(
    probed && appVersion && probed.candidate.target.type !== "unknown"
      ? machineReportBlock(reportMeta(probed.candidate, { version: appVersion, build, system }, answerMap(qs, answers), checks, plan?.family))
      : "",
  );
  const form = $derived(
    probed && version
      ? prepareForm(
          formAddress(
            probed.candidate,
            probed.live,
            version,
            system,
            unknownDevice ? recorded : null,
            effectiveSoftware(probed.candidate.id),
            effectiveModel(probed.candidate.id),
          ),
          extra,
          names,
          writes && probed.candidate.target.type !== "unknown" ? writeLogLines(writes, readOnly.on) : [],
          block,
        )
      : null,
  );
  const unanswered = $derived(qs.filter((q) => !answers[q.id] || answers[q.id] === "skipped").length);
  const answeredCount = $derived(qs.length - unanswered);
  const askGeneric = $derived(probed?.candidate.target.type === "unknown" && isGenericDeviceName(probed.candidate.name));
  const needsModel = $derived(askGeneric && probed && isGenericDeviceName(effectiveModel(probed.candidate.id)));
  /** What "Send to GitHub", clipboard copy and file save all use: derived from the same complete redacted `form`. */
  const draft = $derived(form ? issueDraft(form) : null);
  const formField = (name: string) => form?.fields.find(([k]) => k === name)?.[1] ?? null;
  const summaryModel = $derived(formField("model") ?? ((probed && effectiveModel(probed.candidate.id)) || deviceName));
  const summaryUsb = $derived(formField("usb-id") ?? (probed ? deviceMeta(probed.candidate).usb : null));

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
    getVersion().then((v) => {
      version = version || v;
      appVersion = appVersion || v;
    });
    api
      .appSettings()
      .then(async (s) => {
        system = s.system;
        appVersion = await getVersion();
        build = s.build;
        version = reportVersion(appVersion, s.build);
        names = userNames([s.config_dir, s.log_dir]);
      })
      .catch(() => (system = "unknown system"));
    // Not while the window is minimized, and only while the list is on screen.
    const timer = setInterval(() => step === "pick" && !document.hidden && loadUnknown(), REFRESH_MS);
    return () => clearInterval(timer);
  });

  // Leaving the wizard in the middle of the save test: what is left is skipped, and the old value still goes back.
  onDestroy(() => {
    if (control) control.cancelled = true;
    asking?.resolve("unsure");
  });

  /** The step the prompt asked for, once the device is read. */
  function startStep(): Step | null {
    if (!startAt || startAt === "all") return null;
    if (startAt === "questions") return hasQuestions ? "questions" : null;
    if (!hasSave) return null;
    saveOptions = { replug: startAt !== "undo", undo: startAt !== "replug" };
    return "save";
  }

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
    if (!probed) return;
    // The answers given last time from this computer, where PeriHub reads the same values again.
    const texts = Object.fromEntries(questions(probed).map((q) => [q.id, inEnglish(q.text)]));
    const earlier = earlierAnswers(lastReport(deviceKey(probed.candidate)), texts);
    answers = { ...earlier, ...answers };
    prefilled = Object.keys(earlier).length > 0;
    const next = startStep();
    startAt = null;
    if (next) go(next);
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
    const prev = step;
    error = null;
    step = next;
    if (next === "read" && (prev === "pick" || !probed)) read();
    if (next === "review") loadWrites();
    if (next === "pick") readId++;
  }

  function finishSub() {
    go(needsModel ? "read" : "review");
  }

  function pick(id: string) {
    if (id !== pickedId) {
      pickedId = id;
      probed = null;
      answers = {};
      prefilled = false;
      recorded = null;
      recordingDevice = null;
      saveSteps = [];
      saveResult = null;
      otherPrograms = [];
      copied = false;
      savedPath = null;
      manual = null;
    }
  }

  /** A second click on the chosen answer takes it back. */
  function setAnswer(id: string, a: Answer) {
    answers = { ...answers, [id]: answers[id] === a ? "skipped" : a };
  }

  const answerLabel = (a: Answer) =>
    a === "yes" ? t("settings.wizard.yes") : a === "no" ? t("settings.wizard.no") : t("settings.wizard.unsure");

  async function startTest() {
    if (!plan || readOnly.on || testing) return;
    const ctl: TestControl = {
      skip: false,
      cancelled: false,
      progress: (s, w) => {
        saveSteps = s;
        waiting = w;
      },
      ask: (question) => new Promise<Answer>((resolve) => (asking = { question, resolve })),
    };
    control = ctl;
    testing = true;
    error = null;
    try {
      // The core refuses the lighting while iCUE or the like runs: said before the test, not as a failed one (issue #501).
      otherPrograms = plan.family === "corsair" ? await api.corsairOtherPrograms().catch(() => []) : [];
      if (otherPrograms.length > 0) return;
      saveResult = null;
      saveResult = await runSaveTest(plan, api, { ...saveOptions }, ctl);
    } catch (e) {
      error = errorText(e);
    } finally {
      testing = false;
      control = null;
      asking = null;
      waiting = null;
    }
  }

  function answerTest(a: Answer) {
    const q = asking;
    asking = null;
    q?.resolve(a);
  }

  function skipCheck() {
    if (control) control.skip = true;
  }

  /** What this computer sent, so that the prompt for the device asks only for what is still missing. */
  function remember() {
    if (!probed || probed.candidate.target.type === "unknown") return;
    rememberReport(deviceKey(probed.candidate), {
      answers: answerMap(qs, answers),
      checks,
      texts: Object.fromEntries(qs.map((q) => [q.id, inEnglish(q.text)])),
    });
  }

  async function copy() {
    if (!draft) return;
    const text = draft.body;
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

  async function saveFile() {
    if (!draft) return;
    const slug = (probed ? deviceKey(probed.candidate) : "device").replace(/[^a-zA-Z0-9_-]+/g, "-");
    try {
      const path = await api.saveReportFile(draft.body, "perihub-report-" + slug);
      error = null;
      if (path) savedPath = path;
    } catch (e) {
      error = errorText(e);
    }
  }

  const hiddenText = (hidden: { what: string; count: number }[]) =>
    hidden.map((h) => `${h.count} ${h.what}${h.count === 1 ? "" : "s"}`).join(", ");
  const mark = (state: string) => (state === "ok" ? "✓" : state === "fail" ? "✗" : state === "skip" ? "–" : state === "run" ? "…" : "");
  const testFailed = $derived(!!saveResult && Object.values(saveResult.checks).includes("failed"));
</script>


{#snippet genericPrompt()}
  {#if probed && askGeneric}
    <div class="card col generic-fields">
      <span class="small muted">{t("settings.report.genericHint")}</span>
      <div class="row wrap generic-inputs">
        <label class="col grow">
          <span class="small">{t("settings.report.exactModel")}</span>
          <input
            type="text"
            maxlength="80"
            required
            bind:value={exactModels[probed.candidate.id]}
            placeholder={t("settings.report.exactModelPlaceholder")}
          />
        </label>
        {#if !sure[probed.candidate.id]}
          <label class="col grow">
            <span class="small">{t("settings.report.officialSoftware")}</span>
            <input
              type="text"
              maxlength="80"
              bind:value={officialSoftware[probed.candidate.id]}
              placeholder={t("settings.report.officialSoftwarePlaceholder")}
            />
          </label>
        {/if}
      </div>
    </div>
  {/if}
{/snippet}

<header class="page-head">
  <h1>{t("settings.wizard.title")}</h1>
</header>

<ol class="steps">
  {#each phases() as p, i (p.id)}
    <li
      class={{ current: phaseIndex === i, done: phaseIndex > i }}
      aria-current={phaseIndex === i ? "step" : undefined}
    >
      <span class="step-node">
        <span class="number">{phaseIndex > i ? "✓" : i + 1}</span>
        <span class="title">{p.label}</span>
      </span>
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
      {#each pickable as c, index (c.id)}
        <button
          type="button"
          class={["card row device", { picked: c.id === pickedId }]}
          role="radio"
          tabindex={c.id === (picked?.id ?? pickable[0]?.id) ? 0 : -1}
          onkeydown={(event) => navigateChoice(event, index)}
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
  <div class="row nav wrap">
    <button type="button" class="primary" disabled={!picked || !version} onclick={() => go("read")}>{t("settings.wizard.next")}</button>
    <button type="button" onclick={() => (showTestBuilds = true)}>{t("settings.testBuilds.button")}</button>
  </div>
{:else if step === "read"}
  <div class="notice info">
    {t("settings.wizard.readNote", { name: picked?.name ?? t("settings.wizard.theDevice") })}
  </div>
  <div class="card col">
    {#each readings as r (r.label)}
      <div class="row reading">
        <span class={["mark", { ok: r.state === "ok", fail: r.state === "fail" }]}>
          {mark(r.state)}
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
  {#if !reading && probed}
    {@render genericPrompt()}
    {#if noTest}<p class="muted small">{t("settings.wizard.save.none", { name: deviceName, why: t(noTest) })}</p>{/if}
    {#if hasRecord || hasQuestions || hasSave}
      <section class="card col optional-list" aria-label={t("settings.wizard.optional")}>
        <span class="small muted">{t("settings.wizard.optional")}</span>
        {#if hasRecord}
          <button type="button" class="row optional-item" onclick={() => go("record")}>
            <span class="col tight grow">
              <b>{t("settings.wizard.step.record")}</b>
              {#if recorded}<span class="small muted">{t("settings.wizard.recordingGoes")}</span>{/if}
            </span>
            {#if recorded}<span class="mark ok" aria-hidden="true">✓</span>{/if}
          </button>
        {/if}
        {#if hasQuestions}
          <button type="button" class="row optional-item" onclick={() => go("questions")}>
            <span class="col tight grow">
              <b>{t("settings.wizard.step.questions")}</b>
              {#if prefilled}<span class="small muted">{t("settings.wizard.answersGiven")}</span>{/if}
            </span>
            {#if answeredCount}<span class="small muted">{t("settings.wizard.answered")} {answeredCount}/{qs.length}</span>{/if}
          </button>
        {/if}
        {#if hasSave}
          <button type="button" class="row optional-item" onclick={() => go("save")}>
            <span class="col tight grow">
              <b>{t("settings.wizard.step.save")}</b>
              {#if saveResult}
                <span class="small muted">
                  {saveResult.waitsForCable
                    ? t("settings.wizard.save.waitsForCable", { name: deviceName })
                    : testFailed
                      ? t("settings.wizard.save.doneProblem")
                      : t("settings.wizard.save.done", { name: deviceName })}
                </span>
              {/if}
            </span>
            {#if saveResult}
              <span class={["mark", { ok: !testFailed && !saveResult.waitsForCable }]} aria-hidden="true">
                {testFailed || saveResult.waitsForCable ? "!" : "✓"}
              </span>
            {/if}
          </button>
        {/if}
      </section>
    {/if}
  {/if}
  <div class="row nav">
    <button type="button" onclick={() => go("pick")}>{t("settings.wizard.back")}</button>
    <button type="button" disabled={reading} onclick={read}>{t("settings.wizard.readAgain")}</button>
    <button type="button" class="primary" disabled={reading || !probed || needsModel} onclick={() => go("review")}>{t("settings.wizard.next")}</button>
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
      onbusy={(b) => {
        recorderBusy = b;
        if (b) recorded = null;
      }}
      onclose={() => {
        recordingDevice = null;
        recorderBusy = false;
      }}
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
    <button type="button" disabled={recorderBusy} onclick={() => go("read")}>{t("settings.wizard.back")}</button>
    <button type="button" class="primary" disabled={recorderBusy} onclick={finishSub}>{t("settings.wizard.next")}</button>
  </div>
{:else if step === "questions"}
  <div class="row sub-head">
    <h2>{t("settings.wizard.step.questions")}</h2>
    <span class="small muted" aria-live="polite">{t("settings.wizard.answered")} {answeredCount}/{qs.length}</span>
  </div>
  <p class="small muted sub-note">
    {t("settings.wizard.questionsNote", { name: deviceName })}
  </p>
  {#if prefilled}<div class="notice ok">{t("settings.wizard.answersGiven")}</div>{/if}
  <div class="card col questions-card">
    {#each qs as q (q.id)}
      <div class="row question" role="group" aria-label={q.text()}>
        <span class="question-text grow">{q.text()}</span>
        <div class="row answers">
          {#each ANSWERS as a (a)}
            <button type="button" class={["tiny", { primary: answers[q.id] === a }]} aria-pressed={answers[q.id] === a} onclick={() => setAnswer(q.id, a)}>
              {answerLabel(a)}
            </button>
          {/each}
        </div>
      </div>
    {/each}
  </div>
  <div class="row nav">
    <button type="button" onclick={() => go("read")}>{t("settings.wizard.back")}</button>
    <button type="button" class="primary" onclick={finishSub}>
      {answeredCount ? t("settings.wizard.next") : t("settings.wizard.skipQuestions")}
    </button>
  </div>
{:else if step === "save" && plan}
  {#snippet quitOthers()}
    {#if otherPrograms.length > 0}
      <div class="notice warn" role="alert">{t("settings.wizard.save.otherPrograms", { programs: otherPrograms.join(", ") })}</div>
    {/if}
  {/snippet}
  {#if saveSteps.length === 0 && !saveResult}
    <p class="lead">{t("settings.wizard.save.lead", { name: deviceName })}</p>
    <div class="card col">
      <p class="change">
        {plan.visual
          ? t("settings.wizard.save.changeColour", { colour: valueText(plan, plan.to), name: deviceName })
          : t("settings.wizard.save.change", { what: changeText(plan), from: valueText(plan, plan.from), to: valueText(plan, plan.to) })}
      </p>
    </div>
    <section class="card col safe" aria-label={t("settings.wizard.save.safeTitle", { name: deviceName })}>
      <h2>{t("settings.wizard.save.safeTitle", { name: deviceName })}</h2>
      <p class="muted small">{t("settings.wizard.save.safeLead")}</p>
      <ul>
        {#each plan.protections as p (p)}
          <li>{protectionText(p)}</li>
        {/each}
      </ul>
    </section>
    {#if plan.persists || plan.undo}
      <div class="card col options">
        {#if plan.persists}
          <label class="row check">
            <input type="checkbox" bind:checked={saveOptions.replug} />
            <span>{plan.persists === "app" ? t("settings.wizard.save.optReplugApp") : t("settings.wizard.save.optReplug")}</span>
          </label>
        {/if}
        {#if plan.undo}
          <label class="row check">
            <input type="checkbox" bind:checked={saveOptions.undo} />
            <span>{t("settings.wizard.save.optUndo")}</span>
          </label>
        {/if}
      </div>
    {/if}
    {#if readOnly.on}
      <div class="notice warn" role="alert">{t("settings.wizard.save.readOnlyMode")}</div>
    {/if}
    {@render quitOthers()}
    <div class="row nav">
      <button type="button" onclick={() => go("read")}>{t("settings.wizard.back")}</button>
      <button type="button" onclick={finishSub}>{t("settings.wizard.save.skip")}</button>
      <button type="button" class="primary" disabled={readOnly.on} onclick={startTest}>{t("settings.wizard.save.start")}</button>
    </div>
  {:else}
    {#if testing}<div class="notice info">{t("settings.wizard.save.running")}</div>{/if}
    <div class="card col">
      {#each saveSteps as s (s.id)}
        <div class="row reading">
          <span class={["mark", { ok: s.state === "ok", fail: s.state === "fail" }]}>{mark(s.state)}</span>
          <span class="col tight">
            <span>{stepTitles()[s.id]}</span>
            {#if s.detail}<span class="small muted">{s.detail}</span>{/if}
          </span>
        </div>
      {/each}
    </div>
    {#if waiting?.kind === "unplug" || waiting?.kind === "plug"}
      <div class="notice warn row wait" role="status">
        <span class="grow">{waiting.kind === "unplug" ? t("settings.wizard.save.unplug", { name: deviceName }) : waiting.cable ? t("settings.wizard.save.plugCable", { name: deviceName }) : t("settings.wizard.save.plug")}</span>
        <button type="button" class="tiny" onclick={skipCheck}>{t("settings.wizard.save.skipCheck")}</button>
      </div>
    {:else if waiting?.kind === "undo"}
      <div class="notice info" role="status">{t("settings.wizard.save.waitUndo", { seconds: waiting.seconds })}</div>
    {/if}
    {#if asking}
      <div class="notice warn col" role="group" aria-label={t("settings.wizard.step.save")}>
        <span>
          {asking.question === "colour"
            ? t("settings.wizard.save.askColour", { name: deviceName, colour: valueText(plan, plan.to) })
            : t("settings.wizard.save.askBack", { name: deviceName })}
        </span>
        <div class="row answers">
          {#each ANSWERS as a (a)}
            <button type="button" class="tiny" onclick={() => answerTest(a)}>{answerLabel(a)}</button>
          {/each}
        </div>
      </div>
    {/if}
    {#if saveResult}
      <div class={["notice", testFailed || saveResult.waitsForCable ? "warn" : "ok"]} role="status">
        {saveResult.waitsForCable
          ? t("settings.wizard.save.waitsForCable", { name: deviceName })
          : testFailed
            ? t("settings.wizard.save.doneProblem")
            : t("settings.wizard.save.done", { name: deviceName })}
      </div>
    {/if}
    {@render quitOthers()}
    <div class="row nav">
      <button type="button" disabled={testing} onclick={() => go("read")}>{t("settings.wizard.back")}</button>
      {#if saveResult}
        <button type="button" disabled={testing || readOnly.on} onclick={startTest}>{t("settings.wizard.save.again")}</button>
      {/if}
      <button type="button" class="primary" disabled={testing} onclick={finishSub}>{t("settings.wizard.next")}</button>
    </div>
  {/if}
{:else if step === "review"}
  <p class="small muted review-hint">{t("settings.wizard.reviewHint")}</p>
  {#if form}
    <div class="card col summary">
      <div class="row wrap summary-meta">
        <span class="col tight grow">
          <span class="small muted">{t("settings.wizard.phase.pick")}</span>
          <b>{summaryModel}</b>
        </span>
        {#if summaryUsb}
          <span class="col tight">
            <span class="small muted">USB ID</span>
            <code>{summaryUsb}</code>
          </span>
        {/if}
      </div>
      {#if form.hidden.length > 0}
        <div class="notice ok compact-notice">
          <b>{t("settings.wizard.hidden")}</b>{t("settings.wizard.hiddenList", { list: hiddenText(form.hidden) })}
        </div>
      {:else}
        <div class="notice info compact-notice">{t("settings.wizard.nothingPrivate")}</div>
      {/if}
    </div>
  {/if}
  <GithubSend {draft} deviceKey={probed ? deviceKey(probed.candidate) : undefined} onsent={remember} />
  {#if savedPath}
    <div class="notice ok" role="status">{t("settings.report.savedTo", { path: savedPath })}</div>
  {/if}
  <div class="row wrap nav">
    <button type="button" onclick={() => go("read")}>{t("settings.wizard.back")}</button>
    <button type="button" disabled={!draft} onclick={copy}>{copied ? t("settings.testReport.copied") : t("settings.report.copy")}</button>
    <button type="button" disabled={!draft} onclick={saveFile}>{t("settings.report.saveFile")}</button>
  </div>
{/if}

{#if showTestBuilds}
  <TryTestBuildModal {status} unknown={unknown ?? []} onclose={() => (showTestBuilds = false)} />
{/if}

<style>
  .card { max-width: 860px; }

  .steps {
    display: flex;
    flex-wrap: nowrap;
    align-items: center;
    gap: 10px;
    list-style: none;
    margin: 0 0 18px;
    padding: 0;
    color: var(--faint);
    font-size: 13px;
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .steps li:not(:last-child) {
    flex: 1;
  }

  .steps li:not(:last-child)::after {
    content: "";
    flex: 1;
    min-width: 12px;
    height: 1px;
    background: var(--line);
  }

  .steps li.done:not(:last-child)::after {
    background: var(--ok);
  }

  .step-node {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .number {
    display: inline-grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    border: 1px solid var(--line-strong);
    font-size: 11px;
    font-weight: 600;
    flex: none;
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

  .steps .done {
    color: var(--muted);
  }

  .steps .done .number {
    color: var(--ok);
    border-color: var(--ok);
    background: var(--ok-soft);
  }

  .notice {
    margin-bottom: 14px;
  }

  .list {
    gap: 10px;
    margin-bottom: 14px;
  }

  .device {
    padding: 10px 16px;
    gap: 12px;
    text-align: left;
    width: 100%;
  }

  .device[role="radio"] {
    padding: 11px 16px;
  }

  .device .grow, .summary-meta .grow {
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .device[role="radio"]::before {
    content: "";
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: 2px solid var(--muted);
  }

  .device[aria-checked="true"]::before {
    border-color: var(--accent);
    background: var(--accent);
    box-shadow: inset 0 0 0 3px var(--panel);
  }

  .generic-fields {
    gap: 8px;
    margin-top: 14px;
  }

  .generic-inputs {
    gap: 10px;
  }

  .generic-inputs label {
    gap: 4px;
    min-width: 180px;
  }

  .optional-list {
    gap: 8px;
    margin-top: 14px;
    padding: 14px 16px;
  }

  .optional-item {
    width: 100%;
    text-align: left;
    padding: 10px 12px;
    background: var(--panel-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    gap: 12px;
  }

  .optional-item::after {
    content: "";
    width: 7px;
    height: 7px;
    flex: none;
    margin-right: 3px;
    border-top: 1.5px solid var(--muted);
    border-right: 1.5px solid var(--muted);
    transform: rotate(45deg);
  }

  .optional-item:hover:not(:disabled) {
    border-color: var(--line-hover);
    background: var(--panel-3);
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
    flex-wrap: wrap;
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

  .sub-head {
    justify-content: space-between;
    margin-bottom: 6px;
  }

  .sub-note {
    margin-bottom: 12px;
  }

  .questions-card {
    gap: 0;
    padding: 8px 16px;
  }

  .check {
    gap: 10px;
    align-items: flex-start;
  }

  .question {
    gap: 12px;
    padding: 8px 0;
    border-bottom: 1px solid var(--line);
    align-items: center;
    justify-content: space-between;
  }

  .question:last-child {
    border-bottom: 0;
  }

  .question-text {
    font-size: 13.5px;
    min-width: 0;
  }

  .answers {
    gap: 6px;
    flex: none;
  }

  .answers button.tiny {
    padding: 4px 10px;
    font-size: 12.5px;
    white-space: nowrap;
  }

  @media (max-width: 800px) {
    .question { flex-wrap: wrap; }
    .steps { gap: 5px; }
    .steps li:not(:last-child)::after { display: none; }
  }

  .review-hint {
    margin-bottom: 12px;
  }

  .summary {
    gap: 10px;
    padding: 14px 16px;
    margin-bottom: 14px;
  }

  .summary-meta {
    gap: 12px 24px;
    align-items: flex-start;
  }

  .compact-notice {
    margin-bottom: 0;
    padding: 8px 12px;
    font-size: 13px;
  }

  .safe h2 {
    margin: 0;
    font-size: 15px;
  }

  .safe p {
    margin: 0;
  }

  .safe ul {
    margin: 0;
    padding-left: 20px;
    display: grid;
    gap: 6px;
    font-size: 14px;
  }

  .change {
    margin: 0;
  }

  .options {
    gap: 8px;
    margin-top: 14px;
  }

  .wait {
    gap: 12px;
    align-items: center;
  }

  .self-start {
    align-self: flex-start;
  }
</style>
