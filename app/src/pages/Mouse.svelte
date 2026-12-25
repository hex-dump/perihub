<script lang="ts">
  import ActionBar from "../components/ActionBar.svelte";
  import { onDestroy } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import {
    api,
    errorText,
    needsReadback,
    type Battery,
    type MouseInfo,
    type MouseState,
    type ProfileSettings,
    type ReceiverReport,
    type UnopenedMouse,
  } from "../lib/api";
  import { reportRateLabel } from "../lib/keys";
  import Status from "../components/Status.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";
  import { mouseRestoreMessage } from "../lib/backups";
  import TestReport from "../components/TestReport.svelte";
  import DeviceTestReport from "../components/DeviceTestReport.svelte";
  import UnifyingPermission from "../components/UnifyingPermission.svelte";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import { receiverName, receiverTest, unopenedTest } from "../lib/testReport";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import KeepChangesDialog from "../components/KeepChangesDialog.svelte";
  import { readOnly } from "../lib/readOnly.svelte";
  import {
    logitechMouseKey,
    MAX_PROFILE_NAME_LENGTH,
    profileName,
    setProfileName,
  } from "../lib/profileNames.svelte";
  import MousePerformance from "./MousePerformance.svelte";
  import MouseButtons from "./MouseButtons.svelte";
  import MouseLighting from "./MouseLighting.svelte";

  interface Props {
    info: MouseInfo | null;
    error: string | null;
    /** A wireless mouse that is turned off or asleep behind its receiver. */
    asleep: string | null;
    /** Connected Logitech receivers, with the paired devices PeriHub does not support yet. */
    receivers?: ReceiverReport[];
    /** Connected mice PeriHub recognized and could not open. */
    unopened?: UnopenedMouse[];
    initialTab?: string;
  }

  let { info, error: connectError, asleep, receivers = [], unopened = [], initialTab: _initialTab }: Props = $props();
  /** Paired devices PeriHub can only describe: their notice replaces the connection error. */
  const unsupported = $derived(receivers.some((r) => r.unsupported.length > 0));
  /** The mouse behind this receiver has a report of its own, which says more than the receiver's. */
  const failedBehind = (r: ReceiverReport) => unopened.some((m) => m.link?.receiver_id === r.product_id);

  const MESSAGE_MS = 4000;

  let mouse = $state<MouseState | null>(null);
  let selected = $state(1);
  let draft = $state<ProfileSettings | null>(null);
  /** The unsaved changes of the profiles not shown now, by number: they are there again when the profile is chosen. */
  let drafts = $state<Record<number, ProfileSettings>>({});
  const deviceKey = $derived(info ? logitechMouseKey(info.product_id) : "");
  const activeProfileData = $derived.by(() => {
    const m = mouse;
    return m ? (m.profiles.find((p) => p.number === m.active_profile) ?? null) : null;
  });
  const activePollingText = $derived(
    activeProfileData
      ? activeProfileData.settings.report_rate_hz
        ? `${activeProfileData.settings.report_rate_hz} Hz`
        : reportRateLabel(activeProfileData.settings.report_rate_ms)
      : null,
  );
  const selectedCustomName = $derived(deviceKey ? profileName(deviceKey, selected) : "");
  /**
   * The Lighting section needs LED zones. They come from the mouse's color LED effects feature (0x8070 or
   * 0x8071), the only way PeriHub finds them, so a mouse that lists none has no lights PeriHub can drive. A mouse
   * with only lights without colour (0x1300) has the section too, to show them.
   */
  const hasLights = $derived(!!info && (info.led_zones.length > 0 || (info.sw_leds?.length ?? 0) > 0));
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  /** A preview (DPI or LED) is active on the mouse and must be reverted. */
  let previewing = $state(false);
  /** Changing it recreates the editors that preview, which drops the previews they have not sent. */
  let previewEpoch = $state(0);
  let battery = $state<Battery | null>(null);

  /** A write to an untested memory format that waits for the "No warranty" box (first save only). */
  let pendingWrite = $state<{ action: string; write: () => Promise<void> } | null>(null);
  /** An experimental save waits to be kept or undone. */
  let confirmKeep = $state(false);
  /** A tested mouse, or one with experimental saves: the controls are enabled, but not in read-only mode. */
  const editable = $derived(!!info && (info.verified || info.experimental) && !readOnly.on);
  /** Saves are possible on this connection, and read-only mode is off. */
  const writable = $derived(!!info?.writable && !readOnly.on);

  /** Connected over Bluetooth Low Energy: supported on a model a tester saved to over Bluetooth (the G604), experimental
   * on another tested memory format, read-only otherwise (the core says which with `writable` and `experimental`). */
  const overBluetooth = $derived(typeof info?.bluetooth === "number");

  /** Through a receiver, on a model a tester saved to that way: called confirmed, with the safeguards of an
   * experimental save (the core keeps `experimental` set). */
  const radioConfirmed = $derived(!!info?.receiver && !!info.receiver_confirmed);

  /** With its cable, on a model a tester saved to that way in memory format 10: called confirmed, with the safeguards. */
  const cableConfirmed = $derived(!!info?.cable_confirmed && !info.receiver && !overBluetooth);

  /** Saves over the radio, and over Bluetooth, are accepted apart from saves with the cable. */
  const warrantyKey = $derived(
    info
      ? overBluetooth
        ? `${info.product_id}-bluetooth`
        : info.receiver
          ? `${info.product_id}-radio`
          : info.product_id
      : 0,
  );

  /** Runs a write, after the "No warranty" box the first time a save to the mouse is experimental. */
  function guarded(action: string, write: () => Promise<void>) {
    if (info?.experimental && !noWarrantyAccepted(warrantyKey)) pendingWrite = { action, write };
    else write();
  }

  function confirmWrite() {
    const pending = pendingWrite;
    pendingWrite = null;
    if (!pending || !info) return;
    acceptNoWarranty(warrantyKey);
    pending.write();
  }

  /** After an experimental save or factory reset. */
  function askToKeep() {
    if (info?.experimental) confirmKeep = true;
  }

  async function keep() {
    confirmKeep = false;
    try {
      if (await api.keepChanges()) return;
      const state = await run(t("mouse.page.readingProfiles"), api.mouseState);
      if (state) {
        previewing = false;
        adopt(state);
      }
      error = [t("dialogs.keep.late"), error].filter(Boolean).join(" ");
    } catch (e) {
      // Without this answer the backup is put back by itself: say so instead of letting the
      // user believe the save stayed.
      error = t("mouse.page.keepFailed", { error: errorText(e) });
    }
  }

  async function undo() {
    confirmKeep = false;
    busy = t("mouse.page.puttingBack");
    error = message = null;
    try {
      const restored = await api.undoLastWrite();
      previewing = false;
      adopt(restored.state);
      message = t("mouse.page.undone");
    } catch (e) {
      await reportFailure(e);
    } finally {
      busy = null;
    }
  }

  function batteryText(b: Battery): string {
    if (b.state === "full") return t("mouse.battery.charged");
    return b.estimated ? t("mouse.battery.about", { percent: b.percent }) : `${b.percent}%`;
  }

  const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value));
  const savedSettings = $derived(mouse?.profiles.find((p) => p.number === selected)?.settings ?? null);
  const dirty = $derived(!!draft && JSON.stringify(draft) !== JSON.stringify(savedSettings));
  const leftClickMissing = $derived(!!draft && !draft.buttons.some((b) => b.type === "mouse" && b.button === 1));

  // Shown next to Save, where it does not move the page, and only for a few seconds.
  $effect(() => {
    if (!message) return;
    const timer = setTimeout(() => (message = null), MESSAGE_MS);
    return () => clearTimeout(timer);
  });

  async function run<T>(label: string, task: () => Promise<T>): Promise<T | undefined> {
    busy = label;
    error = message = null;
    try {
      return await task();
    } catch (e) {
      await reportFailure(e);
    } finally {
      busy = null;
    }
  }

  async function reportFailure(e: unknown) {
    error = errorText(e);
    if (needsReadback(e)) {
      const identity = loadedFor;
      draft = null;
      previewing = false;
      try {
        const state = await api.mouseState();
        if (identity === loadedFor) adopt(state);
      } catch (readError) {
        error += " " + errorText(readError);
      }
    }
  }

  function adopt(next: MouseState, keepSelection = true) {
    mouse = next;
    const exists = (number: number) => next.profiles.some((p) => p.number === number);
    // While another program controls the mouse no profile is active (0): the selection stays.
    if (!keepSelection && exists(next.active_profile)) selected = next.active_profile;
    if (!exists(selected)) selected = next.profiles[0].number;
    delete drafts[selected];
    show(selected);
  }

  /** Shows a profile: its unsaved changes if it has some, or what the mouse has. */
  function show(number: number) {
    selected = number;
    draft = clone(drafts[number] ?? mouse!.profiles.find((p) => p.number === number)!.settings);
    delete drafts[number];
  }

  // The mouse as it was when its profiles were read. Every device status carries the mouse in a new
  // object, also when it is about the keyboard or another program: only a mouse that changed (opened
  // again, taken by another program) is read again, or unsaved changes would be lost.
  let loadedFor: string | null = null;
  $effect(() => {
    const now = info ? JSON.stringify(info) : null;
    if (now && now !== loadedFor) {
      loadedFor = now;
      // The mouse was opened again (unplugged, or back through its receiver): the core undoes a
      // save that was not kept when it can.
      confirmKeep = false;
      pendingWrite = null;
      drafts = {};
      readProfiles();
    }
    if (!info) {
      loadedFor = null;
      mouse = null;
      draft = null;
      drafts = {};
    }
  });

  async function readProfiles() {
    const identity = loadedFor;
    const state = await run(t("mouse.page.readingProfiles"), api.mouseState);
    if (state && identity === loadedFor) adopt(state, false);
  }

  async function revertPreview() {
    if (!previewing) return;
    previewing = false;
    await api.revertPreview().catch(() => {});
  }

  async function selectProfile(number: number) {
    if (number === selected) return;
    previewEpoch++;
    await revertPreview();
    // The mouse went away in the meantime.
    if (!mouse) return;
    if (dirty) drafts[selected] = clone(draft!);
    show(number);
    message = null;
  }

  function save() {
    guarded(t("mouse.page.saveToMouse"), saveNow);
  }

  async function saveNow() {
    if (!draft) return;
    previewEpoch++;
    const settings = clone(draft);
    const next = await run(t("mouse.page.saving", { n: selected }), () => api.saveProfile(selected, settings));
    if (next) {
      previewing = false;
      adopt(next);
      message = t("mouse.page.saved", { n: selected });
      askToKeep();
    }
  }

  async function discard() {
    // The page goes back at once, whatever the mouse answers.
    previewEpoch++;
    draft = clone(savedSettings!);
    await revertPreview();
  }

  function factory() {
    guarded(t("mouse.page.resetProfile"), factoryNow);
  }

  async function factoryNow() {
    previewEpoch++;
    const next = await run(t("mouse.page.restoring", { n: selected }), () => api.restoreFactory(selected));
    if (next) {
      previewing = false;
      adopt(next);
      message = t("mouse.page.restored", { n: selected });
      askToKeep();
    }
  }

  let showBackups = $state(false);

  async function restoreBackup(id: string) {
    previewEpoch++;
    busy = t("mouse.page.restoringBackup");
    error = message = null;
    try {
      const restored = await api.restoreMouseBackup(id);
      previewing = false;
      adopt(restored.state);
      message = mouseRestoreMessage(restored);
      showBackups = false;
    } finally {
      busy = null;
    }
  }

  async function activate(number: number) {
    previewEpoch++;
    const next = await run(t("mouse.page.switching"), () => api.setActiveProfile(number));
    if (next) {
      previewing = false;
      mouse = next;
    }
  }

  async function toggleEnabled(number: number, box: HTMLInputElement) {
    const next = await run(t("mouse.page.updatingProfiles"), () => api.setProfileEnabled(number, box.checked));
    if (next) mouse = next;
    // A change the mouse did not take: the box goes back to what the mouse has.
    else box.checked = mouse?.profiles.find((p) => p.number === number)?.enabled ?? box.checked;
  }

  // The mouse's own buttons change the active profile and DPI: follow them while this page is visible.
  const livePoll = setInterval(async () => {
    if (!mouse || busy || document.hidden) return;
    try {
      const live = await api.mouseLive();
      if (!mouse || busy) return;
      // Show the new active profile if the one on screen was the active one and has no unsaved changes.
      const follow = live.active_profile !== mouse.active_profile && selected === mouse.active_profile && !dirty && !previewing;
      const next = mouse.profiles.find((p) => p.number === live.active_profile);
      mouse.active_profile = live.active_profile;
      mouse.active_dpi_index = live.active_dpi_index;
      mouse.current_dpi = live.current_dpi;
      battery = live.battery;
      if (follow && next) {
        show(next.number);
      }
    } catch {
      /* mouse busy or unplugged: try again later */
    }
  }, 1000);

  // When leaving the page (for another section of the app), the mouse goes back to the saved settings.
  onDestroy(() => {
    clearInterval(livePoll);
    if (previewing) api.revertPreview().catch(() => {});
  });
