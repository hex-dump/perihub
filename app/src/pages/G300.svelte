<script lang="ts">
  // Logitech G300: its three profiles as stored in the mouse. A profile can be edited and saved, and
  // the save is undone unless it is kept.
  import { onDestroy } from "svelte";
  import {
    api, errorText, type G300Info, type G300Settings, type KeyInfo,
  } from "../lib/api";
  import { BUTTON_NAMES, action, colorName, describe } from "../lib/g300";
  import { g300Test } from "../lib/testReport";
  import Status from "../components/Status.svelte";
  import ExperimentalNotice from "../components/ExperimentalNotice.svelte";
  import DeviceTestReport from "../components/DeviceTestReport.svelte";
  import G300ProfileEditor from "../components/G300ProfileEditor.svelte";
  import KeepChangesDialog from "../components/KeepChangesDialog.svelte";
  import { readOnly } from "../lib/readOnly.svelte";
  import { MAX_PROFILE_NAME_LENGTH, profileName, setProfileName } from "../lib/profileNames.svelte";

  const G300_KEY = "046d:c246";

  interface Props {
    info: G300Info | null;
    error: string | null;
  }

  let { info: initial, error: connectError }: Props = $props();

  /** The mouse's buttons change the active profile and DPI level. */
  const LIVE_MS = 2000;

  let live = $state<G300Info | null>(null);
  const info = $derived(live ?? initial);
  // The mouse was unplugged or opened again: what was read before is old. A new status for another
  // device changes nothing here.
  const opened = $derived(initial ? (initial.editable ? "editable" : "read-only") : "gone");
  $effect(() => {
    void opened;
    live = null;
    editing = null;
    confirmKeep = false;
  });

  const timer = setInterval(() => {
    if (!initial || document.hidden) return;
    api.g300Info().then((i) => (live = i)).catch(() => {});
  }, LIVE_MS);
  onDestroy(() => clearInterval(timer));

  /** The profile being edited. */
  let editing = $state<number | null>(null);
  let renaming = $state<number | null>(null);
  let renameDraft = $state("");

  const focusInput = (node: HTMLInputElement) => {
    node.focus();
    node.select();
  };

  function startRename(number: number) {
    renaming = number;
    renameDraft = profileName(G300_KEY, number);
  }

  function commitRename(number: number) {
    if (renaming !== number) return;
    setProfileName(G300_KEY, number, renameDraft);
    renaming = null;
  }

  function cancelRename() {
    renaming = null;
  }
  /** A save waits to be kept or undone. */
  let confirmKeep = $state(false);
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  let keys = $state<KeyInfo[]>([]);

  api.keyCatalog().then((c) => (keys = c.targets)).catch(() => {});

  async function run(label: string, task: () => Promise<void>) {
    busy = label;
    error = message = null;
    try {
      await task();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  function save(number: number, settings: G300Settings) {
    return run("Saving to the mouse…", async () => {
      live = await api.g300Save(number, settings);
      editing = null;
      confirmKeep = true;
    });
  }

  async function keep() {
    confirmKeep = false;
    try {
      await api.g300KeepChanges();
      message = "Changes kept.";
    } catch (e) {
      error = `The save could not be kept: ${errorText(e)} PeriHub puts the backup back when a change is not kept, so check the device's current settings.`;
    }
  }

  function undo() {
    confirmKeep = false;
    return run("Putting the backup back…", async () => {
      live = await api.g300UndoLastWrite();
      message = "Changes undone: the backup is back on the mouse.";
    });
  }
</script>

<header class="page-head">
  <h1>Logitech G300</h1>
  {#if info && !info.editable}<Status kind="readonly" label="Read-only" chip />{/if}
</header>

{#if connectError && !info}<div class="notice error" role="alert">{connectError}</div>{/if}

{#if info?.editable}
  <div class="notice info">
    <b>Press Edit on a profile to change it.</b> PeriHub backs up the three profiles before every save, reads the save
    back and asks whether to keep it: without an answer the backup goes back after 15 seconds. Quit Logitech Gaming
    Software first, which keeps its own copy of the profiles. Saving was confirmed on a real G300; if something does
    not work on yours, please send a test report.
    <div class="row report">
      <DeviceTestReport fields={(version, system) => g300Test(info!, describe, version, system)} />
    </div>
  </div>
{:else if info}
  <ExperimentalNotice lead="Read-only:" summary="PeriHub shows the three profiles and changes nothing.">
    {#snippet actions()}
      <DeviceTestReport compact fields={(version, system) => g300Test(info!, describe, version, system)} />
    {/snippet}
    <b>Read-only.</b> PeriHub shows the three profiles stored in the G300 and changes nothing.
  </ExperimentalNotice>
  {#if info.pending_undo}
    <p class="small pending"><b>A save to this mouse was not kept</b> before PeriHub closed or the mouse was unplugged.</p>
  {/if}
{/if}
{#if confirmKeep}
  <KeepChangesDialog model="G300" checkText="move it, try the buttons and DPI you changed" onkeep={keep} onundo={undo} />
{/if}
{#if busy}<div class="notice info">{busy}</div>{/if}
{#if error}<div class="notice error" role="alert">{error}</div>{/if}
{#if message}<div class="notice ok">{message}</div>{/if}

{#if info}

  <div class="profiles">
    {#each info.profiles as profile (profile.number)}
      {@const active = profile.number === info.active_profile}
      {@const customName = profileName(G300_KEY, profile.number)}
      <section class="card" class:active>
        <h2>
          Profile {profile.number}
          {#if customName}<span class="custom-name">— {customName}</span>{/if}
          {#if active}<Status kind="ok" label="Active" chip title="The profile the mouse is using now" />{/if}
          <button
            class="tiny ghost"
            disabled={!!busy}
            onclick={() => startRename(profile.number)}
            aria-label={customName ? `Rename Profile ${profile.number}` : `Name Profile ${profile.number}`}
            title="Name this profile in PeriHub (kept in the app only, not saved to the mouse)"
          >
            {customName ? "Rename" : "Name"}
          </button>
          {#if info.editable && editing === null}
            <button class="tiny edit" disabled={!!busy || confirmKeep || readOnly.on} onclick={() => (editing = profile.number)}>Edit</button>
          {/if}
        </h2>
        {#if renaming === profile.number}
          <form class="rename-form" onsubmit={(e) => { e.preventDefault(); commitRename(profile.number); }}>
            <input
              type="text"
              class="rename-input"
              aria-label={`Name for Profile ${profile.number}`}
              placeholder="Profile name"
              maxlength={MAX_PROFILE_NAME_LENGTH}
              bind:value={renameDraft}
              use:focusInput
              onkeydown={(e) => { if (e.key === "Escape") { e.preventDefault(); cancelRename(); } }}
              onblur={() => commitRename(profile.number)}
            />
          </form>
        {/if}
        {#if editing === profile.number}
          <G300ProfileEditor {profile} {keys} names={BUTTON_NAMES} describe={action} busy={!!busy}
            onsave={(settings) => save(profile.number, settings)} oncancel={() => (editing = null)} />
        {:else}
        <dl>
          <dt>Light</dt>
          <dd><span class="swatch" style:background={profile.color}></span>{colorName(profile.color)}</dd>
          <dt>Report rate</dt>
          <dd>{profile.report_rate_hz ? `${profile.report_rate_hz} Hz` : "unknown"}</dd>
          <dt>DPI levels</dt>
          <dd>
            {#each profile.dpi_levels as dpi, i (i)}
              <span class="level" class:current={active && i === info.active_level}>
                {dpi}{#if i === profile.default_level}<span title="Default level">*</span>{/if}
              </span>
            {/each}
          </dd>
          <dt>DPI shift</dt>
          <dd>{profile.shift_dpi ? `${profile.shift_dpi} DPI` : "Off"}</dd>
        </dl>
        <table>
          <tbody>
            {#each profile.buttons as button, i (i)}
              <tr><th>{BUTTON_NAMES[i]}</th><td>{action(button)}</td></tr>
            {/each}
          </tbody>
        </table>
        {/if}
      </section>
    {/each}
  </div>
  <p class="small muted">* default DPI level. The highlighted level is the one in use.</p>
{:else if !connectError}
  <div class="notice info">The G300 is not connected.</div>
{/if}

<style>

  .pending {
    margin-bottom: 14px;
  }

  .edit {
    margin-left: auto;
  }

  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 12px;
    font-size: 1rem;
  }

  .report {
    margin-top: 10px;
  }

  .profiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 16px;
    margin-top: 16px;
  }

  .card.active {
    border-color: var(--line-strong);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0 0 12px;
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

  .swatch {
    display: inline-block;
    width: 12px;
    height: 12px;
    margin-right: 6px;
    border-radius: 3px;
    border: 1px solid var(--line-strong);
    vertical-align: -1px;
  }

  .level {
    margin-right: 8px;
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
    padding: 3px 0;
  }

  th {
    width: 45%;
  }

  .custom-name {
    font-size: 14px;
    font-weight: 500;
    color: var(--accent);
  }

  .rename-form {
    margin-bottom: 10px;
  }

  .rename-input {
    width: 100%;
    padding: 4px 8px;
    font-size: 13px;
  }
</style>
