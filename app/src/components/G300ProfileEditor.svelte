<script lang="ts">
  import { watchUnsaved } from "../lib/unsaved.svelte";
  // Edits one G300 profile (experimental editing). Only what the G300 can store is offered: 8 light
  // colours, 4 report rates, DPI from 250 to 2500 in steps of 250, and the functions of its buttons.
  // The left and right buttons keep what they have; a button set to something PeriHub cannot write
  // (a mouse button above 5, an unknown code) can be kept as it is.
  import { untrack } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import type { G300Button, G300Profile, G300Settings, KeyInfo } from "../lib/api";
  import { keyLabel, MODIFIERS } from "../lib/keys";

  interface Props {
    profile: G300Profile;
    /** Keyboard keys to offer: only USB usages 0x04–0x65 are kept. */
    keys: KeyInfo[];
    names: string[];
    describe: (button: G300Button) => string;
    busy: boolean;
    onsave: (settings: G300Settings) => void;
    oncancel: () => void;
  }

  let { profile, keys, names, describe, busy, onsave, oncancel }: Props = $props();

  const COLORS: { value: string; label: string }[] = [
    { value: "#ffffff", get label() { return t("mouse.color.white"); } },
    { value: "#ff0000", get label() { return t("mouse.color.red"); } },
    { value: "#00ff00", get label() { return t("mouse.color.green"); } },
    { value: "#0000ff", get label() { return t("mouse.color.blue"); } },
    { value: "#ffff00", get label() { return t("mouse.color.yellow"); } },
    { value: "#00ffff", get label() { return t("mouse.color.cyan"); } },
    { value: "#ff00ff", get label() { return t("mouse.color.magenta"); } },
    { value: "#000000", get label() { return t("mouse.color.off"); } },
  ];
  const RATES = [125, 250, 500, 1000];
  const DPIS = Array.from({ length: 10 }, (_, i) => (i + 1) * 250);

  type Kind =
    | "keep"
    | "none"
    | "mouse"
    | "key"
    | "dpi_up"
    | "dpi_down"
    | "dpi_cycle"
    | "profile_cycle"
    | "dpi_shift"
    | "dpi_default";
  const FUNCTIONS: { kind: Kind; label: string }[] = [
    { kind: "mouse", get label() { return t("mouse.g300.fn.mouse"); } },
    { kind: "key", get label() { return t("mouse.g300.fn.key"); } },
    { kind: "dpi_up", get label() { return t("mouse.fn.dpiUp"); } },
    { kind: "dpi_down", get label() { return t("mouse.fn.dpiDown"); } },
    { kind: "dpi_cycle", get label() { return t("mouse.fn.dpiCycle"); } },
    { kind: "dpi_default", get label() { return t("mouse.fn.dpiDefault"); } },
    { kind: "dpi_shift", get label() { return t("mouse.g300.action.dpiShift"); } },
    { kind: "profile_cycle", get label() { return t("mouse.fn.profileNext"); } },
    { kind: "none", get label() { return t("mouse.g300.action.none"); } },
  ];
  const CLICKS = [
    { button: 1, get label() { return t("mouse.click.left"); } },
    { button: 2, get label() { return t("mouse.click.right"); } },
    { button: 3, get label() { return t("mouse.click.middle"); } },
    { button: 4, get label() { return t("mouse.click.back"); } },
    { button: 5, get label() { return t("mouse.click.forward"); } },
  ];
  /** The G300 keeps the left and right modifiers apart: the four on the left are offered. */
  const LEFT_MODIFIERS = MODIFIERS.filter((m) => m.bit <= 0x08);

  const clone = <T,>(value: T): T => JSON.parse(JSON.stringify(value));
  const original = untrack(() => clone(profile));

  let draft = $state<G300Settings>({
    color: original.color,
    report_rate_hz: original.report_rate_hz ?? 1000,
    dpi_levels: [...original.dpi_levels],
    default_level: original.default_level ?? 0,
    shift_dpi: original.shift_dpi,
    buttons: clone(original.buttons),
  });

  const keyChoices = $derived(keys.filter((k) => k.usage >= 0x04 && k.usage <= 0x65));
  const unchanged = $derived(
    JSON.stringify(draft) ===
      JSON.stringify({
        color: original.color,
        report_rate_hz: original.report_rate_hz ?? 1000,
        dpi_levels: original.dpi_levels,
        default_level: original.default_level ?? 0,
        shift_dpi: original.shift_dpi,
        buttons: original.buttons,
      }),
  );
  watchUnsaved(() => !unchanged);

  /** A button whose current function cannot be picked again: it can only be kept. */
  function onlyKept(b: G300Button): boolean {
    return b.type === "unknown" || (b.type === "mouse" && b.button > 5);
  }

  function kindOf(i: number): Kind {
    const b = draft.buttons[i];
    if (JSON.stringify(b) === JSON.stringify(original.buttons[i]) && onlyKept(b)) return "keep";
    return b.type as Kind;
  }

  function setKind(i: number, kind: Kind) {
    const keep = original.buttons[i];
    const next: G300Button =
      kind === "keep"
        ? clone(keep)
        : kind === "mouse"
          ? { type: "mouse", button: 3 }
          : kind === "key"
            ? keep.type === "key"
              ? clone(keep)
              : { type: "key", modifiers: 0, key: 0x04 }
            : ({ type: kind } as G300Button);
    draft.buttons[i] = next;
  }

  function toggleModifier(i: number, bit: number, on: boolean) {
    const b = draft.buttons[i];
    if (b.type !== "key") return;
    draft.buttons[i] = { ...b, modifiers: on ? b.modifiers | bit : b.modifiers & ~bit };
  }

  const value = (e: Event) => (e.target as HTMLSelectElement).value;
