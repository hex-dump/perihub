<script lang="ts">
  // A mouse or keyboard of another brand, supported from published documentation of its protocol and
  // never tried with PeriHub: what was read from it, and experimental changes. Apply sends a change
  // without saving it to the device's memory, always under a warning; Save to memory asks for the
  // No warranty box the first time. Every change is undone unless kept.
  import { onDestroy } from "svelte";
  import { api, errorText, type PeripheralInfo, type PeripheralSettings } from "../lib/api";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { peripheralTest } from "../lib/testReport";
  import Status from "../components/Status.svelte";
  import DeviceTestReport from "../components/DeviceTestReport.svelte";
  import KeepChangesDialog from "../components/KeepChangesDialog.svelte";
  import PeripheralSaveDialog from "../components/PeripheralSaveDialog.svelte";
  import BlindSettings from "../components/BlindSettings.svelte";
  import KeyboardLayout from "../components/KeyboardLayout.svelte";
  import PerKeyColors from "../components/PerKeyColors.svelte";
  import KeyRemap from "../components/KeyRemap.svelte";
  import { readOnly } from "../lib/readOnly.svelte";
  import { MAX_PROFILE_NAME_LENGTH, profileName, setProfileName } from "../lib/profileNames.svelte";

  interface Props {
    info: PeripheralInfo | null;
    error: string | null;
  }

  let { info: initial, error: connectError }: Props = $props();

  /** The device's buttons change its DPI level and profile. */
  const LIVE_MS = 5000;

  let live = $state<PeripheralInfo | null>(null);
  const info = $derived(live?.key === initial?.key ? live : initial);
  const name = $derived(info ? `${info.brand} ${info.model}` : "");
  let renamingProfile = $state<number | null>(null);
  let renameDraft = $state("");

  const focusInput = (node: HTMLInputElement) => {
    node.focus();
    node.select();
  };

  function startRename(profileNumber: number) {
    if (!info) return;
    renamingProfile = profileNumber;
    renameDraft = profileName(info.key, profileNumber);
  }

  function commitRename(profileNumber: number) {
    if (!info || renamingProfile !== profileNumber) return;
    setProfileName(info.key, profileNumber, renameDraft);
    renamingProfile = null;
  }

  function cancelRename() {
    renamingProfile = null;
  }

  /** The settings being edited; null until something is changed. */
  let draft = $state<PeripheralSettings | null>(null);
  /** The profile the draft was made on: the core refuses the change if the device switched since. */
  let draftProfile: number | null = null;
  const shown = $derived(draft ?? info?.settings ?? null);
  const changed = $derived(!!draft && !!info && JSON.stringify(draft) !== JSON.stringify(info.settings));

  // Another device, or the same one opened again: what was read and edited before is old.
  const opened = $derived(initial ? `${initial.key}-${initial.editable}` : "gone");
  $effect(() => {
    void opened;
    live = null;
    draft = null;
    confirmKeep = false;
  });

  const timer = setInterval(() => {
    if (!initial || draft || busy || confirmKeep || document.hidden) return;
    api.peripheralInfo(initial.key).then((i) => (live = i)).catch(() => {});
  }, LIVE_MS);
  onDestroy(() => clearInterval(timer));

  let confirmKeep = $state(false);
  let asking = $state(false);
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);

  function edit(change: (s: PeripheralSettings) => void) {
    if (!info) return;
    if (!draft) draftProfile = info.active_profile;
    const next: PeripheralSettings = structuredClone($state.snapshot(draft ?? info.settings));
    change(next);
    draft = next;
    message = null;
  }

  async function run(label: string, task: () => Promise<void>) {
    busy = label;
    error = message = null;
    try {
      await task();
    } catch (e) {
      error = errorText(e);
      draft = null;
    } finally {
      busy = null;
    }
  }

  function send(save: boolean) {
    if (!info || !shown) return;
    const key = info.key;
    const settings = $state.snapshot(shown) as PeripheralSettings;
    return run(save ? "Saving to the device's memory…" : "Sending the change…", async () => {
      live = await api.peripheralChange(key, settings, save, draft ? draftProfile : (info?.active_profile ?? null));
      draft = null;
      confirmKeep = true;
    });
  }

  /** On devices where every change stays, the change itself is the save. */
  const saveFlag = () => !info?.changes_stay;

  function saveToMemory() {
    if (!info) return;
    if (noWarrantyAccepted(`save:${info.key}`)) send(saveFlag());
    else asking = true;
  }

  async function keep() {
    confirmKeep = false;
    try {
      if (info) await api.peripheralKeepChanges(info.key);
      message = "Changes kept.";
    } catch (e) {
      error = `The save could not be kept: ${errorText(e)} PeriHub puts the backup back when a change is not kept, so check the device's current settings.`;
    }
  }

  function undo() {
    confirmKeep = false;
    if (!info) return;
    const key = info.key;
    return run("Putting the settings from before back…", async () => {
      live = await api.peripheralUndo(key);
      message = "Changes undone: the settings from before are back.";
    });
  }

  function optionLabel(id: string, value: number | undefined): string {
    const choice = info?.limits.options.find((c) => c.id === id);
    return choice?.values.find(([v]) => v === value)?.[1] ?? (value === undefined ? "not read" : `${value}`);
  }

  function modeName(led: number, mode: number): string {
    return info?.limits.leds[led]?.modes.find(([m]) => m === mode)?.[1] ?? `Other (mode ${mode})`;
  }
