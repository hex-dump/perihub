<script lang="ts">
  import { t } from "../lib/i18n/index.svelte";
  import { api, errorText, type ButtonAction, type KeyInfo, type Macro, type SoftwareMacro } from "../lib/api";
  import { COMMANDS, commandOf, CONSUMER_KEYS, keyLabel, MODIFIERS, MOUSE_CLICKS, SPECIAL_FUNCTIONS } from "../lib/keys";
  import Icon from "./Icon.svelte";
  import { macroSummary, recordedStep, softSummary, type MacroSource } from "../lib/macros";

  interface Props {
    action: ButtonAction;
    keys: KeyInfo[];
    /** Name of the button, for the macro editor. */
    name: string;
    /** Macros on other buttons, to start from. */
    library?: MacroSource[];
    /** Bytes free for new macros in the mouse. */
    macroSpace?: number;
    /** Macros run by PeriHub, and what to do after one is saved. */
    softMacros?: SoftwareMacro[];
    onsoftsaved?: () => void;
    allowDisabledHint?: boolean;
    /** What every button of the layer does, to show who has a function already. */
    assigned?: { name: string; action: ButtonAction }[];
    /** A function is being dragged out of the list, or no longer is. */
    ondrag?: (action: ButtonAction | null) => void;
    onchange: (action: ButtonAction) => void;
  }

  let {
    action, keys, name, library = [], macroSpace, softMacros = [], onsoftsaved, allowDisabledHint = false, assigned = [], ondrag, onchange,
  }: Props = $props();
  /** Macro open in the editor. */
  let editing = $state<Macro | null>(null);
  /** Macro run by PeriHub open in the editor. */
  let editingSoft = $state<SoftwareMacro | null>(null);
  let softError = $state<string | null>(null);
  const EMPTY: Macro = { kind: "once", press: [], release: [] };

  /** The macro run by PeriHub that this button starts: it sends that macro's key, without modifiers. */
  const soft = $derived(
    action.type === "key" && action.modifiers === 0 ? softMacros.find((m) => m.key === action.key) : undefined,
  );

  interface Choice { label: string; on: boolean; action: ButtonAction; keys?: string; window?: boolean }

  const commands = $derived<Choice[]>(
    COMMANDS.flatMap((c) => {
      const key = keys.find((k) => (c.usage ? k.usage === c.usage : keyLabel(k.usage) === c.letter));
      return key ? [{ label: c.label, window: c.window, keys: [...names(c.modifiers), keyLabel(key.usage)].join(" + "), on: action.type === "key" && !soft && commandOf(action.modifiers, action.key) === c,
        action: { type: "key", modifiers: c.modifiers, key: key.usage } }] : [];
    }),
  );
  const media = $derived<Choice[]>(CONSUMER_KEYS.map((c) => ({ label: c.label, on: action.type === "consumer" && action.usage === c.usage, action: { type: "consumer", usage: c.usage } })));
  const clicks = $derived<Choice[]>(MOUSE_CLICKS.map((c) => ({ label: c.label, on: action.type === "mouse" && action.button === c.button, action: { type: "mouse", button: c.button } })));
  const functions = $derived<Choice[]>([...SPECIAL_FUNCTIONS.map((f): Choice => ({ label: f.label, on: action.type === "special" && action.function === f.value, action: { type: "special", function: f.value } })),
    { label: t("mouse.action.disabled"), on: action.type === "disabled", action: { type: "disabled" } }]);
  const softChoices = $derived<Choice[]>(softMacros.map((m) => ({ label: `${m.name}: ${softSummary(m)}`, on: soft === m, action: { type: "key", modifiers: 0, key: m.key } })));
  const macroChoices = $derived<Choice[]>(library.map((m) => ({ label: macroSummary(m.content),
    on: action.type === "macro" && JSON.stringify(action.content) === JSON.stringify(m.content), action: { type: "macro", sector: 0, offset: 0, content: m.content } })));

  /** The keys in the groups of a keyboard: letters, digits, signs, editing and arrows, F keys, keypad, the rest. */
  const keyGroup = (u: number) =>
    u <= 0x1d ? 0 : u <= 0x27 ? 1 : (u >= 0x2d && u <= 0x38) || u === 0x64 ? 2 : u <= 0x39 || (u >= 0x46 && u <= 0x52) || u === 0x65 ? 3
      : u <= 0x45 || (u >= 0x68 && u <= 0x73) ? 4 : u <= 0x63 ? 5 : 6;
  const keyChoice = (u: number): Choice => ({ label: keyLabel(u), on: action.type === "key" && !soft && action.key === u,
    action: { type: "key", modifiers: action.type === "key" && !soft ? action.modifiers : 0, key: u } });
  const keyGroups = $derived([0, 1, 2, 3, 4, 5, 6].map((g) => keys.filter((k) => keyGroup(k.usage) === g).map((k) => keyChoice(k.usage))).filter((g) => g.length));

  type Tab = "command" | "key" | "macro" | "system";
  const TABS: { id: Tab; label: string }[] = [
    { id: "command", get label() { return t("mouse.action.commands"); } },
    { id: "key", get label() { return t("mouse.assign.keys"); } },
    { id: "macro", get label() { return t("mouse.assign.macros"); } },
    { id: "system", get label() { return t("mouse.assign.system"); } },
  ];
  /** The tab with the button's own function, until another is opened. Opening one changes nothing. */
  let opened = $state<Tab | null>(null);
  const tab = $derived<Tab>(
    opened ?? (soft || action.type === "macro" ? "macro" : ["mouse", "special", "consumer"].includes(action.type) || (action.type === "key" && commandOf(action.modifiers, action.key)?.window) ? "system"
      : action.type === "key" && !commandOf(action.modifiers, action.key) ? "key" : "command"),
  );

  /** The buttons that have a function already. */
  const usedBy = (a: ButtonAction) => a.type === "disabled" ? "" : assigned.filter(({ action: b }) =>
    a.type === "macro" && b.type === "macro" ? JSON.stringify(a.content) === JSON.stringify(b.content)
      : Object.entries(a).every(([k, v]) => (b as Record<string, unknown>)[k] === v)).map((b) => b.name).join(", ");

  let query = $state("");
  const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const found = $derived(
    [...commands, ...clicks, ...functions, ...media, ...softChoices, ...macroChoices, ...keyGroups.flat()]
      .filter((c) => plain(`${c.keys ?? ""} ${c.label}`).includes(plain(query.trim()))),
  );

  /** Waiting for the key or combination to assign. */
  let capturing = $state(false);
  let held = $state(0);
  // Windows sends Alt Gr as Ctrl + Alt.
  const modifiersOf = (e: KeyboardEvent) =>
    (e.getModifierState("AltGraph") ? 0x40 : (e.ctrlKey ? 0x01 : 0) | (e.altKey ? 0x04 : 0)) | (e.shiftKey ? 0x02 : 0) | (e.metaKey ? 0x08 : 0);
  function onkey(e: KeyboardEvent) {
    if (!capturing) return;
    e.preventDefault();
    e.stopPropagation();
    held = modifiersOf(e);
    if (e.type !== "keydown") return;
    const step = recordedStep(e.code, true);
    if (!step || !("key" in step) || !keys.some((k) => k.usage === step.key)) return;
    capturing = false;
    onchange({ type: "key", modifiers: held, key: step.key });
  }
  const combo = $derived(
    capturing ? names(held) : action.type === "key" && !soft ? [...names(action.modifiers), keyLabel(action.key)] : [],
  );
  function names(modifiers: number) {
    return MODIFIERS.filter((m) => modifiers & m.bit).map((m) => m.label);
  }

  function toggleModifier(bit: number, on: boolean) {
    if (action.type !== "key") return;
    onchange({ ...action, modifiers: on ? action.modifiers | bit : action.modifiers & ~bit });
  }

  function saveMacro(content: Macro) {
    opened = null;
    // A changed macro keeps its old address: saving the profile writes it to free memory.
    const at = action.type === "macro" ? { sector: action.sector, offset: action.offset } : { sector: 0, offset: 0 };
    onchange({ type: "macro", ...at, content });
    editing = null;
  }

  function cancelMacro() {
    editing = editingSoft = null;
  }

  async function saveSoft(item: SoftwareMacro) {
    softError = null;
    try {
      const saved = await api.saveSoftMacro(item);
      onchange({ type: "key", modifiers: 0, key: saved.key });
      editingSoft = opened = null;
      onsoftsaved?.();
    } catch (e) {
      softError = errorText(e);
    }
  }

  function choose(c: Choice) {
    query = "";
    opened = null;
    onchange(c.action);
  }
