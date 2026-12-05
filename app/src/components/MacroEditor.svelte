<script lang="ts">
  // Editor for a macro stored in the mouse, or (with `soft`) for a macro run by PeriHub: kind or
  // mode, steps recorded from the keyboard or added by hand.
  import { untrack } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import { trapFocus } from "../lib/focusTrap";
  import {
    api, errorText, type KeyInfo, type Macro, type MacroKind, type MacroStep, type SoftMode, type SoftStep,
    type SoftwareMacro,
  } from "../lib/api";
  import { CONSUMER_KEYS, keyLabel, MOUSE_CLICKS } from "../lib/keys";
  import {
    DEFAULT_DELAY_MS, MACRO_KINDS, MAX_DELAY_MS, MODIFIER_KEYS, macroSize, recordedStep, releaseOf, SOFT_MODES,
    pressedName, stepLabel, type MacroSource,
  } from "../lib/macros";

  interface Props {
    content: Macro;
    /** A macro run by PeriHub to edit instead of `content` (key 0: a new one). */
    soft?: SoftwareMacro;
    onsavesoft?: (item: SoftwareMacro) => void;
    keys: KeyInfo[];
    /** Name of the button the macro is for. */
    button: string;
    /** A macro run by PeriHub for a keyboard key instead of a mouse button. */
    keyboard?: boolean;
    /** Macros on other buttons, to start from. */
    library?: MacroSource[];
    /** Bytes free for new macros in the mouse. */
    space?: number;
    onsave: (content: Macro) => void;
    oncancel: () => void;
  }

  let { content, soft, onsavesoft, keys, button, keyboard = false, library = [], space, onsave, oncancel }: Props = $props();

  const initial: Macro = untrack(() => JSON.parse(JSON.stringify(content)));
  const initialSoft: SoftwareMacro | null = untrack(() => (soft ? JSON.parse(JSON.stringify(soft)) : null));
  /** Editing a macro run by PeriHub: it has a name and a mode, and can type text or open things. */
  const software = initialSoft !== null;
  let kind = $state<MacroKind>(initial.kind);
  let press = $state<SoftStep[]>(initialSoft ? initialSoft.steps : initial.press);
  let release = $state<SoftStep[]>(initial.release);
  let name = $state(initialSoft?.name ?? "");
  let mode = $state<SoftMode["type"]>(initialSoft?.mode.type ?? "once");
  let times = $state(initialSoft?.mode.type === "repeat" ? initialSoft.mode.times : 3);
  /** List that recording and "Add" write to, for "Press and release". */
  let part = $state<"press" | "release">("press");
  let defaultDelay = $state(DEFAULT_DELAY_MS);
  let recordDelays = $state(true);
  let recording = $state(false);
  /** Presses recorded and not released yet. */
  let held: MacroStep[] = [];
  let lastEvent = 0;

  type AddKind = "key" | "mouse" | "media" | "scroll" | "delay" | "text" | "open";
  let addKind = $state<AddKind>("key");
  /** "k:<usage>" for a key, "m:<bit>" for a modifier. */
  let addKey = $state("k:4");
  let addButton = $state(1);
  let addMedia = $state(CONSUMER_KEYS[0].usage);
  let addScroll = $state(1);
  let addText = $state("");

  const hint = $derived(
    software ? (SOFT_MODES.find((m) => m.type === mode)?.hint ?? "") : (MACRO_KINDS.find((k) => k.kind === kind)?.hint ?? ""),
  );
  const target = () => (!software && kind === "sequence" && part === "release" ? release : press);
  const delay = (ms = defaultDelay): MacroStep => ({ type: "delay", ms });

  function setKind(next: MacroKind) {
    // The release part exists only in "Press and release": keep its steps at the end.
    if (kind === "sequence" && next !== "sequence" && release.length) {
      if (press.length) press.push(delay());
      press.push(...release);
      release = [];
    }
    kind = next;
    part = "press";
  }

  /** Adds a step, after the default pause if the previous step is not a pause. */
  function append(steps: SoftStep[], step: SoftStep) {
    if (steps.length && steps[steps.length - 1].type !== "delay" && step.type !== "delay") steps.push(delay());
    steps.push(step);
  }

  /** A press, the default pause and the release. */
  function addTap(down: MacroStep) {
    const steps = target();
    append(steps, down);
    steps.push(delay(), releaseOf(down)!);
  }

  function add() {
    switch (addKind) {
      case "key": {
        const [type, value] = addKey.split(":");
        const n = Number(value);
        return addTap({ type: "key_down", modifiers: type === "m" ? n : 0, key: type === "k" ? n : 0 });
      }
      case "mouse": return addTap({ type: "mouse_down", buttons: 1 << (addButton - 1) });
      case "media": return addTap({ type: "consumer_down", usage: addMedia });
      case "scroll": return append(target(), { type: "wheel", amount: addScroll });
      case "delay": return target().push(delay());
      case "text":
      case "open": {
        const text = addText.trim();
        if (!text) return;
        append(target(), addKind === "text" ? { type: "text", text: addText } : { type: "open", target: text });
        addText = "";
      }
    }
  }

  /** Replaces the macro being edited. A macro run by PeriHub takes the steps of both parts. */
  function load(m: Macro) {
    const copy: Macro = JSON.parse(JSON.stringify(m));
    if (software) {
      press = [...copy.press, ...copy.release].filter((s) => s.type !== "noop");
      return;
    }
    kind = copy.kind;
    press = copy.press;
    release = copy.release;
    part = "press";
  }

  /** Copies a macro from another button. */
  function copyFrom(e: Event) {
    const select = e.target as HTMLSelectElement;
    const source = library[Number(select.value)];
    select.value = "";
    if (source) load(source.content);
  }

  let fileError = $state<string | null>(null);
  let fileMessage = $state<string | null>(null);

  async function importFile() {
    fileError = fileMessage = null;
    try {
      const m = await api.importMacro();
      if (m) {
        load(m);
        fileMessage = t("mouse.editor.imported");
      }
    } catch (e) {
      fileError = errorText(e);
    }
  }

  async function exportFile() {
    fileError = fileMessage = null;
    try {
      const m = {
        kind,
        press: $state.snapshot(press) as MacroStep[],
        release: kind === "sequence" ? ($state.snapshot(release) as MacroStep[]) : [],
      };
      if (await api.exportMacro(m, `PeriHub macro - ${button}`)) fileMessage = t("mouse.editor.exported");
    } catch (e) {
      fileError = errorText(e);
    }
  }

  function move(steps: SoftStep[], i: number, by: number) {
    const [step] = steps.splice(i, 1);
    steps.splice(i + by, 0, step);
  }

  function setDelay(steps: SoftStep[], i: number, e: Event) {
    const ms = Math.round(Number((e.target as HTMLInputElement).value));
    if (Number.isFinite(ms)) steps[i] = delay(Math.min(MAX_DELAY_MS, Math.max(0, ms)));
  }

  function startRecording() {
    held = [];
    lastEvent = 0;
    recording = true;
  }

  function stopRecording() {
    if (!recording) return;
    recording = false;
    // Keys still down when recording stops are released, so the macro never leaves one pressed.
    for (const step of held) target().push(delay(), releaseOf(step)!);
    held = [];
  }

  const sameKey = (a: SoftStep, b: SoftStep) =>
    "key" in a && "key" in b && a.key === b.key && a.modifiers === b.modifiers;

  function onkey(e: KeyboardEvent, down: boolean) {
    if (!recording) {
      if (down && e.key === "Escape") oncancel();
      return;
    }
    e.preventDefault();
    e.stopPropagation();
    if (down && e.repeat) return;
    const step = recordedStep(e.code, down);
    if (!step) return;
    if (down) {
      held.push(step);
    } else {
      // A key that was already down when recording started.
      const i = held.findIndex((h) => sameKey(h, step));
      if (i < 0) return;
      held.splice(i, 1);
    }
    const now = performance.now();
    const steps = target();
    if (steps.length && steps[steps.length - 1].type !== "delay") {
      const ms = recordDelays && lastEvent ? Math.round(now - lastEvent) : defaultDelay;
      steps.push(delay(Math.min(MAX_DELAY_MS, Math.max(1, ms))));
    }
    lastEvent = now;
    steps.push(step);
  }

  const problem = $derived.by(() => {
    if (software) {
      if (!name.trim()) return t("mouse.editor.problem.name");
      if (mode === "repeat" && !(times >= 1 && times <= 10000)) return t("mouse.editor.problem.times");
      return press.length ? null : t("mouse.editor.problem.steps");
    }
    if (kind === "forever") return t("mouse.editor.problem.forever");
    const empty = kind === "sequence" ? !press.length && !release.length : !press.length;
    return empty ? t("mouse.editor.problem.steps") : null;
  });

  const size = $derived(
    macroSize({ kind, press: press as MacroStep[], release: kind === "sequence" ? (release as MacroStep[]) : [] }),
  );

  /** Keys and buttons still down when the macro ends. */
  const leftDown = $derived.by(() => {
    const down: SoftStep[] = [];
    for (const step of !software && kind === "sequence" ? [...press, ...release] : press) {
      if (releaseOf(step)) down.push(step);
      const i = down.findIndex((d) => JSON.stringify(releaseOf(d)) === JSON.stringify(step));
      if (i >= 0) down.splice(i, 1);
    }
    return down.map((s) => pressedName(s));
  });

  function save() {
    stopRecording();
    if (initialSoft) {
      const chosen: SoftMode = mode === "repeat" ? { type: "repeat", times } : { type: mode };
      onsavesoft?.({ key: initialSoft.key, name: name.trim(), mode: chosen, steps: $state.snapshot(press) });
      return;
    }
    onsave({
      kind,
      press: $state.snapshot(press) as MacroStep[],
      release: kind === "sequence" ? ($state.snapshot(release) as MacroStep[]) : [],
    });
  }

  const value = (e: Event) => (e.target as HTMLSelectElement).value;