</script>

<header class="page-head">
  <h1>{info ? name : "Device"}</h1>
  {#if info}
    {#if info.tested}
      <Status kind="ok" label="Tested" chip />
    {:else}
      <Status kind={info.editable ? "experimental" : "readonly"} label={info.editable ? "Experimental" : "Read-only"} chip />
    {/if}
  {/if}
</header>

{#if connectError && !info}<div class="notice error" role="alert">{connectError}</div>{/if}

{#if info}
  {#if info.problem}
    <div class="notice error" role="alert">
      <b>PeriHub read something it did not expect from the {name}:</b> {info.problem}. It changes nothing on it. A test
      report would help support it.
    </div>
  {/if}
  <div class="notice info">
    {#if info.tested}
      <b>A tester confirmed the {name} on real hardware.</b> PeriHub knows its protocol from {info.source}. Changes keep
      their safety checks for now: a backup, a read-back, and the 15-second undo. If something does not match your
      device, please send a test report.
    {:else}
      <b>Nobody has tried PeriHub on the {name} yet.</b> PeriHub knows its protocol from {info.source}: what is below was
      read from the device{#if info.editable}, and changing it is experimental{/if}. Whether it matches your device or
      not, please send a test report.
    {/if}
    {#if info.pending_undo}
      <p class="small"><b>A change to this device was not kept</b> before PeriHub closed or it was unplugged.</p>
    {/if}
    <div class="row report">
      <DeviceTestReport fields={(version, system) => peripheralTest(info!, version, system)} />
    </div>
  </div>

  {#if confirmKeep}
    <KeepChangesDialog model={info.model} undoText="puts the settings from before back"
      checkText={info.kind === "keyboard"
        ? info.limits.keys ? "look at its lighting, try the keys you changed" : "look at its lighting"
        : "move it, click, check what you changed"}
      onkeep={keep} onundo={undo} />
  {/if}
  {#if asking}
    <PeripheralSaveDialog device={name} source={info.source} onclose={() => (asking = false)}
      onconfirm={() => {
        asking = false;
        acceptNoWarranty(`save:${info!.key}`);
        send(saveFlag());
      }} />
  {/if}
  {#if busy}<div class="notice info">{busy}</div>{/if}
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
  {#if message}<div class="notice ok">{message}</div>{/if}

  {#if info.kind === "keyboard"}
    <section class="card"><KeyboardLayout deviceKey={info.key} device={info.layout} /></section>
  {/if}

  {#if shown}
    <section class="card">
      <dl>
        {#if info.firmware}<dt>Firmware</dt><dd>{info.firmware}</dd>{/if}
        {#if info.battery}
          <dt>Battery</dt><dd>{info.battery.level} %{info.battery.charging ? ", charging" : ""}</dd>
        {/if}
        {#if info.profiles > 1}
          {@const activeNum = info.active_profile}
          {@const customName = activeNum ? profileName(info.key, activeNum) : ""}
          <dt>Profile</dt>
          <dd class="profile-row">
            <span>
              {activeNum ?? "?"} of {info.profiles}
              {#if customName}<span class="custom-name">— {customName}</span>{/if}
              <span class="muted small">(the one in use; PeriHub {info.editable && (info.can_save || info.changes_stay) ? "reads and changes" : "reads"} only this one)</span>
            </span>
            {#if activeNum}
              {#if renamingProfile === activeNum}
                <form class="rename-inline" onsubmit={(e) => { e.preventDefault(); commitRename(activeNum); }}>
                  <input
                    type="text"
                    class="rename-input"
                    aria-label={`Name for Profile ${activeNum}`}
                    placeholder="Profile name"
                    maxlength={MAX_PROFILE_NAME_LENGTH}
                    bind:value={renameDraft}
                    use:focusInput
                    onkeydown={(e) => { if (e.key === "Escape") { e.preventDefault(); cancelRename(); } }}
                    onblur={() => commitRename(activeNum)}
                  />
                </form>
              {:else}
                <button
                  class="tiny ghost"
                  disabled={!!busy}
                  onclick={() => startRename(activeNum)}
                  aria-label={customName ? `Rename Profile ${activeNum}` : `Name Profile ${activeNum}`}
                  title="Name this profile in PeriHub (kept in the app only, not saved to the device)"
                >
                  {customName ? "Rename" : "Name"}
                </button>
              {/if}
            {/if}
          </dd>
        {/if}
        {#each info.details ?? [] as [label, value] (label)}
          <dt>{label}</dt><dd>{value}</dd>
        {/each}
      </dl>

      {#if !info.readable}
        <BlindSettings {info} onchange={(i) => (live = i)} />
      {:else}
      <dl class="settings">
        {#if shown.dpi_levels.length > 0 || info.limits.dpi}
        <dt>{shown.dpi_levels.length === 1 ? "DPI" : "DPI levels"}</dt>
        <dd class="levels">
          {#each shown.dpi_levels as dpi, i (i)}
            {#if info.editable && info.limits.dpi}
              <input type="number" aria-label={`DPI level ${i + 1}`} min={info.limits.dpi.min} max={info.limits.dpi.max}
                step={info.limits.dpi.step} value={dpi} disabled={!!busy}
                onchange={(e) => edit((s) => (s.dpi_levels[i] = Number(e.currentTarget.value)))} />
            {:else}
              <span class="level" class:current={i + 1 === info.active_dpi}>{dpi}</span>
            {/if}
          {/each}
          {#if info.active_dpi}<span class="muted small">level {info.active_dpi} in use</span>{/if}
          {#if info.editable && !info.limits.dpi}<span class="muted small">(not changed on this device)</span>{/if}
        </dd>
        {/if}

        {#if shown.polling_hz !== null || info.limits.polling_hz.length > 0}
        <dt>Polling rate</dt>
        <dd>
          {#if info.editable && info.limits.polling_hz.length > 0}
            <select aria-label="Polling rate" value={shown.polling_hz} disabled={!!busy}
              onchange={(e) => edit((s) => (s.polling_hz = Number(e.currentTarget.value)))}>
              {#each info.limits.polling_hz as hz (hz)}<option value={hz}>{hz} Hz</option>{/each}
            </select>
          {:else}
            {shown.polling_hz ? `${shown.polling_hz} Hz` : "not read"}
          {/if}
        </dd>
        {/if}

        {#each info.limits.options as choice (choice.id)}
          <dt>{choice.label}</dt>
          <dd>
            {#if info.editable}
              <select aria-label={choice.label} value={shown.options[choice.id]} disabled={!!busy}
                onchange={(e) => edit((s) => (s.options[choice.id] = Number(e.currentTarget.value)))}>
                {#each choice.values as [value, label] (value)}<option value={value}>{label}</option>{/each}
              </select>
            {:else}
              {optionLabel(choice.id, shown.options[choice.id])}
            {/if}
          </dd>
        {/each}
      </dl>

      {#if shown.leds.length > 0}
        <h2>Lighting</h2>
        <table>
          <tbody>
            {#each shown.leds as led, i (i)}
              {@const limits = info.limits.leds[i]}
              <tr>
                <th>{limits?.name ?? `LED ${i + 1}`}</th>
                <td class="led">
                  {#if info.editable && limits}
                    {#if limits.modes.length > 0}
                    <select aria-label={`${limits.name} mode`} value={led.mode} disabled={!!busy}
                      onchange={(e) => edit((s) => (s.leds[i].mode = Number(e.currentTarget.value)))}>
                      {#if !limits.modes.some(([m]) => m === led.mode)}
                        <option value={led.mode} disabled>{modeName(i, led.mode)}</option>
                      {/if}
                      {#each limits.modes as [mode, label] (mode)}<option value={mode}>{label}</option>{/each}
                    </select>
                    {/if}
                    {#if limits.color}
                      <input type="color" aria-label={`${limits.name} colour`} value={led.color} disabled={!!busy}
                        onchange={(e) => edit((s) => (s.leds[i].color = e.currentTarget.value))} />
                    {/if}
                    {#if limits.brightness_step && led.brightness !== null}
                      <input type="range" aria-label={`${limits.name} brightness`} min="0" max="100"
                        step={limits.brightness_step} value={led.brightness} disabled={!!busy}
                        onchange={(e) => edit((s) => (s.leds[i].brightness = Number(e.currentTarget.value)))} />
                      <span class="small">{led.brightness} %</span>
                    {/if}
                  {:else if limits && limits.modes.length === 0 && !limits.color}
                    {led.brightness !== null ? `${led.brightness} %` : "not read"}
                  {:else}
                    <span class="swatch" style:background={led.color}></span>{modeName(i, led.mode)}{#if led.brightness !== null}, {led.brightness} %{/if}
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}

      {#if shown.key_colors?.length}
        <h2>Colours per key</h2>
        <PerKeyColors colors={shown.key_colors} limits={info.limits.key_colors} editable={info.editable} disabled={!!busy}
          onchange={(i, color) => edit((s) => (s.key_colors![i] = color))}
          onfill={(color) => edit((s) => (s.key_colors = s.key_colors!.map(() => color)))} />
      {/if}

      {#if shown.keys?.length && info.limits.keys}
        <h2>Keys</h2>
        <KeyRemap keys={shown.keys} limits={info.limits.keys} editable={info.editable} disabled={!!busy}
          onchange={(i, action) => edit((s) => (s.keys![i] = action))} />
      {/if}

      {#if info.blind.some((b) => !b.remembered)}
        <h2>{info.blind.some((b) => !b.remembered && b.kind.type !== "color") ? "Not saved in the device" : "Colour"}</h2>
        <BlindSettings {info} onchange={(i) => (live = i)} />
      {/if}
      {#if info.blind.some((b) => b.remembered)}
        <h2>Lighting effects</h2>
        <BlindSettings {info} stored onchange={(i) => (live = i)} />
      {/if}

      {#if info.buttons.length > 0}
        <h2>Buttons <span class="muted small">(as read; not changed yet)</span></h2>
        <table>
          <tbody>
            {#each info.buttons as button (button.name)}
              <tr><th>{button.name}</th><td>{button.action}</td></tr>
            {/each}
          </tbody>
        </table>
      {/if}

      {#if info.editable && info.changes_stay}
        <div class="notice warn change">
          <b>Experimental.</b> PeriHub treats every change on this device as stored in its memory{#if info.blind.length > 0}{" "}(except what is sent on its own above, with the note
            written there){/if}: its protocol has no change that is
          known to last only until it is turned off. PeriHub asks for the No warranty box the first
          time, saves the settings first, reads them back after the change, and puts them back after 15 seconds unless
          you keep the change.
        </div>
        <div class="row actions">
          <button disabled={!changed || !!busy || confirmKeep} onclick={() => (draft = null)}>Discard</button>
          <button class="primary" disabled={!changed || !!busy || confirmKeep || readOnly.on} onclick={saveToMemory}>Save to memory…</button>
        </div>
      {:else if info.editable}
        <div class="notice warn change">
          <b>Experimental.</b> <b>Apply</b> sends the change without saving it to the device's memory: it should last
          until the device is turned off, but nobody has confirmed that on this device. PeriHub saves the settings first,
          reads them back after the change, and puts them back after 15 seconds unless you keep the change.
          {#if info.can_save}<b>Save to memory</b> also stores it in the device.{/if}
        </div>
        <div class="row actions">
          <button disabled={!changed || !!busy || confirmKeep} onclick={() => (draft = null)}>Discard</button>
          <button class="primary" disabled={!changed || !!busy || confirmKeep || readOnly.on} onclick={() => send(false)}>Apply</button>
          {#if info.can_save}
            <button disabled={!!busy || confirmKeep || readOnly.on} onclick={saveToMemory}>Save to memory…</button>
          {/if}
        </div>
      {/if}
      {/if}
    </section>
  {/if}
{:else if !connectError}
  <div class="notice info">The device is not connected.</div>
{/if}

<style>

  h2 {
    margin: 16px 0 8px;
    font-size: 1rem;
  }

  .report {
    margin-top: 10px;
  }

  dl.settings {
    margin-top: 8px;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 16px;
    margin: 0;
    align-items: center;
  }

  dt,
  th {
    color: var(--muted);
    font-weight: normal;
    text-align: left;
  }

  dd {
    margin: 0;
  }

  .levels {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .levels input {
    width: 90px;
  }

  /* The level in use is a value in use: the accent, as on the other mouse pages. */
  .level.current {
    color: var(--accent);
    font-weight: 700;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th,
  td {
    padding: 4px 0;
  }

  th {
    width: 35%;
  }

  .led {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .swatch {
    display: inline-block;
    width: 12px;
    height: 12px;
    margin-right: 6px;
    border-radius: 3px;
    border: 1px solid var(--line-strong);
    vertical-align: -1px;
  }

  .change {
    margin-top: 16px;
  }

  .actions {
    justify-content: flex-end;
    gap: 8px;
    margin-top: 8px;
  }

  .profile-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .custom-name {
    font-weight: 500;
    color: var(--accent);
    margin-left: 4px;
  }

  .rename-inline {
    display: inline-flex;
  }

  .rename-input {
    width: 180px;
    padding: 3px 8px;
    font-size: 13px;
  }
</style>