</script>

{#if action.type === "raw"}<p class="muted small">{t("mouse.action.foreign")}</p>{/if}
{#snippet choice(c: Choice)}
  <button class="choice" class:on={c.on} aria-pressed={c.on} draggable={ondrag ? "true" : undefined}
    ondragstart={(e) => { e.dataTransfer?.setData("text/plain", c.label); ondrag?.(c.action); }} ondragend={() => ondrag?.(null)}
    onclick={() => choose(c)}>{c.label}</button>
{/snippet}
{#snippet choices(list: Choice[])}
  <div class="rows">
    {#each list as c, i (i)}
      <button class="line" class:on={c.on} aria-pressed={c.on} aria-label={c.label} draggable={ondrag ? "true" : undefined}
        ondragstart={(e) => { e.dataTransfer?.setData("text/plain", c.label); ondrag?.(c.action); }} ondragend={() => ondrag?.(null)}
        onclick={() => choose(c)}>
        {#if c.keys}<span class="keys">{c.keys}</span>{/if}
        <span class="what" class:second={c.keys}>{c.label}</span>
        <span class="used">{usedBy(c.action)}</span>
      </button>
    {/each}
  </div>
{/snippet}

{#snippet group(title: string, list: Choice[])}
  <details open><summary>{title}<Icon name="down" size={16} /></summary>{@render choices(list)}</details>
{/snippet}

<div class="find">
  <div class="tabs">
    {#each TABS as x (x.id)}
      <button class:active={!query && tab === x.id} aria-pressed={!query && tab === x.id} onclick={() => { query = ""; opened = x.id; }}>{x.label}</button>
    {/each}
  </div>
  {#if ondrag}<p class="muted small">{t("mouse.assign.hint")}</p>{/if}
  <label class="search"><Icon name="search" size={16} />
    <input type="search" bind:value={query} placeholder={t("mouse.assign.search")} aria-label={t("mouse.assign.search")} /></label>
</div>
{#if action.type === "disabled" && allowDisabledHint}<p class="muted small">{t("mouse.action.gshiftNothing")}</p>{/if}

{#if query.trim()}
  {#if found.length}{@render choices(found)}{:else}<p class="muted small">{t("mouse.assign.none")}</p>{/if}
{:else if tab === "command"}
  {@render group(t("mouse.assign.editing"), commands.filter((c) => !c.window))}
{:else if tab === "key"}
  <button class="capture" class:on={capturing} aria-pressed={capturing} onclick={() => { held = 0; capturing = !capturing; }}
    onkeydown={onkey} onkeyup={onkey} onblur={() => (capturing = false)}>
    {#if combo.length}<span class="combo">{#each combo as part (part)}<kbd>{part}</kbd>{/each}</span>{/if}
    <span>{capturing ? t("mouse.assign.pressing") : t("mouse.assign.press")}</span>
  </button>
  <div class="caps">
    {#each MODIFIERS as mod (mod.bit)}
      {@const on = action.type === "key" && !soft && (action.modifiers & mod.bit) !== 0}
      <button class="choice" class:on aria-pressed={on} disabled={action.type !== "key" || !!soft} onclick={() => toggleModifier(mod.bit, !on)}>{mod.label}</button>
    {/each}
  </div>
  <div class="col" role="group" aria-label={t("mouse.action.chooseKey")}>
    {#each keyGroups as group, i (i)}
      <div class="caps">{#each group as c (c.label)}{@render choice(c)}{/each}</div>
    {/each}
  </div>
{:else if tab === "macro"}
  <h3>{t("mouse.action.macro")}</h3>
  {#if action.type === "macro" && !action.content}<span class="muted small">{t("mouse.action.foreign")}</span>{/if}
  {@render choices(macroChoices)}
  <div class="row">
    <button class="tiny" onclick={() => (editing = structuredClone(EMPTY))}>{t("mouse.assign.newMacro")}</button>
    {#if action.type === "macro" && action.content}
      <button class="tiny" onclick={() => action.type === "macro" && (editing = $state.snapshot(action.content))}>{t("mouse.action.edit")}</button>
    {/if}
  </div>
  <h3>{t("mouse.action.software")}</h3>
  {#if soft}<span class="small">{t("mouse.action.sends", { summary: softSummary(soft), key: keyLabel(soft.key) })}</span>{/if}
  {@render choices(softChoices)}
  <div class="row">
    <button class="tiny" onclick={() => (editingSoft = { key: 0, name, mode: { type: "once" }, steps: [] })}>{t("mouse.assign.newMacro")}</button>
    {#if soft}<button class="tiny" onclick={() => soft && (editingSoft = JSON.parse(JSON.stringify(soft)))}>{t("mouse.action.edit")}</button>{/if}
  </div>
{:else}
  {@render group(t("mouse.g300.fn.mouse"), clicks)}
  {@render group(t("mouse.action.special"), functions)}
  {@render group(t("mouse.assign.windows"), commands.filter((c) => c.window))}
  {@render group(t("mouse.action.media"), media)}
  {#if action.type === "consumer" && !CONSUMER_KEYS.some((c) => c.usage === action.usage)}
    <span class="muted small">{t("mouse.action.code", { code: action.usage.toString(16) })}</span>
  {/if}
{/if}

{#if softError}<div class="notice error" role="alert">{softError}</div>{/if}

<!-- The macro editor is loaded when first opened. -->
{#if editing}
  {#await import("./MacroEditor.svelte") then { default: MacroEditor }}
    <MacroEditor content={editing} {keys} {library} space={macroSpace} button={name} onsave={saveMacro} oncancel={cancelMacro} />
  {/await}
{/if}
{#if editingSoft}
  {#await import("./MacroEditor.svelte") then { default: MacroEditor }}
    <MacroEditor content={EMPTY} soft={editingSoft} onsavesoft={saveSoft} {keys} {library} button={name}
      onsave={() => {}} oncancel={cancelMacro} />
  {/await}
{/if}

<style>
  /* Tabs and search stay in sight while a long list scrolls under them. */
  .find { position: sticky; top: -20px; z-index: 1; display: flex; flex-direction: column; gap: 12px; margin-top: -4px; padding: 4px 0; background: var(--panel); }
  .tabs { display: flex; flex-wrap: wrap; gap: 4px 18px; }
  .tabs button { padding: 4px 0; font-size: 14px; font-weight: 600; color: var(--muted); background: transparent; border: 0 solid transparent; border-bottom-width: 2px; border-radius: 0; }
  .tabs button:hover:not(:disabled) { color: var(--text); background: transparent; border-color: transparent; }
  .tabs .active, .tabs .active:hover:not(:disabled) { color: var(--text); border-color: var(--accent); }
  .search { display: flex; align-items: center; gap: 8px; color: var(--muted); border-bottom: 1px solid var(--line-hover); }
  .search:focus-within { color: var(--text); border-color: var(--accent); }
  .search input, .search input:focus-visible { flex: 1; min-width: 0; padding: 8px 0; background: transparent; border: 0; outline: none; box-shadow: none; }

  summary { display: flex; align-items: center; justify-content: space-between; padding: 6px 2px; font-weight: 700; cursor: pointer; list-style: none; }
  summary::-webkit-details-marker { display: none; }
  details[open] summary :global(svg) { transform: rotate(180deg); }
  h3 { margin: 4px 0 -6px; font-size: 14px; font-weight: 700; }
  .rows:empty { display: none; }
  .keys { flex: 0 0 45%; }
  .what { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .what.second { font-weight: 400; color: var(--muted); }
  .on .what.second { color: inherit; }
  .choice { min-width: 0; padding: 7px 10px; font-size: 13px; font-weight: 500; line-height: 1.25; text-align: left; overflow-wrap: anywhere; background: var(--panel-2); border-color: transparent; }
  .choice:hover:not(:disabled) { background: var(--panel-3); border-color: var(--line-strong); }
  .choice.on { background: var(--selection); color: var(--accent-2); border-color: var(--accent); }

  .capture { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 8px; min-height: 78px; font-size: 13px; color: var(--muted); background: var(--field); border: 1px dashed var(--line-strong); }
  .capture.on { border-color: var(--accent); color: var(--text); }
  .combo { display: flex; flex-wrap: wrap; justify-content: center; gap: 6px; }
  kbd { padding: 4px 10px; font: inherit; font-weight: 600; color: var(--text); background: var(--panel-3); border-radius: var(--radius-sm); }
  .caps { display: flex; flex-wrap: wrap; gap: 5px; }
  .caps .choice { min-width: 34px; padding: 6px 8px; text-align: center; }

</style>