</script>

<svelte:window onkeydown={(e) => onkey(e, true)} onkeyup={(e) => onkey(e, false)} onblur={stopRecording} />

{#snippet stepList(steps: SoftStep[], name: "press" | "release")}
  <ol class="steps" class:target={!software && kind === "sequence" && part === name}>
    {#each steps as step, i (i)}
      <li>
        <span class="index muted small">{i + 1}</span>
        {#if step.type === "delay"}
          <label class="row delay">
            {t("mouse.editor.wait")}
            <input type="number" min="0" max={MAX_DELAY_MS} value={step.ms} onchange={(e) => setDelay(steps, i, e)} />
            {t("mouse.editor.ms")}
          </label>
        {:else}
          <span>{stepLabel(step)}</span>
        {/if}
        <div class="grow"></div>
        <button class="ghost tiny" aria-label={t("mouse.editor.up")} title={t("mouse.editor.up")} disabled={i === 0 || recording}
          onclick={() => move(steps, i, -1)}>↑</button>
        <button class="ghost tiny" aria-label={t("mouse.editor.down")} title={t("mouse.editor.down")} disabled={i === steps.length - 1 || recording}
          onclick={() => move(steps, i, 1)}>↓</button>
        <button class="ghost tiny" aria-label={t("mouse.editor.remove")} title={t("mouse.editor.remove")} disabled={recording}
          onclick={() => steps.splice(i, 1)}>×</button>
      </li>
    {:else}
      <li class="muted small">{t("mouse.editor.noSteps")}</li>
    {/each}
  </ol>
{/snippet}

<div class="backdrop">
  <div class="dialog col" role="dialog" aria-modal="true" aria-labelledby="macro-title" use:trapFocus>
    <div class="row wrap">
      <h2 id="macro-title" class="grow">{software ? t("mouse.editor.titleSoft", { button }) : t("mouse.editor.title", { button })}</h2>
      {#if library.length}
        <select class="copy" value="" onchange={copyFrom} disabled={recording}>
          <option value="" disabled>{t("mouse.editor.copy")}</option>
          {#each library as source, i (i)}<option value={String(i)}>{source.label}</option>{/each}
        </select>
      {/if}
    </div>

    {#if software}
      <label class="row small">
        {t("mouse.editor.name")}
        <input class="name" bind:value={name} maxlength="60" placeholder={t("mouse.editor.namePlaceholder")} disabled={recording} />
      </label>
    {/if}
    <div class="col tight">
      <div class="row wrap">
        <div class="segmented">
          {#if software}
            {#each SOFT_MODES as m (m.type)}
              <button class:active={mode === m.type} disabled={recording} onclick={() => (mode = m.type)}>{m.label}</button>
            {/each}
          {:else}
            {#each MACRO_KINDS as k (k.kind)}
              <button class:active={kind === k.kind} disabled={recording} onclick={() => setKind(k.kind)}>{k.label}</button>
            {/each}
          {/if}
        </div>
        {#if software && mode === "repeat"}
          <label class="row small">
            <input class="times" type="number" min="1" max="10000" bind:value={times} disabled={recording} /> {t("mouse.editor.times")}
          </label>
        {/if}
      </div>
      <span class="muted small">{hint}</span>
    </div>
    {#if !software && kind === "forever"}
      <div class="notice info">
        {t("mouse.editor.foreverNote")}
      </div>
    {/if}

    <div class="row wrap">
      {#if recording}
        <button class="primary" onclick={stopRecording}>{t("mouse.editor.stopRec")}</button>
        <span class="rec small">{t("mouse.editor.recHint")}</span>
      {:else}
        <button onclick={startRecording}>{t("mouse.editor.record")}</button>
        <label class="row small"><input type="checkbox" bind:checked={recordDelays} /> {t("mouse.editor.recordPauses")}</label>
      {/if}
      <div class="grow"></div>
      <label class="row small">
        {t("mouse.editor.stdPause")}
        <input class="ms" type="number" min="1" max={MAX_DELAY_MS} bind:value={defaultDelay} disabled={recording} />
        {t("mouse.editor.ms")}
      </label>
    </div>

    <div class="lists">
      {#if !software && kind === "sequence"}
        <div class="col tight">
          <button class="part" class:active={part === "press"} onclick={() => (part = "press")} disabled={recording}>
            {t("mouse.editor.whenPressed")}
          </button>
          {@render stepList(press, "press")}
        </div>
        <div class="col tight">
          <button class="part" class:active={part === "release"} onclick={() => (part = "release")} disabled={recording}>
            {t("mouse.editor.whenReleased")}
          </button>
          {@render stepList(release, "release")}
        </div>
      {:else}
        {@render stepList(press, "press")}
      {/if}
    </div>

    <div class="row wrap add">
      <select value={addKind} onchange={(e) => (addKind = value(e) as AddKind)} disabled={recording}>
        <option value="key">{t("mouse.editor.add.key")}</option>
        <option value="mouse">{t("mouse.g300.fn.mouse")}</option>
        <option value="media">{t("mouse.action.media")}</option>
        <option value="scroll">{t("mouse.editor.add.scroll")}</option>
        <option value="delay">{t("mouse.editor.add.pause")}</option>
        {#if software}
          <option value="text">{t("mouse.editor.add.text")}</option>
          <option value="open">{t("mouse.editor.add.open")}</option>
        {/if}
      </select>
      {#if addKind === "key"}
        <select bind:value={addKey} disabled={recording}>
          <optgroup label={t("mouse.editor.modifiers")}>
            {#each MODIFIER_KEYS as m (m.bit)}<option value={`m:${m.bit}`}>{m.label}</option>{/each}
          </optgroup>
          <optgroup label={t("mouse.editor.keys")}>
            {#each keys as key (key.usage)}<option value={`k:${key.usage}`}>{keyLabel(key.usage)}</option>{/each}
          </optgroup>
        </select>
      {:else if addKind === "mouse"}
        <select value={String(addButton)} onchange={(e) => (addButton = Number(value(e)))} disabled={recording}>
          {#each MOUSE_CLICKS as c (c.button)}<option value={String(c.button)}>{c.label}</option>{/each}
        </select>
      {:else if addKind === "media"}
        <select value={String(addMedia)} onchange={(e) => (addMedia = Number(value(e)))} disabled={recording}>
          {#each CONSUMER_KEYS as c (c.usage)}<option value={String(c.usage)}>{c.label}</option>{/each}
        </select>
      {:else if addKind === "scroll"}
        <select value={String(addScroll)} onchange={(e) => (addScroll = Number(value(e)))} disabled={recording}>
          <option value="1">{t("mouse.editor.up2")}</option>
          <option value="-1">{t("mouse.editor.down2")}</option>
        </select>
      {:else if addKind === "text" || addKind === "open"}
        <input class="grow text" bind:value={addText} disabled={recording}
          aria-label={addKind === "text" ? t("mouse.editor.textAria") : t("mouse.editor.openAria")}
          placeholder={addKind === "text" ? t("mouse.editor.textPlaceholder") : t("mouse.editor.openPlaceholder")} />
      {/if}
      <button onclick={add} disabled={recording}>{t("mouse.editor.addBtn")}</button>
      <span class="muted small">
        {#if addKind === "delay"}{t("mouse.editor.help.delay")}{:else if addKind === "scroll"}{t("mouse.editor.help.scroll")}{:else if addKind === "text"}{t("mouse.editor.help.text")}{:else if addKind === "open"}{t("mouse.editor.help.open")}{:else}{t("mouse.editor.help.tap")}{/if}
      </span>
    </div>
    <span class="muted small">
      {t("mouse.editor.shortcuts")}
    </span>

    {#if leftDown.length}
      <div class="notice info">{t("mouse.editor.stillPressed", { keys: leftDown.join(", ") })}</div>
    {/if}

    {#if fileError}<div class="notice error" role="alert">{fileError}</div>{/if}
    {#if fileMessage}<div class="notice ok">{fileMessage}</div>{/if}

    <footer class="row">
      <button class="ghost" disabled={recording} onclick={() => { press = []; release = []; }}>{t("mouse.page.clear")}</button>
      {#if !software}
        <button class="ghost" disabled={recording} onclick={importFile}>{t("mouse.editor.import")}</button>
        <button class="ghost" disabled={recording || (!press.length && !release.length)} onclick={exportFile}>{t("mouse.editor.export")}</button>
      {/if}
      <div class="grow"></div>
      {#if problem}<span class="warn small">{problem}</span>{/if}
      <button data-autofocus onclick={oncancel}>{t("mouse.g300.cancel")}</button>
      <button class="primary" disabled={!!problem} onclick={save}>{t("mouse.editor.done")}</button>
    </footer>
    {#if software}
      <span class="muted small">
        {t(keyboard ? "mouse.editor.softNoteKeyboard" : "mouse.editor.softNoteMouse", {
          sends: initialSoft?.key ? keyLabel(initialSoft.key) : t("mouse.editor.unusedKey"),
        })}
      </span>
    {:else}
      <span class="muted small">
        {#if space !== undefined}{t("mouse.editor.storedFree", { size, space })}{:else}{t("mouse.editor.stored", { size })}{/if}
        {#if space !== undefined && size > space}<b class="warn">{t("mouse.editor.noFit")}</b>{/if}
      </span>
    {/if}
  </div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--scrim);
    backdrop-filter: blur(3px);
  }

  .dialog {
    width: min(760px, 100%);
    max-height: 100%;
    overflow-y: auto;
    gap: 14px;
    padding: 24px;
    border-radius: 14px;
    background: var(--panel);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow-modal);
  }

  .tight {
    gap: 6px;
  }

  .copy {
    max-width: 320px;
  }

  .name {
    width: 260px;
  }

  .times {
    width: 80px;
  }

  .text {
    min-width: 220px;
  }

  .segmented {
    align-self: flex-start;
  }

  .lists {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    gap: 12px;
  }

  .steps {
    list-style: none;
    margin: 0;
    padding: 6px;
    min-height: 120px;
    max-height: 300px;
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel-2);
  }

  .steps.target {
    border-color: var(--accent);
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 3px 4px;
    min-height: 30px;
  }

  .index {
    width: 22px;
    text-align: right;
  }

  .delay input {
    width: 80px;
    padding: 3px 6px;
  }

  .ms {
    width: 80px;
  }

  .part {
    align-self: flex-start;
    border: none;
    background: transparent;
    padding: 2px 0;
    color: var(--muted);
    font-weight: 600;
  }

  .part.active {
    color: var(--accent);
  }

  .tiny {
    padding: 2px 7px;
  }

  .rec {
    color: var(--bad);
  }

  .warn {
    color: var(--warn);
  }

  footer {
    border-top: 1px solid var(--line);
    padding-top: 14px;
  }
</style>
