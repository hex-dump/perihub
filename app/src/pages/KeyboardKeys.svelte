<script lang="ts">
  import { onMount } from "svelte";
  import {
    api, errorText, type KeyBinding, type KeyCatalog, type KeyChange, type Keymap, type Macro, type SoftMacrosInfo,
    type SoftwareMacro,
  } from "../lib/api";
  import { bindingLabel, capLabel, keyLabel, type KeyCap } from "../lib/keys";
  import { softSummary } from "../lib/macros";
  import { APEX_3_TKL, keyboardLayout } from "../lib/keyboardLayout.svelte";
  import ConfirmButton from "../components/ConfirmButton.svelte";
  import ActionBar from "../components/ActionBar.svelte";
  import More from "../components/More.svelte";
  import { keymapRestoreMessage } from "../lib/backups";
  import KeyAccessPermission from "../components/KeyAccessPermission.svelte";
  import SoftMacros from "../components/SoftMacros.svelte";
  import { readOnly } from "../lib/readOnly.svelte";
  import { watchUnsaved } from "../lib/unsaved.svelte";
  import { t, type MessageKey } from "../lib/i18n/index.svelte";

  interface Props {
    selected?: number | null;
    onhelpers?: (helpers: {
      keyClass: (cap: KeyCap) => string;
      keySub: (cap: KeyCap) => string;
      keyRemappable: (cap: KeyCap) => boolean;
      busy: boolean;
    }) => void;
  }

  let { selected = $bindable<number | null>(null), onhelpers }: Props = $props();

  /** The shape and legends shown (Keyboard.svelte shows where they come from, and lets the user change them). */
  const layout = $derived(keyboardLayout(APEX_3_TKL, null));
  const keyText = (usage: number) => keyLabel(usage, layout.legends);

  const STEELSERIES_KEY = 0xf0;
  // Factory functions of the SteelSeries layer (same as perihub-core/src/apex/keys.rs).
  const FACTORY_FUNCTIONS: Record<number, KeyBinding> = {
    0x42: { type: "function", code: 1, param: 0 },
    0x43: { type: "function", code: 2, param: 1 },
    0x44: { type: "function", code: 3, param: 1 },
    0x45: { type: "function", code: 4, param: 1 },
    0xe3: { type: "function", code: 5, param: 0 },
  };

  let catalog = $state<KeyCatalog | null>(null);
  let keymap = $state<Keymap | null>(null);
  let layer = $state<0 | 1>(0);
  /** Unsaved changes, per layer: usage → new function. */
  let drafts = $state<[Record<number, KeyBinding>, Record<number, KeyBinding>]>([{}, {}]);
  let busy = $state<string | null>(t("devices.keys.reading"));
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  /** Macros run by PeriHub, which a key can start. */
  let soft = $state<SoftMacrosInfo | null>(null);
  /** Macro run by PeriHub open in the editor, and the key it is for. */
  let editingSoft = $state<{ macro: SoftwareMacro; layer: 0 | 1; usage: number } | null>(null);
  const EMPTY_MACRO: Macro = { kind: "once", press: [], release: [] };

  const refreshSoft = () => api.softMacros().then((i) => (soft = i), () => {});

  onMount(() => {
    // Wait briefly so KeyboardLighting finishes its initial readBrightness before reading the keymap over HID.
    const initTimer = setTimeout(async () => {
      try {
        [catalog, keymap] = await Promise.all([api.keyCatalog(), api.keymap()]);
      } catch (e) {
        error = errorText(e);
      } finally {
        busy = null;
      }
    }, 350);
    refreshSoft();
    // Which macros are running, while the window is in front.
    const timer = setInterval(() => document.hasFocus() && refreshSoft(), 2000);
    return () => {
      clearTimeout(initTimer);
      clearInterval(timer);
    };
  });

  /** The macro run by PeriHub that a key with this function starts. */
  function macroOf(binding: KeyBinding | undefined): SoftwareMacro | undefined {
    return binding?.type === "key" ? soft?.macros.find((m) => m.key === binding.usage) : undefined;
  }

  function label(binding: KeyBinding | undefined): string {
    const m = macroOf(binding);
    return m ? t("devices.keys.macro", { name: m.name }) : bindingLabel(binding, layout.legends);
  }

  const keyName = (l: number, usage: number) => (l === 1 ? t("devices.keys.withSteelSeries", { key: keyText(usage) }) : keyText(usage));

  function factory(l: number, usage: number): KeyBinding {
    if (l === 0) return { type: "key", usage };
    return FACTORY_FUNCTIONS[usage] ?? { type: "none" };
  }

  const same = (a: KeyBinding | undefined, b: KeyBinding | undefined) => JSON.stringify(a) === JSON.stringify(b);

  function saved(l: number, usage: number): KeyBinding | undefined {
    if (!keymap) return undefined;
    return (l === 0 ? keymap.normal : keymap.steelseries)[usage];
  }

  function current(l: number, usage: number): KeyBinding | undefined {
    return drafts[l][usage] ?? saved(l, usage);
  }

  function remappable(cap: KeyCap): boolean {
    return !cap.locked && cap.usage !== STEELSERIES_KEY && !!catalog?.sources.includes(cap.usage);
  }

  function setBinding(usage: number, binding: KeyBinding, l: 0 | 1 = layer) {
    const next = { ...drafts[l] };
    if (same(binding, saved(l, usage))) delete next[usage];
    else next[usage] = binding;
    drafts[l] = next;
  }

  function onTarget(event: Event) {
    if (selected === null) return;
    const select = event.target as HTMLSelectElement;
    const value = select.value;
    if (value === "") return;
    if (value === "soft:new") {
      // The key gets the macro's key once the macro is saved.
      select.value = selectedValue;
      editingSoft = { macro: { key: 0, name: keyName(layer, selected), mode: { type: "once" }, steps: [] }, layer, usage: selected };
    } else if (value.startsWith("soft:")) {
      setBinding(selected, { type: "key", usage: Number(value.slice(5)) });
    } else {
      setBinding(selected, value === "factory" ? factory(layer, selected) : { type: "key", usage: Number(value) });
    }
  }

  async function saveSoft(item: SoftwareMacro) {
    if (!editingSoft) return;
    const { layer: l, usage } = editingSoft;
    error = null;
    try {
      const savedMacro = await api.saveSoftMacro(item);
      setBinding(usage, { type: "key", usage: savedMacro.key }, l);
      editingSoft = null;
      await refreshSoft();
    } catch (e) {
      error = errorText(e);
    }
  }

  const pending = $derived(
    drafts.flatMap((d, l) =>
      Object.entries(d).map(([usage, binding]): KeyChange => ({ layer: l, source: Number(usage), binding })),
    ),
  );
  watchUnsaved(() => pending.length > 0);

  async function save() {
    busy = t("devices.keys.saving");
    error = message = null;
    try {
      keymap = await api.applyKeymap(pending);
      drafts = [{}, {}];
      message = t("devices.keys.saved");
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function resetAll() {
    busy = t("devices.keys.restoringFactory");
    error = message = null;
    try {
      keymap = await api.resetKeymap();
      drafts = [{}, {}];
      message = t("devices.keys.factoryBack");
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  let showBackups = $state(false);

  async function restoreBackup(id: string) {
    busy = t("devices.keys.restoringBackup");
    error = message = null;
    try {
      const restored = await api.restoreKeyboardBackup(id);
      keymap = restored.keymap;
      drafts = [{}, {}];
      message = keymapRestoreMessage(restored.keys);
      showBackups = false;
    } finally {
      busy = null;
    }
  }

  type Group = { id: MessageKey; name: string; keys: { usage: number; label: string }[] };
  const groups = $derived.by((): Group[] => {
    if (!catalog) return [];
    const ranges: [MessageKey, (u: number) => boolean][] = [
      ["devices.keys.group.letters", (u) => u >= 0x04 && u <= 0x1d],
      ["devices.keys.group.numbers", (u) => (u >= 0x1e && u <= 0x38 && ![0x28, 0x29, 0x2a, 0x2b, 0x2c].includes(u)) || u === 0x64],
      ["devices.keys.group.special", (u) => [0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x39, 0x65].includes(u)],
      ["devices.keys.group.function", (u) => (u >= 0x3a && u <= 0x45) || (u >= 0x68 && u <= 0x73)],
      ["devices.keys.group.navigation", (u) => u >= 0x46 && u <= 0x52],
      ["devices.keys.group.modifiers", (u) => u >= 0xe0 && u <= 0xe7],
      ["devices.keys.group.numpad", (u) => (u >= 0x53 && u <= 0x63) || u === 0x67 || u === 0x85],
      ["devices.keys.group.international", (u) => u >= 0x87 && u <= 0x91],
    ];
    return ranges.map(([id, test]) => ({
      id,
      name: t(id),
      keys: catalog!.targets.filter((k) => test(k.usage)).map((k) => ({ usage: k.usage, label: keyText(k.usage) })),
    }));
  });

  function capClass(cap: KeyCap): string {
    if (!remappable(cap)) return "locked";
    const binding = current(layer, cap.usage);
    if (drafts[layer][cap.usage]) return "draft";
    if (!same(binding, factory(layer, cap.usage))) return "custom";
    return "";
  }

  function capSub(cap: KeyCap): string {
    const binding = current(layer, cap.usage);
    if (layer === 0) return binding && !same(binding, factory(0, cap.usage)) ? t("devices.keys.arrow", { label: label(binding) }) : "";
    return label(binding);
  }

  const selectedBinding = $derived(selected === null ? undefined : current(layer, selected));
  const selectedMacro = $derived(macroOf(selectedBinding));
  const selectedValue = $derived(
    selectedMacro ? `soft:${selectedMacro.key}` : selectedBinding?.type === "key" ? String(selectedBinding.usage) : "",
  );
  $effect(() => {
    void keymap;
    void drafts;
    void layer;
    void catalog;
    void soft;
    onhelpers?.({
      keyClass: capClass,
      keySub: capSub,
      keyRemappable: remappable,
      busy: !!busy,
    });
  });
</script>

<div class="col gap">
  <div class="row">
    <div class="segmented">
      <button class:active={layer === 0} onclick={() => (layer = 0)}>{t("devices.keys.normal")}</button>
      <button class:active={layer === 1} onclick={() => (layer = 1)}>{t("devices.keys.withKey")}</button>
    </div>
    <span class="muted small grow">
      {layer === 0
        ? t("devices.keys.normalHelp")
        : t("devices.keys.layerHelp")}
    </span>
  </div>

  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
  {#if message}<div class="notice ok">{message}</div>{/if}
  {#if busy}<p class="loading">{busy}</p>{/if}

  {#if keymap}
    <div class="row legend small muted">
      <span><i class="custom"></i> {t("devices.keys.customized")}</span>
      <span><i class="draft"></i> {t("devices.keys.notSavedYet")}</span>
      <span><i class="locked"></i> {t("devices.keys.notRemappable")}</span>
    </div>

    <div class="card row editor">
      {#if selected === null}
        <span class="muted">{t("devices.keys.select")}</span>
      {:else}
        <div class="col tight">
          <span class="small muted">{t("devices.keys.key")}</span>
          <strong>{capLabel(selected, layout.legends, layout.physical)}{layer === 1 ? t("devices.keys.withSteelSeriesSuffix") : ""}</strong>
        </div>
        <div class="col tight">
          <span class="small muted">{t("devices.keys.function")}</span>
          <strong>{selectedBinding?.type === "none" ? t("devices.keys.sameWithout") : label(selectedBinding) || t("devices.keys.noEffect")}</strong>
          {#if selectedMacro}<span class="small muted">{t("devices.keys.macroSends", { summary: softSummary(selectedMacro), key: keyText(selectedMacro.key) })}</span>{/if}
        </div>
        <label class="field grow">
          {t("devices.keys.newFunction")}
          <select value={selectedValue} onchange={onTarget}>
            <option value="" disabled>{t("devices.keys.choose")}</option>
            <option value="factory">{t("devices.keys.factoryDefault")}</option>
            {#if soft}
              <optgroup label={t("devices.keys.softGroup")}>
                {#each soft.macros as m (m.key)}
                  <option value="soft:{m.key}">{m.name}</option>
                {/each}
                {#if soft.free_keys.length}<option value="soft:new">{t("devices.keys.newMacro")}</option>{/if}
              </optgroup>
            {/if}
            {#each groups as group (group.id)}
              <optgroup label={group.name}>
                {#each group.keys as key (key.usage)}
                  <option value={String(key.usage)}>{key.label}</option>
                {/each}
              </optgroup>
            {/each}
          </select>
        </label>
        {#if selectedMacro && soft && selected !== null}
          <button
            onclick={() =>
              selectedMacro && selected !== null &&
              (editingSoft = { macro: JSON.parse(JSON.stringify(selectedMacro)), layer, usage: selected })}
          >
            {t("devices.keys.editMacro")}
          </button>
        {/if}
      {/if}
    </div>

    {#if selectedMacro && selected !== null}
      {#if layer === 0}
        <div class="notice info">
          {t("devices.keys.noLongerTypes", { key: capLabel(selected, layout.legends, layout.physical) })}
        </div>
      {/if}
      <KeyAccessPermission
        title={t("devices.keys.permission")}
        ongranted={refreshSoft}
      />
    {/if}

    <More>{t("devices.keys.storedNote")}</More>
    {#if soft}<SoftMacros info={soft} onchange={refreshSoft} />{/if}

    <ActionBar>
      <ConfirmButton class="danger" disabled={!!busy || readOnly.on} onconfirm={resetAll} confirmLabel={t("devices.keys.resetConfirm")}>
        {t("devices.keys.resetAll")}
      </ConfirmButton>
      <button disabled={!!busy} onclick={() => (showBackups = true)}>{t("devices.keys.backups")}</button>
      <div class="grow"></div>
      {#if pending.length}
        <span class="muted small">{t("devices.keys.unsaved", { count: pending.length })}</span>
        <button disabled={!!busy} onclick={() => (drafts = [{}, {}])}>{t("devices.keys.discard")}</button>
      {/if}
      <button class="primary" disabled={!pending.length || !!busy || readOnly.on} onclick={save}
        title={t("devices.keys.saveTitle")}>{t("devices.keys.save")}</button>
    </ActionBar>
  {/if}
</div>

<!-- The dialogs are loaded when first opened. -->
{#if showBackups}
  {#await import("../components/BackupsDialog.svelte") then { default: BackupsDialog }}
    <BackupsDialog device="Apex 3 TKL" load={api.keyboardBackups} restore={restoreBackup} onclose={() => (showBackups = false)} />
  {/await}
{/if}

{#if editingSoft}
  {#await import("../components/MacroEditor.svelte") then { default: MacroEditor }}
    <MacroEditor content={EMPTY_MACRO} soft={editingSoft.macro} onsavesoft={saveSoft} keys={catalog?.targets ?? []}
      button={keyName(editingSoft.layer, editingSoft.usage)} keyboard onsave={() => {}} oncancel={() => (editingSoft = null)} />
  {/await}
{/if}

<style>
  .gap {
    gap: 16px;
  }

  .tight {
    gap: 2px;
  }

  .legend {
    gap: 18px;
  }

  .legend i {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 3px;
    margin-right: 4px;
    border: 1px solid;
  }

  /* The same marks as on the drawn keys: a corner flag for remapped, a dashed edge for not saved yet. */
  .legend i.custom { border-color: var(--line-strong); background: linear-gradient(315deg, var(--ok) 0 38%, var(--panel-3) 38%); }
  .legend i.draft { border: 1.5px dashed var(--warn); background: var(--panel-3); }
  .legend i.locked { opacity: 0.42; border-color: var(--line-strong); background: var(--panel-2); }

  .editor {
    gap: 28px;
    min-height: 72px;
  }

  .editor select {
    max-width: 320px;
  }
</style>
