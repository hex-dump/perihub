<script lang="ts">
  // A mouse or keyboard of another brand, supported from published documentation of its protocol and
  // never tried with PeriHub: what was read from it, and experimental changes. Apply sends a change
  // without saving it to the device's memory, always under a warning; Save to memory asks for the
  // No warranty box the first time. Every change is undone unless kept.
  import { onDestroy } from "svelte";
  import { api, errorText, type PeripheralInfo, type PeripheralSettings } from "../lib/api";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { peripheralTest } from "../lib/testReport";
  import DeviceHead from "../components/DeviceHead.svelte";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import Section from "../components/Section.svelte";
  import NoteChip from "../components/NoteChip.svelte";
  import ActionBar from "../components/ActionBar.svelte";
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

  /** What the device reports, in the heading: the same figures the pages of supported devices show there. */
  const metrics = $derived.by(() => {
    if (!info) return [];
    const m: { label: string; value: string; tone?: "accent" | "warn" }[] = [];
    if (info.firmware) m.push({ label: "Firmware", value: info.firmware });
    if (info.battery) {
      m.push({
        label: "Battery",
        value: `${info.battery.level} %${info.battery.charging ? ", charging" : ""}`,
        tone: info.battery.level <= 15 && !info.battery.charging ? "warn" : undefined,
      });
    }
    if (shown?.polling_hz) m.push({ label: "Polling", value: `${shown.polling_hz} Hz` });
    return m;
  });
  const hasRight = $derived(!!info && (info.buttons.length > 0 || (!!shown?.keys?.length && !!info.limits.keys)));
</script>

<DeviceHead
  title={info ? name : "Device"}
  sub={info ? `${info.kind === "keyboard" ? "Keyboard" : "Mouse"} · protocol from ${info.source}` : undefined}
  status={info
    ? info.tested
      ? { kind: "ok", label: "Tested" }
      : { kind: info.editable ? "experimental" : "readonly", label: info.editable ? "Experimental" : "Read-only" }
    : null}
  {metrics}
/>