</script>

<header class="page-head device-head">
  <div class="col tight grow">
    <div class="row head-title">
      <h1>{t("mouse.page.title", { name: info?.model ?? asleep ?? t("mouse.page.mouseFallback") })}</h1>
      {#if info?.experimental && !radioConfirmed && !cableConfirmed}
        <Status kind="experimental" label={t("mouse.page.experimental")} chip />
      {:else if info && !info.verified && !info.experimental}
        <Status kind="readonly" label={t("mouse.page.readOnly")} chip />
      {/if}
    </div>
    <span class="muted small">
      {#if info}
        {t("mouse.page.firmware", { versions: info.firmware.map((f) => `${f.name} ${f.version}`).join(" · ") })}
        {#if info.receiver}{t("mouse.page.throughReceiver", { receiver: receiverName(info.link?.receiver_id) })}{:else if overBluetooth}{t("mouse.page.overBluetooth")}{/if}
      {:else if asleep}
        {t("mouse.page.asleepShort")}
      {:else}
        {t("mouse.page.notConnected")}
      {/if}
    </span>
  </div>
  {#if info && mouse}
    <div class="telemetry" aria-label={t("mouse.page.liveState")}>
      <div class="metric" title={t("mouse.page.dpiNowTitle")}>
        <span class="metric-label">{t("mouse.page.dpiNow")}</span>
        <strong class="metric-val live">{mouse.current_dpi}</strong>
      </div>
      {#if activePollingText}
        <span class="metric-sep" aria-hidden="true"></span>
        <div class="metric" title={t("mouse.page.pollingTitle")}>
          <span class="metric-label">{t("mouse.page.polling")}</span>
          <strong class="metric-val">{activePollingText}</strong>
        </div>
      {/if}
      {#if battery}
        {@const low = battery.percent <= 15 && battery.state === "discharging"}
        <span class="metric-sep" aria-hidden="true"></span>
        <div class="metric battery" class:low title={t("mouse.page.batteryTitle")}>
          {#if low}
            <Status kind="warn" label={t("mouse.page.batteryLow")} />
          {:else}
            <span class="metric-label">{battery.state === "charging" ? t("mouse.page.batteryCharging") : t("mouse.page.battery")}</span>
          {/if}
          <strong class="metric-val">{batteryText(battery)}</strong>
        </div>
      {/if}
    </div>
  {/if}
</header>

{#if asleep && !info}
  <div class="notice info">
    <b>{asleep === "Wireless mouse" ? t("mouse.page.asleepWireless") : t("mouse.page.asleepNamed", { name: asleep })}</b> {t("mouse.page.asleepHint")}
  </div>
{/if}
{#if connectError && !info && (!unsupported || unopened.length > 0)}<div class="notice error" role="alert">{connectError}</div>{/if}
{#if !info}
  {#each unopened as m, i (i)}
    <div class="notice info">
      {t("mouse.page.unopenedWhy", { model: m.model })}
      <div class="row report">
        <DeviceTestReport fields={(version, system) => unopenedTest(m, version, system)} />
      </div>
    </div>
  {/each}
  {#each receivers as receiver, r (r)}
    {#each receiver.unsupported as device, d (d)}
      <div class="notice info">
        <b>{t("mouse.page.unsupportedPaired", { device: device.name ?? t("mouse.page.aDevice"), receiver: receiver.name })}</b> {t("mouse.page.unsupportedHint")}
      </div>
    {/each}
    {#if receiver.unifying}
      <!-- Linux: the warning and the optional rule while it is closed, the way to remove the rule once open. -->
      <UnifyingPermission {receiver} />
    {/if}
    {#if receiver.unifying && receiver.denied}
      <!-- Said by the permission above. -->
    {:else if failedBehind(receiver)}
      <!-- Said above, with the mouse's own report. -->
    {:else if receiver.unsupported.length === 0 && (receiver.bolt || receiver.unifying || !receiver.reachable || !asleep)}
      <div class="notice info">
        {#if receiver.reachable && connectError}
          <!-- Something answered but could not be opened: the error above says what. -->
          {t("mouse.page.receiverReportWhy", { receiver: receiver.name })}
        {:else if receiver.reachable}
          <b>{t("mouse.page.receiverSilent", { receiver: receiver.name })}</b> {t("mouse.page.receiverSilentHint")}
        {:else}
          <b>{t("mouse.page.receiverUnreachable", { receiver: receiver.name })}</b> {t("mouse.page.receiverUnreachableHint")}
        {/if}
        <div class="row report">
          <DeviceTestReport fields={(version, system) => receiverTest(receiver, null, version, system)} />
        </div>
      </div>
    {/if}
  {/each}
{/if}
{#if info && overBluetooth && info.experimental}
  <ExperimentalNotice lead={t("mouse.page.expLead")} summary={info.bluetooth_confirmed ? t("mouse.page.expBtOk.summary") : t("mouse.page.expBt.summary")}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    {#if info.bluetooth_confirmed}
      <b>{t("mouse.page.expBtOk.title")}</b> {t("mouse.page.expBtOk.body", { format: info.onboard.profile_format, size: info.onboard.sector_size, model: info.model })}
    {:else}
      <b>{t("mouse.page.expBt.title")}</b> {t("mouse.page.expBt.body", { format: info.onboard.profile_format, size: info.onboard.sector_size, model: info.model })}
    {/if}
  </ExperimentalNotice>
{:else if info && overBluetooth && !info.writable}
  <ExperimentalNotice lead={t("mouse.page.bt.lead")} summary={t("mouse.page.bt.summary")}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>{t("mouse.page.bt.title")}</b> {t("mouse.page.bt.body", { format: info.onboard.profile_format, size: info.onboard.sector_size, model: info.model })}
  </ExperimentalNotice>
{:else if info?.experimental && radioConfirmed}
  <ExperimentalNotice lead={t("mouse.page.okLead")} summary={t("mouse.page.radioOk.summary")}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>{t("mouse.page.radioOk.title")}</b> {t("mouse.page.radioOk.body", { model: info.model })}
  </ExperimentalNotice>
{:else if info?.experimental && info.receiver}
  <ExperimentalNotice lead={t("mouse.page.expLead")} summary={t("mouse.page.expRadio.summary")}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>{t("mouse.page.expRadio.title")}</b> {t("mouse.page.expRadio.body", { model: info.model })}
  </ExperimentalNotice>
{:else if info?.experimental && cableConfirmed}
  <ExperimentalNotice lead={t("mouse.page.okLead")} summary={t("mouse.page.cableOk.summary")}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>{t("mouse.page.cableOk.title")}</b> {t("mouse.page.cableOk.body", { format: info.onboard.profile_format, size: info.onboard.sector_size, model: info.model })}
  </ExperimentalNotice>
{:else if info?.experimental}
  <ExperimentalNotice lead={t("mouse.page.expLead")} summary={t("mouse.page.exp.summary")}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>{t("mouse.page.exp.title")}</b> {t("mouse.page.exp.body", { format: info.onboard.profile_format, size: info.onboard.sector_size, model: info.model })}
  </ExperimentalNotice>
{:else if info && !info.verified}
  <ExperimentalNotice
    lead={t("mouse.page.roLead")}
    summary={info.receiver && info.writable_format ? t("mouse.page.roRadio.summary") : t("mouse.page.ro.summary")}
  >
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    {#if info.receiver && info.writable_format}
      <b>{t("mouse.page.roRadio.title")}</b> {t(info.cable_confirmed ? "mouse.page.roRadio.cableOk" : "mouse.page.roRadio.body", { format: info.onboard.profile_format, size: info.onboard.sector_size, model: info.model })}
    {:else}
      <b>{t("mouse.page.ro.title")}</b> {t("mouse.page.ro.body", { format: info.onboard.profile_format, size: info.onboard.sector_size, model: info.model })}
    {/if}
    {t("mouse.page.roReport")}
  </ExperimentalNotice>
  {#if info.pending_undo}
    <p class="small pending">
      <b>{t("mouse.page.pendingUndo.title")}</b> {t("mouse.page.pendingUndo.body")}
    </p>
  {/if}
{:else if info && !info.writable}
  <ExperimentalNotice lead={t("mouse.page.off.lead")} summary={info.receiver ? t("mouse.page.off.summaryRadio") : t("mouse.page.off.summaryFormat")}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    {#if info.receiver}
      {t("mouse.page.off.radio", { receiver: receiverName(info.link?.receiver_id), model: info.model })}
    {:else}
      {t("mouse.page.off.format", { format: info.onboard.profile_format, size: info.onboard.sector_size })}
    {/if}
  </ExperimentalNotice>
{/if}
{#if info && pendingWrite}
  {#await import("../components/ExperimentalDialog.svelte") then { default: ExperimentalDialog }}
    <ExperimentalDialog
      model={info.model}
      profileFormat={info.onboard.profile_format}
      sectorSize={info.onboard.sector_size}
      action={pendingWrite.action}
      receiver={info.receiver}
      receiverConfirmed={radioConfirmed}
      {cableConfirmed}
      bluetooth={overBluetooth}
      bluetoothConfirmed={!!info.bluetooth_confirmed}
      onconfirm={confirmWrite}
      onclose={() => (pendingWrite = null)}
    />
  {/await}
{/if}
{#if info?.host_mode}
  <div class="notice" class:error={editable} class:info={!editable}>
    {#if info.switches_back}
      {t("mouse.page.hostBack")}
    {:else}
      {t("mouse.page.hostLeft")}
    {/if}
  </div>
{/if}

{#if info && mouse?.profile_list === "damaged"}
  <div class="notice error" role="alert">
    <b>{t("mouse.page.damaged.title")}</b> {t("mouse.page.damaged.body", { backups: t("mouse.page.backups") })}
  </div>
{:else if info && mouse?.profile_list === "factory"}
  <div class="notice info">
    <b>{t("mouse.page.factory.title")}</b>, {t("mouse.page.factory.body")}
    {#if info.verified}
      {t("mouse.page.factory.verified")}
    {:else if info.experimental}
      {t("mouse.page.factory.experimental")}
    {/if}
  </div>
{/if}

{#if info && mouse && draft}
  <div class="profiles">
    {#each mouse.profiles as profile (profile.number)}
      {@const active = profile.number === mouse.active_profile}
      {@const customName = profileName(deviceKey, profile.number)}
      <div class="profile" class:selected={profile.number === selected} class:disabled={!profile.enabled}>
        <button class="pick" aria-pressed={profile.number === selected} onclick={() => selectProfile(profile.number)} disabled={!!busy}
          title={profile.number === selected ? t("mouse.page.shownBelow") : t("mouse.page.showEdit")}>
          <span class="title">
            <strong>{t("mouse.page.profileN", { n: profile.number })}</strong>
            {#if active}<Status kind="ok" label={t("mouse.page.active")} title={t("mouse.page.activeTitle")} />{/if}
          </span>
          {#if customName}
            <span class="custom-name" title={customName}>{customName}</span>
          {/if}
          <span class="specs">{t("mouse.page.dpiLevels", { levels: profile.settings.dpi_levels.join(" / ") })}</span>
          <span class="specs">{profile.settings.report_rate_hz ? `${profile.settings.report_rate_hz} Hz` : reportRateLabel(profile.settings.report_rate_ms)}</span>
          {#if drafts[profile.number]}<span class="unsaved">{t("mouse.page.unsaved")}</span>{/if}
        </button>
        <div class="actions">
          <label class="row enabled" title={t("mouse.page.enabledTitle")}>
            <input
              type="checkbox"
              checked={profile.enabled}
              disabled={!!busy || !writable || !info.verified || info.experimental || overBluetooth}
              title={!info.verified
                ? t("mouse.page.needsFormat")
                : info.experimental || overBluetooth
                  ? t("mouse.page.needsCable")
                  : undefined}
              onchange={(e) => toggleEnabled(profile.number, e.target as HTMLInputElement)}
            />
            {t("mouse.page.enabled")}
          </label>
          {#if !active}
            <button class="tiny" disabled={!!busy || !profile.enabled || !editable} onclick={() => activate(profile.number)}>
              {t("mouse.page.makeActive")}
            </button>
          {/if}
        </div>
      </div>
    {/each}
  </div>

  <div class="profile-label-bar">
    <label class="profile-label-field" for="profile-custom-name">
      <span>{t("mouse.page.nameFor", { n: selected })}</span>
      <input
        id="profile-custom-name"
        type="text"
        aria-label={t("mouse.page.nameAria", { n: selected })}
        placeholder={t("mouse.page.namePlaceholder")}
        maxlength={MAX_PROFILE_NAME_LENGTH}
        value={selectedCustomName}
        disabled={!!busy}
        oninput={(e) => setProfileName(deviceKey, selected, (e.target as HTMLInputElement).value)}
      />
    </label>
    {#if selectedCustomName}
      <button class="tiny ghost" disabled={!!busy} onclick={() => setProfileName(deviceKey, selected, "")}>{t("mouse.page.clear")}</button>
    {/if}
    <span class="small muted">{t("mouse.page.nameNote")}</span>
  </div>

  {#if error}<div class="notice error" role="alert">{error}</div>{/if}

  <div class="mouse-workspace">
    <div class="workspace-col">
      <fieldset disabled={!editable}>
        {#key previewEpoch}
          <MousePerformance {info} bind:settings={draft} onpreview={() => (previewing = true)}
            activeLevel={selected === mouse.active_profile ? mouse.active_dpi_index : null}
            savedRateMs={mouse.profiles.find((p) => p.number === selected)?.settings.report_rate_ms ?? null} />
        {/key}
        {#if hasLights}
          <div class="sub-pane">
            <h2 class="pane-heading">{t("mouse.page.lighting")}</h2>
            {#key previewEpoch}
              <MouseLighting {info} bind:settings={draft} onpreview={() => (previewing = true)} />
            {/key}
          </div>
        {/if}
      </fieldset>
    </div>
    <div class="workspace-col">
      <h2 class="pane-heading">{t("mouse.page.buttons")}</h2>
      <MouseButtons {info} bind:settings={draft} profiles={mouse.profiles} profileNumber={selected}
        macroSpace={mouse.macro_space} readOnly={!editable} />
    </div>
  </div>

  <ActionBar>
    <ConfirmButton class="danger" disabled={!!busy || !writable} onconfirm={factory} confirmLabel={t("mouse.page.resetConfirm")}>
      {t("mouse.page.factorySettings")}
    </ConfirmButton>
    <button disabled={!!busy || !writable} onclick={() => (showBackups = true)}>{t("mouse.page.backups")}</button>
    <div class="grow"></div>
    {#if busy}
      <span class="muted small" role="status">{busy}</span>
    {:else if message}
      <span class="saved small" role="status">{message}</span>
    {:else if leftClickMissing}
      <span class="warn small">{t("mouse.page.leftMissing")}</span>
    {:else if dirty}
      <span class="unsaved">{t("mouse.page.unsaved")}</span>
    {/if}
    <button disabled={!dirty || !!busy} onclick={discard}>{t("mouse.page.discard")}</button>
    <button class="primary" disabled={!dirty || !!busy || leftClickMissing || !writable} onclick={save}
      title={t("mouse.page.saveTitle")}>
      {t("mouse.page.saveToMouse")}
    </button>
  </ActionBar>

  {#if confirmKeep}
    <KeepChangesDialog model={info.model} onkeep={keep} onundo={undo} />
  {/if}

  {#if showBackups}
    {#await import("../components/BackupsDialog.svelte") then { default: BackupsDialog }}
      <BackupsDialog device={info.model} load={api.mouseBackups} restore={restoreBackup} onclose={() => (showBackups = false)} />
    {/await}
  {/if}
{:else if info}
  {#if error}<div class="notice error" role="alert">{error}</div>
    <button disabled={!!busy} onclick={readProfiles}>{t("settings.wizard.readAgain")}</button>
  {:else}<p class="loading">{busy ?? t("mouse.page.loading")}</p>{/if}
{/if}

<style>
  header {
    align-items: flex-start;
  }

  .tight {
    gap: 4px;
  }

  .profiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(175px, 1fr));
    gap: 1px;
    background: var(--line);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    overflow: hidden;
  }

  .profile {
    min-width: 0;
    overflow-wrap: anywhere;
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 12px;
    padding: 13px 15px;
    background: var(--panel);
  }

  @supports (grid-template-rows: subgrid) {
    .profile {
      display: grid;
      grid-row: span 2;
      grid-template-rows: subgrid;
    }
    .pick { align-self: start; }
    .actions { align-self: start; }
  }

  .profile.selected {
    background: var(--selection);
    box-shadow: inset 0 2px var(--accent);
  }

  .profile.selected strong {
    color: var(--accent-2);
  }

  .profile.disabled .pick {
    opacity: 0.5;
  }

  .pick {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 3px;
    background: transparent;
    border: none;
    padding: 0;
    text-align: left;
    font-weight: 400;
  }

  .pick:hover:not(:disabled) {
    background: transparent;
  }

  .title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 6px;
    margin-bottom: 1px;
  }

  .title strong {
    font-size: 16px;
    letter-spacing: -.025em;
  }

  .custom-name {
    font-size: 13px;
    font-weight: 600;
    color: var(--accent);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .specs {
    text-wrap: balance;
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-variant-numeric: tabular-nums;
    font-size: 12px;
    color: var(--muted);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
    padding-top: 4px;
  }

  .enabled { min-height: 27px; }

  .actions button {
    background: transparent;
    padding: 4px 7px;
    font-size: 12px;
  }

  .profile-label-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
    padding: 12px 0;
    margin-bottom: 8px;
  }

  .profile-label-field {
    max-width: 100%;
    flex-wrap: wrap;
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
  }

  .profile-label-field input {
    width: min(160px, 100%);
    padding: 5px 10px;
    font-size: 13px;
  }

  .tiny {
    padding: 3px 10px;
    font-size: 13px;
    white-space: nowrap;
  }

  .enabled {
    gap: 6px;
    font-size: 13px;
    color: var(--muted);
  }

  .notice {
    margin-bottom: 14px;
  }

  .mouse-workspace {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(420px, 100%), 1fr));
    gap: 24px 32px;
    align-items: start;
    padding: 20px 0 28px;
    flex: 1 0 auto;
  }

  .workspace-col {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .sub-pane {
    padding-top: 20px;
    margin-top: 8px;
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .pane-heading {
    margin: 0;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--line);
  }

  fieldset {
    border: none;
    margin: 0;
    min-width: 0;
    padding: 0;
  }

  .warn {
    color: var(--warn);
  }

  .saved {
    color: var(--ok);
  }

  .head-title {
    gap: 12px;
    flex-wrap: wrap;
  }

  .pending {
    margin: -8px 0 14px;
  }

  .report {
    margin-top: 10px;
    gap: 10px;
    flex-wrap: wrap;
  }

  @media (max-height: 760px), (max-width: 1200px) {
    .profiles { grid-template-columns: repeat(auto-fit, minmax(124px, 1fr)); }
    .profile { padding: 8px; gap: 6px; }
    .actions { padding-top: 6px; }
    .title strong { font-size: 14px; }
    .profile-label-bar { margin-bottom: 0; }
  }
</style>
