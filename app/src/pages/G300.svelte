<script lang="ts">
  // Logitech G300: its three profiles as stored in the mouse. A profile can be edited and saved, and
  // the save is undone unless it is kept.
  import { onDestroy } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import {
    api, errorText, type G300Info, type G300Settings, type KeyInfo,
  } from "../lib/api";
  import { buttonNames, action, colorName, describe } from "../lib/g300";
  import { g300Test } from "../lib/testReport";
  import Back from "../components/Back.svelte";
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
    return run(t("mouse.g300.saving"), async () => {
      live = await api.g300Save(number, settings);
      editing = null;
      confirmKeep = true;
    });
  }

  async function keep() {
    confirmKeep = false;
    try {
      if (await api.g300KeepChanges()) {
        message = t("mouse.g300.kept");
        return;
      }
      await run(t("mouse.page.readingProfiles"), async () => {
        live = await api.g300Info();
      });
      error = [t("dialogs.keep.late"), error].filter(Boolean).join(" ");
    } catch (e) {
      error = t("mouse.page.keepFailed", { error: errorText(e) });
    }
  }

  function undo() {
    confirmKeep = false;
    return run(t("mouse.page.puttingBack"), async () => {
      live = await api.g300UndoLastWrite();
      message = t("mouse.page.undone");
    });
  }
</script>

<header class="page-head">
  <Back />
  <h1>{t("mouse.g300.title")}</h1>
  {#if info && !info.editable}<Status kind="readonly" label={t("mouse.page.readOnly")} chip />{/if}
</header>

{#if connectError && !info}<div class="notice error" role="alert">{connectError}</div>{/if}

{#if info?.editable}
  <div class="notice info">
    <b>{t("mouse.g300.edit.title")}</b> {t("mouse.g300.edit.body")}
    <div class="row report">
      <DeviceTestReport fields={(version, system) => g300Test(info!, describe, version, system)} />
    </div>
  </div>
{:else if info}
  <ExperimentalNotice lead={t("mouse.page.roLead")} summary={t("mouse.g300.ro.summary")}>
    {#snippet actions()}
      <DeviceTestReport compact fields={(version, system) => g300Test(info!, describe, version, system)} />
    {/snippet}
    <b>{t("mouse.page.ro.title")}</b> {t("mouse.g300.ro.body")}
  </ExperimentalNotice>
  {#if info.pending_undo}
    <p class="small pending"><b>{t("mouse.page.pendingUndo.title")}</b> {t("mouse.g300.pending")}</p>
  {/if}
{/if}
{#if confirmKeep}
  <KeepChangesDialog model="G300" checkText={t("mouse.g300.checkText")} onkeep={keep} onundo={undo} />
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
          {t("mouse.page.profileN", { n: profile.number })}
          {#if customName}<span class="custom-name">— {customName}</span>{/if}
          {#if active}<Status kind="ok" label={t("mouse.page.active")} chip title={t("mouse.page.activeTitle")} />{/if}
          <button
            class="tiny ghost"
            disabled={!!busy}
            onclick={() => startRename(profile.number)}
            aria-label={customName ? t("mouse.g300.renameAria", { n: profile.number }) : t("mouse.g300.nameAria", { n: profile.number })}
            title={t("mouse.g300.nameTitle")}
          >
            {customName ? t("mouse.g300.rename") : t("mouse.g300.name")}
          </button>
          {#if info.editable && editing === null}
            <button class="tiny edit" disabled={!!busy || confirmKeep || readOnly.on} onclick={() => (editing = profile.number)}>{t("mouse.g300.editBtn")}</button>
          {/if}
        </h2>
        {#if renaming === profile.number}
          <form class="rename-form" onsubmit={(e) => { e.preventDefault(); commitRename(profile.number); }}>
            <input
              type="text"
              class="rename-input"
              aria-label={t("mouse.page.nameAria", { n: profile.number })}
              placeholder={t("mouse.g300.profileName")}
              maxlength={MAX_PROFILE_NAME_LENGTH}
              bind:value={renameDraft}
              use:focusInput
              onkeydown={(e) => { if (e.key === "Escape") { e.preventDefault(); cancelRename(); } }}
              onblur={() => commitRename(profile.number)}
            />
          </form>
        {/if}
        {#if editing === profile.number}
          <G300ProfileEditor {profile} {keys} names={buttonNames()} describe={action} busy={!!busy}
            onsave={(settings) => save(profile.number, settings)} oncancel={() => (editing = null)} />
        {:else}
        <dl>
          <dt>{t("mouse.g300.light")}</dt>
          <dd><span class="swatch" style:background={profile.color}></span>{colorName(profile.color)}</dd>
          <dt>{t("mouse.g300.reportRate")}</dt>
          <dd>{profile.report_rate_hz ? `${profile.report_rate_hz} Hz` : t("mouse.g300.unknown")}</dd>
          <dt>{t("mouse.perf.dpiLevels")}</dt>
          <dd>
            {#each profile.dpi_levels as dpi, i (i)}
              <span class="level" class:current={active && i === info.active_level}>
                {dpi}{#if i === profile.default_level}<span title={t("mouse.g300.defaultLevel")}>*</span>{/if}
              </span>
            {/each}
          </dd>
          <dt>{t("mouse.g300.dpiShift")}</dt>
          <dd>{profile.shift_dpi ? t("mouse.g300.shiftValue", { dpi: profile.shift_dpi }) : t("mouse.color.off")}</dd>
        </dl>
        <table>
          <tbody>
            {#each profile.buttons as button, i (i)}
              <tr><th>{buttonNames()[i]}</th><td>{action(button)}</td></tr>
            {/each}
          </tbody>
        </table>
        {/if}
      </section>
    {/each}
  </div>
  <p class="small muted">{t("mouse.g300.legend")}</p>
{:else if !connectError}
  <div class="notice info">{t("mouse.g300.notConnected")}</div>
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
