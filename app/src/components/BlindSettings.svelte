<script lang="ts">
  // The settings of a device that cannot report them (most SteelSeries mice, the lighting of the Logitech
  // G213), or that a readable device cannot report (the colour of Razer mice): PeriHub sends one at a time and
  // never saves it to the device's memory. It cannot show, check or undo them, so the warning is always on screen.
  //
  // With `stored`, the settings the device keeps in its memory and cannot report either (the lighting effects of a
  // Razer keyboard): PeriHub remembers what it sent itself and can send the one before the last again, behind the No
  // warranty box. What the device held before PeriHub's first change was set by other software and cannot be put back.
  import { t } from "../lib/i18n/index.svelte";
  import { api, errorText, type BlindSetting, type BlindValue, type EffectValue, type PeripheralInfo } from "../lib/api";
  import {
    blindText,
    effectDraft,
    effectValue,
    makerSoftware,
    pickEffect,
    putBack,
    unknownBefore,
  } from "../lib/blind";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { readOnly } from "../lib/readOnly.svelte";
  import PeripheralSaveDialog from "./PeripheralSaveDialog.svelte";
  import NoteChip from "./NoteChip.svelte";

  interface Props {
    info: PeripheralInfo;
    /** Called with what the device shows after a setting was sent. */
    onchange: (info: PeripheralInfo) => void;
    /** Only the settings the device keeps in its memory and PeriHub remembers (otherwise only the others). */
    stored?: boolean;
    /** PeriHub runs as a Flatpak and cannot see whether another Corsair program runs. */
    sandboxed?: boolean;
  }

  let { info, onchange, stored = false, sandboxed = false }: Props = $props();

  const name = $derived(`${info.brand} ${info.model}`);
  /** What the device is, in the warning below. */
  const isKeyboard = $derived(info.kind === "keyboard");
  const thing = $derived(isKeyboard ? t("mouse.blind.thing.keyboard") : t("mouse.blind.thing.mouse"));
  /** The name of the project the setting is known from. */
  const source = $derived(info.source.replace(" (facts only)", ""));
  const settings = $derived(info.blind.filter((s) => !!s.remembered === stored));
  const software = $derived(makerSoftware(info.brand));
  /** What is typed or picked for each setting, before Send. */
  let drafts = $state<Record<string, string>>({});
  /** The same for an effect: its name, colours and speed. */
  let effectDrafts = $state<Record<string, EffectValue>>({});
  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  /** The send that waits for the No warranty box. */
  let asking = $state<(() => Promise<void>) | null>(null);

  function initial(s: BlindSetting): string {
    if (s.last && s.last.type !== "effect") return s.last.type === "dpi" ? s.last.value.join(", ") : `${s.last.value}`;
    switch (s.kind.type) {
      case "choice":
        return s.kind.values[0] ?? "";
      case "color":
        return "#ffffff";
      case "range":
        return `${s.kind.min}`;
      case "dpi":
        return "800";
      case "effect":
        return "";
    }
  }

  /** What the effect form shows for a setting: what was picked, else what PeriHub last sent. */
  function effectOf(s: BlindSetting): EffectValue {
    return effectDrafts[s.id] ?? effectDraft(s.kind.type === "effect" ? s.kind.effects : [], s.last);
  }

  /** The value to send, or an explanation of what is wrong with what was typed. */
  function value(s: BlindSetting, text: string): BlindValue | string {
    switch (s.kind.type) {
      case "effect": {
        const effect = effectValue(s.kind.effects, effectOf(s));
        return typeof effect === "string" ? effect : { type: "effect", value: effect };
      }
      case "choice":
        return { type: "choice", value: text };
      case "color":
        return { type: "color", value: text };
      case "range": {
        const n = Number(text);
        const { min, max, step } = s.kind;
        if (!Number.isInteger(n) || n < min || n > max || (n - min) % step !== 0) {
          return t("mouse.blind.err.range", { label: s.label, min, max, step });
        }
        return { type: "number", value: n };
      }
      case "dpi": {
        const { min, max, step, max_presets } = s.kind;
        const dpis = text.split(",").map((d) => Number(d.trim()));
        if (dpis.length > max_presets) return t("mouse.blind.err.presets", { label: s.label, n: max_presets });
        if (dpis.some((d) => !Number.isInteger(d) || d < min || d > max || (d - min) % step !== 0)) {
          return t("mouse.blind.err.dpi", { label: s.label, min, max, step });
        }
        return { type: "dpi", value: dpis };
      }
    }
  }

  /** Runs a send, once the No warranty box was ticked where the device keeps what is sent or has to be taken over. */
  function gated(s: BlindSetting, go: () => Promise<void>) {
    const needsWarranty = s.remembered || (!!info.takes_over && !info.taken_over);
    if (!needsWarranty || noWarrantyAccepted(`save:${info.key}`)) return go();
    asking = go;
  }

  async function run(id: string, send: () => Promise<PeripheralInfo>) {
    busy = id;
    error = null;
    try {
      onchange(await send());
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  function send(s: BlindSetting) {
    const v = value(s, drafts[s.id] ?? initial(s));
    if (typeof v === "string") {
      error = v;
      return;
    }
    return gated(s, () => run(s.id, () => api.peripheralSetBlind(info.key, s.id, v)));
  }

  function giveBack() {
    return run("give-back", () => api.peripheralUndo(info.key));
  }

  function putBackSetting(s: BlindSetting) {
    return gated(s, () => run(s.id, () => api.peripheralPutBackBlind(info.key, s.id)));
  }

  function confirmed() {
    const go = asking;
    asking = null;
    acceptNoWarranty(`save:${info.key}`);
    return go?.();
  }
</script>

{#if asking}
  <PeripheralSaveDialog device={name} source={info.source} unreadable={!info.takes_over} takesOver={!!info.takes_over} {sandboxed} onclose={() => (asking = null)}
    onconfirm={confirmed} />
{/if}

<div class="chip-row">
{#if stored}
  {#if info.editable}
    <NoteChip note={t("mouse.blind.stored.note", { thing })}>
      <b>{t("mouse.blind.stored.title", { name })}</b>
      {t("mouse.blind.stored.body", { send: t("mouse.blind.send"), putBack: t("mouse.blind.putBack"), source, software })}
    </NoteChip>
  {/if}
{:else if settings.length > 0}
  {#if info.editable && info.readable && info.blind.some((b) => b.remembered)}
    <!-- Next to the lighting effects the keyboard keeps: what is sent here is the part that is not saved. -->
    <NoteChip note={t("mouse.blind.mixed.note", { thing })}>
      <b>{t("mouse.blind.mixed.title", { name })}</b>
      {t("mouse.blind.mixed.body", { send: t("mouse.blind.send"), source, thing })}{#if info.settings.leds.length > 0}{" "}{t("mouse.blind.brightness")}{/if}
    </NoteChip>
  {:else if info.editable && info.readable && settings.every((s) => s.id.startsWith("game-mode"))}
    <!-- The keys a keyboard's game mode turns off (the Logitech PRO K/DA): no lighting. -->
    <NoteChip note={t("mouse.blind.game.note", { thing })}>
      <b>{t("mouse.blind.game.title", { name })}</b>
      {t("mouse.blind.game.body", { send: t("mouse.blind.send"), source, thing })}
    </NoteChip>
  {:else if info.editable && info.readable}
    <NoteChip note={t("mouse.blind.light.note", { thing })}>
      <b>{t("mouse.blind.light.title", { name })}</b>
      {t("mouse.blind.light.body")}
      {#if isKeyboard}{t("mouse.blind.light.keyboard", { send: t("mouse.blind.send") })}{:else}{t("mouse.blind.light.mouse", { send: t("mouse.blind.send"), source, thing })}{/if}
      {t("mouse.blind.light.after", { thing })}{#if info.settings.leds.length > 0}{" "}{t("mouse.blind.brightness")}{/if}
    </NoteChip>
  {:else if info.editable && info.takes_over}
    <NoteChip note={t("mouse.blind.takeover.note")}>
      <b>{t("mouse.blind.takeover.title", { name })}</b>
      {t("mouse.blind.takeover.body", { software })}
    </NoteChip>
  {:else if info.editable}
    <NoteChip note={t("mouse.blind.none.note", { thing })}>
      <b>{t("mouse.blind.none.title", { name })}</b>
      {t("mouse.blind.none.body", {
        send: t("mouse.blind.send"),
        thing,
        reason: isKeyboard ? t("mouse.blind.none.reasonKeyboard") : t("mouse.blind.none.reasonMouse"),
      })}
    </NoteChip>
  {/if}
{/if}
</div>
{#if !stored && info.takes_over && info.taken_over}
  <div class="row takeover-active">
    <span class="small">{t("mouse.blind.takeover.active")}</span>
    <button class="tiny" disabled={!!busy || readOnly.on} onclick={giveBack}>{t("devices.corsair.turnOff")}</button>
  </div>
{/if}
{#if error}<div class="notice error" role="alert">{error}</div>{/if}

<table>
  <tbody>
    {#each settings as s (s.id)}
      {@const text = drafts[s.id] ?? initial(s)}
      {@const effects = s.kind.type === "effect" ? s.kind.effects : []}
      {@const draft = effectOf(s)}
      {@const spec = effects.find((e) => e.name === draft.name)}
      {@const back = putBack(s)}
      <tr>
        <th>{s.label}</th>
        <td>
          {#if info.editable}
            <div class="row">
              {#if s.kind.type === "effect"}
                <select aria-label={s.label} value={draft.name} disabled={!!busy}
                  onchange={(e) => (effectDrafts[s.id] = pickEffect(effects, effectOf(s), e.currentTarget.value))}>
                  {#each effects as e (e.name)}<option value={e.name}>{e.name}</option>{/each}
                </select>
                {#each draft.colors as color, i (i)}
                  <input type="color" aria-label={t("mouse.blind.colourN", { label: s.label, n: i + 1 })} value={color} disabled={!!busy}
                    onchange={(e) => {
                      const next = effectOf(s);
                      effectDrafts[s.id] = { ...next, colors: next.colors.map((c, j) => (j === i ? e.currentTarget.value : c)) };
                    }} />
                {/each}
                {#if spec && spec.speeds.length > 0}
                  <select aria-label={t("mouse.blind.speed", { label: s.label })} value={draft.speed} disabled={!!busy}
                    onchange={(e) => (effectDrafts[s.id] = { ...effectOf(s), speed: Number(e.currentTarget.value) })}>
                    {#each spec.speeds as [n, label] (n)}<option value={n}>{label}</option>{/each}
                  </select>
                {/if}
              {:else if s.kind.type === "choice"}
                <select aria-label={s.label} value={text} disabled={!!busy}
                  onchange={(e) => (drafts[s.id] = e.currentTarget.value)}>
                  {#each s.kind.values as v (v)}<option value={v}>{v}</option>{/each}
                </select>
              {:else if s.kind.type === "color"}
                <input type="color" aria-label={s.label} value={text} disabled={!!busy}
                  onchange={(e) => (drafts[s.id] = e.currentTarget.value)} />
              {:else}
                <input type="text" aria-label={s.label} value={text} disabled={!!busy}
                  placeholder={s.kind.type === "dpi" ? t("mouse.blind.dpiPlaceholder") : ""}
                  onchange={(e) => (drafts[s.id] = e.currentTarget.value)} />
              {/if}
              <button class="tiny" disabled={!!busy || readOnly.on} onclick={() => send(s)}>{busy === s.id ? t("mouse.blind.sending") : t("mouse.blind.send")}</button>
            </div>
          {/if}
          <span class="muted small">{t("mouse.blind.lastSent", { who: s.remembered ? t("mouse.blind.lastByPeriHub") : t("mouse.blind.lastPlain"), value: blindText(s.last, s) })}</span>
          {#if s.remembered}
            {#if back}
              <div class="row put-back">
                {#if info.editable}
                  <button class="tiny" disabled={!!busy || readOnly.on} onclick={() => putBackSetting(s)}>{t("mouse.blind.putBack")}</button>
                {/if}
                <span class="muted small">{t("mouse.blind.before", { value: blindText(back, s) })}</span>
              </div>
            {/if}
            {#if unknownBefore(s)}
              <div class="muted small unknown">
                {#if s.last}
                  {t("mouse.blind.unknown.sent", { software })}
                {:else}
                  {t("mouse.blind.unknown.notSent", { software })}
                {/if}
                {t("mouse.blind.outdated")}
              </div>
            {:else}
              <div class="muted small unknown">{t("mouse.blind.outdated")}</div>
            {/if}
          {/if}
        </td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  .chip-row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .chip-row:empty {
    display: none;
  }

  .takeover-active {
    margin-top: 8px;
    justify-content: space-between;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    margin-top: 8px;
  }

  th,
  td {
    padding: 6px 0;
    vertical-align: top;
  }

  th {
    width: 35%;
    color: var(--muted);
    font-weight: normal;
    text-align: left;
  }

  .row {
    gap: 8px;
    align-items: center;
    margin-bottom: 4px;
    flex-wrap: wrap;
  }

  .put-back {
    margin-top: 4px;
  }

  .unknown {
    margin-top: 4px;
  }

  input[type="text"] {
    width: 160px;
  }
</style>
