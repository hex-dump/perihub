<script lang="ts">
  import { onDestroy } from "svelte";
  import {
    api,
    errorText,
    type Battery,
    type MouseInfo,
    type MouseState,
    type ProfileSettings,
    type ReceiverReport,
  } from "../lib/api";
  import { reportRateLabel } from "../lib/keys";
  import Status from "../components/Status.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";
  import { mouseRestoreMessage } from "../lib/backups";
  import TestReport from "../components/TestReport.svelte";
  import DeviceTestReport from "../components/DeviceTestReport.svelte";
  import UnifyingPermission from "../components/UnifyingPermission.svelte";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import { receiverName, receiverTest } from "../lib/testReport";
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
    initialTab?: string;
  }

  let { info, error: connectError, asleep, receivers = [], initialTab: _initialTab }: Props = $props();
  /** Paired devices PeriHub can only describe: their notice replaces the connection error. */
  const unsupported = $derived(receivers.some((r) => r.unsupported.length > 0));

  const MESSAGE_MS = 4000;

  let mouse = $state<MouseState | null>(null);
  let selected = $state(1);
  let draft = $state<ProfileSettings | null>(null);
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

  /** Connected over Bluetooth Low Energy: read, never changed (the core refuses every change). */
  const overBluetooth = $derived(typeof info?.bluetooth === "number");

  /** Saves over the radio are accepted apart from saves with the cable. */
  const warrantyKey = $derived(info ? (info.receiver ? `${info.product_id}-radio` : info.product_id) : 0);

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
      await api.keepChanges();
    } catch (e) {
      // Without this answer the backup is put back by itself: say so instead of letting the
      // user believe the save stayed.
      error = `The save could not be kept: ${errorText(e)} PeriHub puts the backup back when a change is not kept, so check the device's current settings.`;
    }
  }

  async function undo() {
    confirmKeep = false;
    busy = "Putting the backup back…";
    error = message = null;
    try {
      const restored = await api.undoLastWrite();
      previewing = false;
      adopt(restored.state);
      message = "Changes undone: the backup is back on the mouse.";
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  function batteryText(b: Battery): string {
    if (b.state === "full") return "Charged";
    return `${b.estimated ? "About " : ""}${b.percent}%`;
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
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  function adopt(next: MouseState, keepSelection = true) {
    mouse = next;
    const exists = (number: number) => next.profiles.some((p) => p.number === number);
    // While another program controls the mouse no profile is active (0): the selection stays.
    if (!keepSelection && exists(next.active_profile)) selected = next.active_profile;
    if (!exists(selected)) selected = next.profiles[0].number;
    draft = clone(next.profiles.find((p) => p.number === selected)!.settings);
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
      run("Reading profiles from the mouse…", api.mouseState).then((s) => s && adopt(s, false));
    }
    if (!info) {
      loadedFor = null;
      mouse = null;
      draft = null;
    }
  });

  async function revertPreview() {
    if (!previewing) return;
    previewing = false;
    await api.revertPreview().catch(() => {});
  }

  async function selectProfile(number: number) {
    if (number === selected) return;
    previewEpoch++;
    await revertPreview();
    selected = number;
    draft = clone(mouse!.profiles.find((p) => p.number === number)!.settings);
    message = null;
  }

  function save() {
    guarded("Save to mouse", saveNow);
  }

  async function saveNow() {
    if (!draft) return;
    previewEpoch++;
    const settings = clone(draft);
    const next = await run(`Saving profile ${selected} to the mouse…`, () => api.saveProfile(selected, settings));
    if (next) {
      previewing = false;
      adopt(next);
      message = `Profile ${selected} saved to the mouse.`;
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
    guarded("Reset this profile", factoryNow);
  }

  async function factoryNow() {
    previewEpoch++;
    const next = await run(`Restoring profile ${selected}…`, () => api.restoreFactory(selected));
    if (next) {
      previewing = false;
      adopt(next);
      message = `Profile ${selected} restored to factory settings.`;
      askToKeep();
    }
  }

  let showBackups = $state(false);

  async function restoreBackup(id: string) {
    previewEpoch++;
    busy = "Restoring the backup…";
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
    const next = await run("Switching profile…", () => api.setActiveProfile(number));
    if (next) {
      previewing = false;
      mouse = next;
    }
  }

  async function toggleEnabled(number: number, box: HTMLInputElement) {
    const next = await run("Updating profiles…", () => api.setProfileEnabled(number, box.checked));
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
        selected = next.number;
        draft = clone(next.settings);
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
      <h1>Logitech {info?.model ?? asleep ?? "mouse"}</h1>
      {#if info?.experimental}
        <Status kind="experimental" label="Experimental" chip />
      {:else if info && !info.verified}
        <Status kind="readonly" label="Read-only" chip />
      {/if}
    </div>
    <span class="muted small">
      {#if info}
        Firmware {info.firmware.map((f) => `${f.name} ${f.version}`).join(" · ")}
        {#if info.receiver}· through its {receiverName(info.link?.receiver_id)}{:else if overBluetooth}· over Bluetooth{/if}
      {:else if asleep}
        Turned off or asleep
      {:else}
        Not connected
      {/if}
    </span>
  </div>
  {#if info && mouse}
    <div class="telemetry" aria-label="Live mouse state">
      <div class="metric" title="The DPI the mouse is using right now">
        <span class="metric-label">DPI now</span>
        <strong class="metric-val live">{mouse.current_dpi}</strong>
      </div>
      {#if activePollingText}
        <span class="metric-sep" aria-hidden="true"></span>
        <div class="metric" title="Polling rate of the active profile">
          <span class="metric-label">Polling</span>
          <strong class="metric-val">{activePollingText}</strong>
        </div>
      {/if}
      {#if battery}
        {@const low = battery.percent <= 15 && battery.state === "discharging"}
        <span class="metric-sep" aria-hidden="true"></span>
        <div class="metric battery" class:low title="The mouse's battery">
          {#if low}
            <Status kind="warn" label="Battery low" />
          {:else}
            <span class="metric-label">{battery.state === "charging" ? "Battery, charging" : "Battery"}</span>
          {/if}
          <strong class="metric-val">{batteryText(battery)}</strong>
        </div>
      {/if}
    </div>
  {/if}
</header>

{#if asleep && !info}
  <div class="notice info">
    <b>{asleep === "Wireless mouse" ? "The wireless mouse" : `The ${asleep}`} is turned off or asleep.</b> Turn it on
    or move it: PeriHub finds it again within a few seconds.
  </div>
{/if}
{#if connectError && !info && !unsupported}<div class="notice error" role="alert">{connectError}</div>{/if}
{#if !info}
  {#each receivers as receiver, r (r)}
    {#each receiver.unsupported as device, d (d)}
      <div class="notice info">
        <b>{device.name ?? "A device"} is paired with your {receiver.name}.</b> PeriHub does not support it yet, so it
        only reads it and changes nothing. Its page in the sidebar shows what it can do, with a test report that helps
        add it.
      </div>
    {/each}
    {#if receiver.unifying}
      <!-- Linux: the warning and the optional rule while it is closed, the way to remove the rule once open. -->
      <UnifyingPermission {receiver} />
    {/if}
    {#if receiver.unifying && receiver.denied}
      <!-- Said by the permission above. -->
    {:else if receiver.unsupported.length === 0 && (receiver.bolt || receiver.unifying || !receiver.reachable || !asleep)}
      <div class="notice info">
        {#if receiver.reachable && connectError}
          <!-- Something answered but could not be opened: the error above says what. -->
          A test report of your {receiver.name} on PeriHub's GitHub page helps find out why.
        {:else if receiver.reachable}
          <b>PeriHub sees your {receiver.name}, but nothing paired with it has answered.</b> Move the mouse to wake it up.
          If this stays, a test report on PeriHub's GitHub page helps find out why.
        {:else}
          <b>PeriHub sees your {receiver.name} but cannot reach what is paired with it.</b> A test report on PeriHub's
          GitHub page helps find out why.
        {/if}
        <div class="row report">
          <DeviceTestReport fields={(version, system) => receiverTest(receiver, null, version, system)} />
        </div>
      </div>
    {/if}
  {/each}
{/if}
{#if info && overBluetooth}
  <ExperimentalNotice lead="Read-only over Bluetooth:" summary="connect through the LIGHTSPEED receiver to change profiles.">
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>Read-only over Bluetooth.</b> PeriHub shows the {info.model}'s profiles, buttons, DPI levels, polling rate and battery
    as the mouse reports them, but it changes nothing while the mouse is connected over Bluetooth: nothing has been written
    to a Logitech mouse that way yet. To change and save its profiles, connect it through its LIGHTSPEED receiver. A mouse
    test report on PeriHub's GitHub page tells whether what you see here matches G HUB.
  </ExperimentalNotice>
{:else if info?.experimental && info.receiver}
  <ExperimentalNotice lead="Experimental:" summary="saving through the receiver is not confirmed on this model yet.">
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>Experimental: saving through the receiver.</b> PeriHub has saved to this memory format with the USB cable, and
    over the radio, as Logitech G HUB does, on one mouse so far (a G502 HERO Wireless on a POWERPLAY mat). You can change and save the {info.model}'s profiles at your own risk:
    every save is backed up, and undone after 15 seconds unless you keep it. Keep the mouse charged and close to its
    receiver while saving. Whether it works or not, please send your feedback with a mouse test report.
  </ExperimentalNotice>
{:else if info?.experimental}
  <ExperimentalNotice lead="Experimental:" summary="not confirmed on this model yet.">
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    <b>Experimental: not tested yet.</b> PeriHub has never saved to a mouse whose memory uses this format (profile
    format {info.onboard.profile_format}, {info.onboard.sector_size}-byte sectors). You can change and save the
    {info.model}'s profiles at your own risk: every save is backed up, and undone after 15 seconds unless you keep it.
    Whether it works or not, please send your feedback with a mouse test report: one report makes this format tested
    for every mouse that uses it.
  </ExperimentalNotice>
{:else if info && !info.verified}
  <ExperimentalNotice
    lead="Read-only:"
    summary={info.receiver && info.writable_format ? "saving through the receiver is not confirmed yet." : "PeriHub cannot write this memory format yet."}
  >
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    {#if info.receiver && info.writable_format}
      <b>Read-only through the receiver.</b> PeriHub has not been tested on this mouse's memory format yet (profile
      format {info.onboard.profile_format}, {info.onboard.sector_size}-byte sectors), and it never saves over the radio.
      Connect the {info.model} with its USB cable to change and save its profiles, as an experimental feature.
    {:else}
      <b>Read-only.</b> The {info.model} keeps its profiles in a memory format PeriHub cannot write yet (profile format
      {info.onboard.profile_format}, {info.onboard.sector_size}-byte sectors), so it only reads the mouse: you can look
      at its profiles, but nothing can be changed.
    {/if}
    A mouse test report on PeriHub's GitHub page helps get it supported.
  </ExperimentalNotice>
  {#if info.pending_undo}
    <p class="small pending">
      <b>A save to this mouse was not kept</b> before PeriHub closed or the mouse was unplugged. Connect it with its USB
      cable: PeriHub puts the backup back.
    </p>
  {/if}
{:else if info && !info.writable}
  <ExperimentalNotice lead="Saving is off:" summary={info.receiver ? "PeriHub does not save over the radio." : "this memory format cannot be written."}>
    {#snippet actions()}<TestReport mouse={info} compact />{/snippet}
    {#if info.receiver}
      Through its {receiverName(info.link?.receiver_id)} PeriHub switches profiles and DPI levels, but it does not save:
      a write over the radio has never been tried. Connect the {info.model} with its USB cable to save.
    {:else}
      This mouse now reports a memory format PeriHub cannot write (profile format {info.onboard.profile_format},
      {info.onboard.sector_size}-byte sectors): saving is disabled. A mouse test report helps add it.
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
      onconfirm={confirmWrite}
      onclose={() => (pendingWrite = null)}
    />
  {/await}
{/if}
{#if info?.host_mode}
  <div class="notice" class:error={editable} class:info={!editable}>
    {#if info.switches_back}
      Another program controls the mouse right now, so it is not using the profiles shown here: buttons, macros and DPI
      levels may not work as saved. When that program is closed, PeriHub gives the mouse back its profiles within a few
      seconds.
    {:else}
      Another program, such as G HUB, left this mouse under software control: it is not using the profiles shown here,
      so what you save may seem to do nothing. Close that program. PeriHub does not take the mouse back by itself on a
      model nobody has tested as a whole.
    {/if}
  </div>
{/if}

{#if info && mouse?.profile_list === "damaged"}
  <div class="notice error" role="alert">
    <b>The profile list in this mouse's memory is damaged</b> (its checksum does not match), so PeriHub cannot tell
    which profiles the mouse uses and will not save to it. Restore a backup with <b>Backups…</b>, or save a profile
    once with Logitech G HUB or Onboard Memory Manager. Please send a mouse test report too (Settings → Problems).
  </div>
{:else if info && mouse?.profile_list === "factory"}
  <div class="notice info">
    <b>Nothing has been saved to this mouse yet</b>, so it uses its factory profiles: those are the ones shown here.
    {#if info.verified}
      Your first save also creates the mouse's own profile list, with a copy of the factory profiles, so everything
      you don't change stays as it is.
    {:else if info.experimental}
      PeriHub creates that first profile list only on mice whose memory format has been tested: save a profile once
      with Logitech G HUB or Onboard Memory Manager, then PeriHub can save to this mouse.
    {/if}
  </div>
{/if}

{#if info && mouse && draft}
  <div class="profiles">
    {#each mouse.profiles as profile (profile.number)}
      {@const active = profile.number === mouse.active_profile}
      {@const customName = profileName(deviceKey, profile.number)}
      <div class="profile" class:selected={profile.number === selected} class:disabled={!profile.enabled}>
        <button class="pick" onclick={() => selectProfile(profile.number)} disabled={!!busy}
          title={profile.number === selected ? "Shown below" : "Show and edit this profile"}>
          <span class="title">
            <strong>Profile {profile.number}</strong>
            {#if active}<Status kind="ok" label="Active" title="The profile the mouse is using now" />{/if}
          </span>
          {#if customName}
            <span class="custom-name" title={customName}>{customName}</span>
          {/if}
          <span class="specs">{profile.settings.dpi_levels.join(" / ")} DPI</span>
          <span class="specs">{profile.settings.report_rate_hz ? `${profile.settings.report_rate_hz} Hz` : reportRateLabel(profile.settings.report_rate_ms)}</span>
        </button>
        <div class="actions">
          <label class="row enabled" title="Disabled profiles are skipped by the profile switch button">
            <input
              type="checkbox"
              checked={profile.enabled}
              disabled={!!busy || !writable || !info.verified || info.experimental}
              title={!info.verified
                ? "Needs a tested memory format"
                : info.experimental
                  ? "Needs the USB cable"
                  : undefined}
              onchange={(e) => toggleEnabled(profile.number, e.target as HTMLInputElement)}
            />
            Enabled
          </label>
          {#if !active}
            <button class="tiny" disabled={!!busy || !profile.enabled || !editable} onclick={() => activate(profile.number)}>
              Make active
            </button>
          {/if}
        </div>
      </div>
    {/each}
  </div>

  <div class="profile-label-bar">
    <label class="profile-label-field" for="profile-custom-name">
      <span>Profile {selected} name</span>
      <input
        id="profile-custom-name"
        type="text"
        aria-label={`Name for Profile ${selected}`}
        placeholder="e.g. FPS, Desktop"
        maxlength={MAX_PROFILE_NAME_LENGTH}
        value={selectedCustomName}
        disabled={!!busy}
        oninput={(e) => setProfileName(deviceKey, selected, (e.target as HTMLInputElement).value)}
      />
    </label>
    {#if selectedCustomName}
      <button class="tiny ghost" disabled={!!busy} onclick={() => setProfileName(deviceKey, selected, "")}>Clear</button>
    {/if}
    <span class="small muted">Saved in PeriHub only, never written to the mouse</span>
  </div>

  {#if error}<div class="notice error" role="alert">{error}</div>{/if}

  <div class="mouse-workspace">
    <div class="workspace-col">
      <fieldset disabled={!editable}>
        {#key previewEpoch}
          <MousePerformance {info} bind:settings={draft} onpreview={() => (previewing = true)}
            activeLevel={selected === mouse.active_profile ? mouse.active_dpi_index : null} />
        {/key}
        {#if hasLights}
          <div class="sub-pane">
            <h2 class="pane-heading">Lighting</h2>
            {#key previewEpoch}
              <MouseLighting {info} bind:settings={draft} onpreview={() => (previewing = true)} />
            {/key}
          </div>
        {/if}
      </fieldset>
    </div>
    <div class="workspace-col">
      <h2 class="pane-heading">Buttons</h2>
      <MouseButtons {info} bind:settings={draft} profiles={mouse.profiles} profileNumber={selected}
        macroSpace={mouse.macro_space} readOnly={!editable} />
    </div>
  </div>

  <footer class="row">
    <ConfirmButton class="danger" disabled={!!busy || !writable} onconfirm={factory} confirmLabel="Reset this profile?">
      Factory settings
    </ConfirmButton>
    <button disabled={!!busy || !writable} onclick={() => (showBackups = true)}>Backups…</button>
    <div class="grow"></div>
    {#if busy}
      <span class="muted small" role="status">{busy}</span>
    {:else if message}
      <span class="saved small" role="status">{message}</span>
    {:else if leftClickMissing}
      <span class="warn small">No button does a left click any more: assign one before saving.</span>
    {:else if dirty}
      <span class="unsaved">Unsaved changes</span>
    {/if}
    <button disabled={!dirty || !!busy} onclick={discard}>Discard</button>
    <button class="primary" disabled={!dirty || !!busy || leftClickMissing || !writable} onclick={save}
      title="Writes the profile to the mouse's onboard memory: it then works on any computer, even without PeriHub">
      Save to mouse
    </button>
  </footer>

  {#if confirmKeep}
    <KeepChangesDialog model={info.model} onkeep={keep} onundo={undo} />
  {/if}

  {#if showBackups}
    {#await import("../components/BackupsDialog.svelte") then { default: BackupsDialog }}
      <BackupsDialog device={info.model} load={api.mouseBackups} restore={restoreBackup} onclose={() => (showBackups = false)} />
    {/await}
  {/if}
{:else if info}
  {#if error}<div class="notice error" role="alert">{error}</div>{:else}<p class="loading">{busy ?? "Loading…"}</p>{/if}
{/if}

<style>
  header {
    align-items: flex-start;
  }

  .tight {
    gap: 4px;
  }

  .device-head {
    padding-bottom: 16px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 18px;
    flex-wrap: wrap;
  }

  .telemetry {
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 14px;
    border-radius: var(--radius-sm);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .metric {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .metric-label {
    font-size: 11px;
    color: var(--faint);
  }

  .metric-val {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-size: 15px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1.15;
    color: var(--text);
  }

  .metric-val.live {
    color: var(--accent);
  }

  .metric.battery.low .metric-val {
    color: var(--warn);
  }

  .metric-sep {
    width: 1px;
    height: 24px;
    background: var(--line);
  }

  .profiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(175px, 1fr));
    gap: 10px;
    margin-bottom: 12px;
  }

  .profile {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: 10px;
    padding: 12px;
    border-radius: var(--radius);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .profile.selected {
    border-color: var(--accent);
    background: var(--panel-2);
    box-shadow: inset 0 0 0 1px var(--accent);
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
    font-size: 14px;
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
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }

  .profile-label-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
    padding: 8px 12px;
    margin-bottom: 18px;
    border-radius: var(--radius-sm);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .profile-label-field {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text);
  }

  .profile-label-field input {
    width: 220px;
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

  footer {
    position: sticky;
    bottom: 0;
    margin-top: auto;
    padding: 12px 16px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius);
    box-shadow: var(--shadow-bar);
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
</style>