</script>

<div class="editor col">
  <label class="field">
    <span>{t("mouse.g300.light")}</span>
    <select value={draft.color} onchange={(e) => (draft.color = value(e))}>
      {#each COLORS as c (c.value)}<option value={c.value}>{c.label}</option>{/each}
    </select>
  </label>
  <label class="field">
    <span>{t("mouse.g300.reportRate")}</span>
    <select value={String(draft.report_rate_hz)} onchange={(e) => (draft.report_rate_hz = Number(value(e)))}>
      {#each RATES as hz (hz)}<option value={String(hz)}>{hz} Hz</option>{/each}
    </select>
  </label>

  <fieldset>
    <legend>{t("mouse.perf.dpiLevels")}</legend>
    {#each draft.dpi_levels as dpi, i (i)}
      <div class="row level">
        <span class="muted small">{i + 1}</span>
        <select aria-label={t("mouse.g300.dpiLevelN", { n: i + 1 })} value={String(dpi)} onchange={(e) => (draft.dpi_levels[i] = Number(value(e)))}>
          {#each DPIS as d (d)}<option value={String(d)}>{d}</option>{/each}
        </select>
        <label class="row small">
          <input type="radio" name={`default-${original.number}`} checked={draft.default_level === i}
            onchange={() => (draft.default_level = i)} />
          {t("mouse.perf.default")}
        </label>
      </div>
    {/each}
  </fieldset>

  <label class="field">
    <span>{t("mouse.g300.dpiShift")}</span>
    <select
      value={draft.shift_dpi === null ? "off" : String(draft.shift_dpi)}
      onchange={(e) => (draft.shift_dpi = value(e) === "off" ? null : Number(value(e)))}
    >
      <option value="off">{t("mouse.color.off")}</option>
      {#each DPIS as d (d)}<option value={String(d)}>{t("mouse.g300.whileHeld", { dpi: d })}</option>{/each}
    </select>
  </label>

  <table>
    <tbody>
      {#each draft.buttons as button, i (i)}
        <tr>
          <th>{names[i]}</th>
          <td>
            {#if i < 2}
              <span>{describe(button)}</span> <span class="muted small">{t("mouse.g300.fixed")}</span>
            {:else}
              <div class="row wrap">
                <select aria-label={t("mouse.g300.fnAria", { name: names[i] })} value={kindOf(i)} onchange={(e) => setKind(i, value(e) as Kind)}>
                  {#if onlyKept(original.buttons[i])}
                    <option value="keep">{t("mouse.g300.keep", { what: describe(original.buttons[i]) })}</option>
                  {/if}
                  {#each FUNCTIONS as f (f.kind)}<option value={f.kind}>{f.label}</option>{/each}
                </select>
                {#if button.type === "mouse" && button.button <= 5}
                  <select aria-label={t("mouse.g300.clickAria", { name: names[i] })} value={String(button.button)}
                    onchange={(e) => (draft.buttons[i] = { type: "mouse", button: Number(value(e)) })}>
                    {#each CLICKS as c (c.button)}<option value={String(c.button)}>{c.label}</option>{/each}
                  </select>
                {:else if button.type === "key"}
                  {#each LEFT_MODIFIERS as mod (mod.bit)}
                    <label class="row small">
                      <input type="checkbox" checked={(button.modifiers & mod.bit) !== 0}
                        onchange={(e) => toggleModifier(i, mod.bit, (e.target as HTMLInputElement).checked)} />
                      {mod.label}
                    </label>
                  {/each}
                  <span class="muted">+</span>
                  <select aria-label={t("mouse.g300.keyAria", { name: names[i] })} value={String(button.key)}
                    onchange={(e) => button.type === "key" && (draft.buttons[i] = { ...button, key: Number(value(e)) })}>
                    {#if button.modifiers !== 0}<option value="0">{t("mouse.g300.noKey")}</option>{/if}
                    {#if button.key !== 0 && !keyChoices.some((k) => k.usage === button.key)}
                      <option value={String(button.key)}>{keyLabel(button.key)}</option>
                    {/if}
                    {#each keyChoices as k (k.usage)}<option value={String(k.usage)}>{keyLabel(k.usage)}</option>{/each}
                  </select>
                {/if}
              </div>
            {/if}
          </td>
        </tr>
      {/each}
    </tbody>
  </table>

  <div class="row end">
    <button disabled={busy} onclick={oncancel}>{t("mouse.g300.cancel")}</button>
    <button class="primary" disabled={busy || unchanged} onclick={() => onsave($state.snapshot(draft))}>{t("mouse.g300.save")}</button>
  </div>
</div>

<style>
  .editor {
    gap: 10px;
  }

  .field {
    display: grid;
    grid-template-columns: 7em 1fr;
    align-items: center;
    gap: 8px;
  }

  .field span {
    color: var(--muted);
  }

  fieldset {
    margin: 0;
    padding: 6px 10px 8px;
    border: 1px solid var(--line);
    border-radius: 8px;
  }

  legend {
    color: var(--muted);
    padding: 0 4px;
  }

  .level {
    gap: 8px;
    margin-top: 4px;
  }

  .wrap {
    flex-wrap: wrap;
    gap: 6px;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  th {
    width: 30%;
    color: var(--muted);
    font-weight: normal;
    text-align: left;
    vertical-align: top;
    padding: 6px 0;
  }

  td {
    padding: 3px 0;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
  }
</style>
