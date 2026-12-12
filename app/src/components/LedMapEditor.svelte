<script lang="ts">
  // Edits the LED map of a keyboard: which key is under each LED of its per-key lighting. The user picks an LED in the
  // grid, lights it alone on the keyboard (the same colours-per-key change as the page's other changes, behind
  // the same warning and undo) to see where it is, and clicks its key on the drawing above, or says it has none. The
  // map is kept as one of the user's own, or exported as a file or as text to send in an issue.
  import { api, errorText, type LedMap } from "../lib/api";
  import { copyText } from "../lib/clipboard";
  import { keyActionLabel } from "../lib/keys";
  import { capText } from "../lib/keyboardColors";
  import { FORM_FACTORS, formFactorLabel } from "../lib/keyboardFormFactor";
  import { advance, assignKey, flatKeys, ledKeyAction, mapForIssue, mapJson, namedCount, nextUnnamed, withKeys } from "../lib/ledMap";
  import { t } from "../lib/i18n/index.svelte";
  import ManualCopy from "./ManualCopy.svelte";

  interface Props {
    /** "vvvv:pppp": the map is picked for it when it is saved. */
    deviceKey: string;
    deviceName: string;
    /** The map being edited: a copy, nothing is kept until it is saved. */
    map: LedMap;
    /** The LED picked in the grid. */
    led: number;
    /** An LED can be lit alone: the keyboard may be changed and shows the colours per key. */
    canLight: boolean;
    disabled?: boolean;
    onlight: (led: number) => void;
    /** The map was kept and picked for the keyboard. */
    onsaved: () => void;
    oncancel: () => void;
  }

  let { deviceKey, deviceName, map = $bindable(), led = $bindable(), canLight, disabled = false, onlight, onsaved, oncancel }: Props = $props();

  const LAYOUTS: { id: LedMap["layout"]; label: string }[] = [
    { id: "ansi", label: "ANSI" },
    { id: "iso", label: "ISO" },
    { id: "jis", label: "JIS" },
    { id: "abnt", label: "ABNT2" },
    { id: "mixed", label: "ANSI + ISO" },
  ];

  const flat = $derived(flatKeys(map));
  const total = $derived(flat.length);
  const columns = $derived(map.columns);

  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  let manual = $state<string | null>(null);
  let pasting = $state(false);
  let pasted = $state("");
  let working = $state(false);

  const where = (i: number) => t("devices.perKey.position", { row: Math.floor(i / columns) + 1, column: (i % columns) + 1 });
  const keyName = (i: number) => {
    const action = ledKeyAction(flat[i]);
    return action ? keyActionLabel(action) : null;
  };
  const ledName = (i: number) => {
    const key = keyName(i);
    return key ? t("devices.perKey.named", { name: key, where: where(i) }) : t("devices.perKey.led", { n: i + 1, where: where(i) });
  };

  function set(key: 0 | "fn") {
    const next = assignKey(flat, led, key);
    map = withKeys(map, next);
    led = advance(next, led, key);
    message = error = null;
  }

  const move = (by: number) => (led = (led + by + total) % total);
  function jumpToUnnamed() {
    const next = nextUnnamed(flat, led);
    if (next !== null) led = next;
  }

  async function run(task: () => Promise<void>) {
    working = true;
    error = message = null;
    try {
      await task();
    } catch (e) {
      error = errorText(e);
    } finally {
      working = false;
    }
  }

  const snapshot = () => $state.snapshot(map) as LedMap;

  const save = () =>
    run(async () => {
      await api.ledMapSave(deviceKey, snapshot());
      onsaved();
    });

  const copy = () =>
    run(async () => {
      const text = mapForIssue(deviceKey, deviceName, await api.ledMapText(snapshot()));
      try {
        await copyText(text);
        manual = null;
        message = t("ledMap.copied");
      } catch (e) {
        error = errorText(e);
        manual = text;
      }
    });

  const exportFile = () =>
    run(async () => {
      if (await api.exportLedMap(snapshot())) message = t("ledMap.exported");
    });

  const importFile = () =>
    run(async () => {
      const loaded = await api.importLedMap();
      if (loaded) load(loaded);
    });

  const loadPasted = () =>
    run(async () => {
      load(await api.ledMapParse(mapJson(pasted)));
      pasted = "";
      pasting = false;
    });

  /** A map read from a file or text: into the editor to look at, not kept until it is saved. */
  function load(loaded: LedMap) {
    // Its id and controllers may be another keyboard's: it is kept as one of this user's maps, under a new id.
    map = { ...loaded, id: "", verified: false };
    led = 0;
    message = t("ledMap.loaded");
  }
</script>