{#if connectError && !info}<div class="notice error" role="alert">{connectError}</div>{/if}

{#if info}
  {#if info.problem}
    <div class="notice error" role="alert">
      <b>PeriHub read something it did not expect from the {name}:</b> {info.problem}. It changes nothing on it. A test
      report would help support it.
    </div>
  {/if}
  <ExperimentalNotice
    lead={info.tested ? "Confirmed by a tester." : info.editable ? "Experimental:" : "Read-only:"}
    summary={info.tested
      ? "Changes keep their safety checks for now."
      : info.editable
        ? "not confirmed on this model yet."
        : "not confirmed on this model yet; PeriHub changes nothing on it."}
  >
    {#snippet actions()}
      <DeviceTestReport compact fields={(version, system) => peripheralTest(info!, version, system)} />
    {/snippet}
    {#if info.tested}
      <b>A tester confirmed the {name} on real hardware.</b> PeriHub knows its protocol from {info.source}. Changes keep
      their safety checks for now: a backup, a read-back, and the 15-second undo. If something does not match your
      device, please send a test report.
    {:else}
      <b>Nobody has tried PeriHub on the {name} yet.</b> PeriHub knows its protocol from {info.source}: what is below was
      read from the device{#if info.editable}, and changing it is experimental{/if}. Whether it matches your device or
      not, please send a test report.
    {/if}
  </ExperimentalNotice>
  {#if info.pending_undo}
    <p class="small pending"><b>A change to this device was not kept</b> before PeriHub closed or it was unplugged.</p>
  {/if}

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
    <section class="card kb"><KeyboardLayout deviceKey={info.key} device={info.layout} /></section>
  {/if}

  {#if shown}
    {#if info.profiles > 1}
      {@const activeNum = info.active_profile}
      {@const customName = activeNum ? profileName(info.key, activeNum) : ""}
      <div class="profile-bar">
        <span class="muted">Profile</span>
        <span class="profile-row">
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
        </span>
      </div>
    {/if}

    {#if !info.readable}
      <div class="dev-grid">
        <div class="dev-col">
          {#if info.details?.length}
            <Section title="What PeriHub read">
              <dl>
                {#each info.details ?? [] as [label, value] (label)}
                  <dt>{label}</dt><dd>{value}</dd>
                {/each}
              </dl>
            </Section>
          {/if}
          <Section title="Settings">
            <BlindSettings {info} onchange={(i) => (live = i)} />
          </Section>
        </div>
      </div>
    {:else}
      <div class="dev-grid">
        <div class="dev-col">
          {#if shown.dpi_levels.length > 0 || info.limits.dpi || shown.polling_hz !== null || info.limits.polling_hz.length > 0 || info.limits.options.length > 0}
            <Section title="Performance" meta={info.limits.dpi ? `${info.limits.dpi.min}–${info.limits.dpi.max} DPI · step ${info.limits.dpi.step}` : undefined}>
              <div class="settings">
                {#if shown.dpi_levels.length > 0 || info.limits.dpi}
                  <div class="setting">
                    <span class="label">{shown.dpi_levels.length === 1 ? "DPI" : "DPI levels"}</span>
                    <div class="levels">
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
                    </div>
                  </div>
                {/if}

                {#if shown.polling_hz !== null || info.limits.polling_hz.length > 0}
                  <div class="setting">
                    <span class="label" id="poll-label">Polling rate</span>
                    {#if info.editable && info.limits.polling_hz.length > 0}
                      <div class="segmented mono" role="group" aria-labelledby="poll-label">
                        {#each info.limits.polling_hz as hz (hz)}
                          <button type="button" class:active={shown.polling_hz === hz} aria-pressed={shown.polling_hz === hz}
                            disabled={!!busy} onclick={() => edit((s) => (s.polling_hz = hz))}>{hz} Hz</button>
                        {/each}
                      </div>
                    {:else}
                      <span>{shown.polling_hz ? `${shown.polling_hz} Hz` : "not read"}</span>
                    {/if}
                  </div>
                {/if}

                {#each info.limits.options as choice (choice.id)}
                  <div class="setting">
                    <span class="label">{choice.label}</span>
                    {#if info.editable}
                      <select aria-label={choice.label} value={shown.options[choice.id]} disabled={!!busy}
                        onchange={(e) => edit((s) => (s.options[choice.id] = Number(e.currentTarget.value)))}>
                        {#each choice.values as [value, label] (value)}<option value={value}>{label}</option>{/each}
                      </select>
                    {:else}
                      <span>{optionLabel(choice.id, shown.options[choice.id])}</span>
                    {/if}
                  </div>
                {/each}
              </div>
            </Section>
          {/if}

          {#if shown.leds.length > 0}
            <Section title="Lighting">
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
                            <span class="small mono">{led.brightness} %</span>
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
            </Section>
          {/if}

          {#if info.blind.some((b) => !b.remembered)}
            <Section title={info.blind.some((b) => !b.remembered && b.kind.type !== "color") ? "Not saved in the device" : "Colour"}>
              <BlindSettings {info} onchange={(i) => (live = i)} />
            </Section>
          {/if}
          {#if info.blind.some((b) => b.remembered)}
            <Section title="Lighting effects">
              <BlindSettings {info} stored onchange={(i) => (live = i)} />
            </Section>
          {/if}

          {#if info.details?.length}
            <Section title="What PeriHub read">
              <dl>
                {#each info.details ?? [] as [label, value] (label)}
                  <dt>{label}</dt><dd>{value}</dd>
                {/each}
              </dl>
            </Section>
          {/if}
        </div>

        {#if hasRight}
          <div class="dev-col">
            {#if info.buttons.length > 0}
              <Section title="Buttons" meta="as read; not changed yet">
                <table>
                  <tbody>
                    {#each info.buttons as button (button.name)}
                      <tr><th>{button.name}</th><td>{button.action}</td></tr>
                    {/each}
                  </tbody>
                </table>
              </Section>
            {/if}
          </div>
        {/if}
      </div>

      {#if shown.key_colors?.length}
        <div class="wide">
          <Section title="Colours per key">
            <PerKeyColors colors={shown.key_colors} limits={info.limits.key_colors} editable={info.editable} disabled={!!busy}
              onchange={(i, color) => edit((s) => (s.key_colors![i] = color))}
              onfill={(color) => edit((s) => (s.key_colors = s.key_colors!.map(() => color)))} />
          </Section>
        </div>
      {/if}

      {#if shown.keys?.length && info.limits.keys}
        <div class="wide">
          <Section title="Keys">
            <KeyRemap keys={shown.keys} limits={info.limits.keys} editable={info.editable} disabled={!!busy}
              onchange={(i, action) => edit((s) => (s.keys![i] = action))} />
          </Section>
        </div>
      {/if}

      {#if info.editable}
        <ActionBar>
          {#if info.changes_stay}
            <NoteChip note="Experimental: every change is stored in the device, and undone after 15 seconds unless you keep it.">
              <b>Experimental.</b> PeriHub treats every change on this device as stored in its memory{#if info.blind.length > 0}{" "}(except what is sent on its own above, with the note
                written there){/if}: its protocol has no change that is
              known to last only until it is turned off. PeriHub asks for the No warranty box the first
              time, saves the settings first, reads them back after the change, and puts them back after 15 seconds unless
              you keep the change.
            </NoteChip>
          {:else}
            <NoteChip note="Experimental: Apply does not save to the device's memory, and is undone after 15 seconds unless you keep it.">
              <b>Experimental.</b> <b>Apply</b> sends the change without saving it to the device's memory: it should last
              until the device is turned off, but nobody has confirmed that on this device. PeriHub saves the settings first,
              reads them back after the change, and puts them back after 15 seconds unless you keep the change.
              {#if info.can_save}<b>Save to memory</b> also stores it in the device.{/if}
            </NoteChip>
          {/if}
          <span class="grow"></span>
          {#if changed}<span class="unsaved">Unsaved changes</span>{/if}
          <button disabled={!changed || !!busy || confirmKeep} onclick={() => (draft = null)}>Discard</button>
          {#if info.changes_stay}
            <button class="primary" disabled={!changed || !!busy || confirmKeep || readOnly.on} onclick={saveToMemory}>Save to memory…</button>
          {:else}
            <button class="primary" disabled={!changed || !!busy || confirmKeep || readOnly.on} onclick={() => send(false)}>Apply</button>
            {#if info.can_save}
              <button disabled={!!busy || confirmKeep || readOnly.on} onclick={saveToMemory}>Save to memory…</button>
            {/if}
          {/if}
        </ActionBar>
      {/if}
    {/if}
  {/if}
{:else if !connectError}
  <div class="notice info">The device is not connected.</div>
{/if}

<style>
  .kb {
    margin-bottom: 18px;
  }

  .pending {
    margin: -6px 0 14px;
  }

  .profile-bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 14px;
    padding: 8px 12px;
    margin-bottom: 18px;
    border-radius: var(--radius-sm);
    background: var(--panel);
    border: 1px solid var(--line);
  }

  .wide {
    padding-bottom: 28px;
  }

  .settings {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .setting {
    display: grid;
    grid-template-columns: minmax(110px, 30%) 1fr;
    align-items: center;
    gap: 8px 16px;
    padding: 8px 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }

  .label,
  dt,
  th {
    color: var(--muted);
    font-weight: normal;
    text-align: left;
  }

  .mono {
    font-family: "Cascadia Mono", "JetBrains Mono", ui-monospace, Consolas, monospace;
    font-variant-numeric: tabular-nums;
  }

  .segmented {
    justify-self: start;
    flex-wrap: wrap;
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 8px 16px;
    margin: 0;
    align-items: center;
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
    text-align: right;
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
    padding: 6px 0;
  }

  th {
    width: 35%;
  }

  tr + tr {
    border-top: 1px solid var(--line);
  }

  .led {
    display: flex;
    flex-wrap: wrap;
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

  .tiny {
    padding: 3px 10px;
    font-size: 13px;
    white-space: nowrap;
  }
</style>