<div class="editor col">
  <h3>{t("ledMap.editor.title")}</h3>
  <p class="small muted">{t("ledMap.editor.intro")}</p>

  <div class="row wrap fields">
    <label class="row">
      {t("ledMap.editor.name")}
      <input type="text" maxlength="80" bind:value={map.name} {disabled} />
    </label>
    <label class="row">
      {t("devices.layoutBar.size")}
      <select bind:value={map.size} {disabled}>
        {#each FORM_FACTORS as f (f)}<option value={f}>{formFactorLabel(f)}</option>{/each}
      </select>
    </label>
    <label class="row">
      {t("devices.layoutBar.shape")}
      <select bind:value={map.layout} {disabled}>
        {#each LAYOUTS as l (l.id)}<option value={l.id}>{l.label}</option>{/each}
      </select>
    </label>
  </div>

  <div class="grid-wrap">
    <div class="grid" role="group" aria-label={t("ledMap.editor.grid")} style:grid-template-columns="repeat({columns}, minmax(0, 1fr))">
      {#each flat as _, i (i)}
        {@const cap = capText(ledKeyAction(flat[i]))}
        <button type="button" class="cell" class:named={flat[i] !== 0} class:picked={i === led} aria-pressed={i === led}
          aria-label={ledName(i)} title={ledName(i)} {disabled} onclick={() => (led = i)}>
          {#if cap}<span class="cap" aria-hidden="true">{cap}</span>{/if}
        </button>
      {/each}
    </div>
  </div>
  <p class="small muted">{t("ledMap.editor.count", { count: namedCount(flat), total })}</p>

  <div class="col picked-led" aria-live="polite">
    <b>{ledName(led)}</b>
    <p class="small muted">{t("ledMap.editor.how")}</p>
    <div class="row wrap">
      <button type="button" class="tiny" {disabled} onclick={() => move(-1)}>{t("ledMap.editor.previous")}</button>
      <button type="button" class="tiny" {disabled} onclick={() => move(1)}>{t("ledMap.editor.next")}</button>
      <button type="button" class="tiny" {disabled} onclick={jumpToUnnamed}>{t("ledMap.editor.nextEmpty")}</button>
      <button type="button" class="tiny primary" disabled={disabled || !canLight} title={canLight ? t("ledMap.editor.lightTitle") : t("ledMap.editor.cannotLight")} onclick={() => onlight(led)}>{t("ledMap.editor.light")}</button>
      <button type="button" class="tiny" {disabled} onclick={() => set(0)}>{t("ledMap.editor.noKey")}</button>
      <button type="button" class="tiny" {disabled} onclick={() => set("fn")}>{t("ledMap.editor.fn")}</button>
    </div>
    {#if !canLight}<p class="small muted">{t("ledMap.editor.cannotLight")}</p>{/if}
  </div>

  <label class="col">
    {t("ledMap.editor.notes")}
    <textarea rows="2" maxlength="600" bind:value={map.notes} {disabled}></textarea>
  </label>

  <div class="row wrap">
    <button type="button" class="primary" disabled={disabled || working || !map.name.trim()} onclick={save}>{t("ledMap.editor.save")}</button>
    <button type="button" {disabled} onclick={oncancel}>{t("ledMap.editor.cancel")}</button>
    <span class="grow"></span>
    <button type="button" class="tiny" disabled={disabled || working} onclick={copy}>{t("ledMap.editor.copy")}</button>
    <button type="button" class="tiny" disabled={disabled || working} onclick={exportFile}>{t("ledMap.editor.export")}</button>
    <button type="button" class="tiny" disabled={disabled || working} onclick={importFile}>{t("ledMap.editor.import")}</button>
    <button type="button" class="tiny" aria-expanded={pasting} {disabled} onclick={() => (pasting = !pasting)}>{t("ledMap.editor.paste")}</button>
  </div>
  <p class="small muted">{t("ledMap.editor.sendHint")}</p>
  {#if pasting}
    <div class="col">
      <textarea rows="6" bind:value={pasted} placeholder={t("ledMap.editor.pasteHere")} aria-label={t("ledMap.editor.pasteHere")}></textarea>
      <div class="row"><button type="button" class="tiny" disabled={working || !pasted.trim()} onclick={loadPasted}>{t("ledMap.editor.load")}</button></div>
    </div>
  {/if}
  {#if message}<div class="notice ok" role="status">{message}</div>{/if}
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
  {#if manual}<ManualCopy text={manual} />{/if}
</div>

<style>
  .editor {
    gap: var(--space-2);
    padding: var(--space-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--panel);
  }

  h3 {
    margin: 0;
    font-size: 1rem;
  }

  .fields {
    gap: var(--space-2) var(--space-4);
    align-items: center;
  }

  .grid-wrap {
    overflow-x: auto;
    padding-bottom: 2px;
  }

  .grid {
    display: grid;
    gap: 3px;
    min-width: calc(21 * 28px);
    max-width: calc(21 * 38px);
  }

  .cell {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    aspect-ratio: 1;
    min-width: 0;
    padding: 1px;
    border: 1px dashed var(--line);
    border-radius: 4px;
    background: transparent;
    color: inherit;
    opacity: 0.55;
    overflow: hidden;
  }

  .cell.named {
    border-style: solid;
    opacity: 1;
  }

  .cell.picked {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
    opacity: 1;
  }

  .cap {
    font-size: 0.62rem;
    font-weight: 600;
    line-height: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    pointer-events: none;
  }

  .picked-led {
    gap: var(--space-1);
  }
</style>
