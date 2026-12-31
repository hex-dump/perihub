<script lang="ts">
  // The lights of a Logitech keyboard PeriHub drives in host mode, as G HUB does with its on-board memory
  // mode off: an effect for each zone, a colour for each group of keys, and the brightness. Everything
  // stays in the keyboard's RAM; the core gives the lights back when asked, when G HUB or Solaar starts,
  // and when PeriHub quits. Experimental: the "No warranty" box comes first.
  import { api, errorText, type LightMemory, type LightsLook, type LogitechLive, type UnsupportedReceiverDevice } from "../lib/api";
  import {
    EFFECT,
    canonicalEffect,
    effectName,
    effectTakesColor,
    effectTakesPeriod,
    keyGroups,
    logitechName,
    perKeyKeys,
    settableEffect,
    waveDirections,
    zoneName,
  } from "../lib/logitechFeatures";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { readOnly } from "../lib/readOnly.svelte";
  import KeepChangesDialog from "./KeepChangesDialog.svelte";
  import NoWarranty from "./NoWarranty.svelte";
  import { t } from "../lib/i18n/index.svelte";

  interface Props {
    receiverId: number;
    device: UnsupportedReceiverDevice;
    live: LogitechLive | null;
    /** Called after every change, to read the keyboard again. */
    changed: () => Promise<void>;
  }

  let { receiverId, device, live, changed }: Props = $props();

  /** "Colours per key" in the keys' zone: a fixed colour with a colour per group of keys. */
  const PER_KEY = -1;
  /** Seconds a period can take, by effect. */
  const PERIODS: Record<number, [number, number, number]> = {
    [EFFECT.breathing]: [1, 20, 5],
    [EFFECT.cycle]: [1, 30, 5],
    [EFFECT.wave]: [1, 30, 5],
  };

  interface ZoneEdit {
    effect: number;
    color: string;
    seconds: number;
    direction: number;
  }

  const name = $derived(device.name ?? "keyboard");
  const lighting = $derived(device.lighting!);
  const zones = $derived(lighting.effects?.zones ?? []);
  const groups = $derived(keyGroups(perKeyKeys(lighting)));
  const host = $derived(live?.host ?? null);
  const warrantyKey = $derived(`lights:${name}`);
  /** Saving to the keyboard's memory asks again, with its own words: it is not RAM only. */
  const memoryWarrantyKey = $derived(`lights-memory:${name}`);

  let edits = $state<Record<number, ZoneEdit>>({});
  let groupColors = $state<Record<string, string>>({});
  let brightness = $state<number | null>(null);
  let busy = $state<string | null>(null);
  let message = $state<string | null>(null);
  let error = $state<string | null>(null);
  /** The change waiting for the "No warranty" box. */
  let waiting = $state<(() => void) | null>(null);
  /** What waits is a save to the keyboard's own memory. */
  let waitingMemory = $state(false);
  let understood = $state(false);
  let loaded = false;

  /** What the keyboard keeps in its own memory (see the section at the end): the editors, in minutes for the timers. */
  const NEVER_S = 0xffff;
  interface MemoryEdit {
    startup: { enabled: boolean; colors: [string, string] } | null;
    shutdown: { enabled: boolean; colors: [string, string] } | null;
    idleMin: number | null;
    idleNever: boolean;
    sleepMin: number | null;
    sleepNever: boolean;
  }
  let memory = $state<MemoryEdit | null>(null);
  let memoryLoaded = false;
  /** A save waits to be kept or undone. */
  let confirmKeep = $state(false);
  const memoryKept = $derived(live?.light_memory?.current ?? null);

  function memoryEditOf(kept: LightMemory): MemoryEdit {
    const copy = (e: LightMemory["startup"]) => (e ? { enabled: e.enabled, colors: [...e.colors] as [string, string] } : null);
    const minutes = (s: number | null | undefined) => (s == null || s >= NEVER_S ? null : s / 60);
    return {
      startup: copy(kept.startup),
      shutdown: copy(kept.shutdown),
      idleMin: minutes(kept.idle_s) ?? 10,
      idleNever: kept.idle_s != null && kept.idle_s >= NEVER_S,
      sleepMin: minutes(kept.sleep_s) ?? 15,
      sleepNever: kept.sleep_s != null && kept.sleep_s >= NEVER_S,
    };
  }

  $effect(() => {
    if (memoryLoaded || !live?.light_memory) return;
    memoryLoaded = true;
    memory = memoryEditOf(live.light_memory.current);
  });

  // The editors start from what PeriHub shows, or the last look it showed (kept in its settings, also
  // after a restart, when PeriHub may be waiting for G HUB to quit), or a white fixed colour.
  $effect(() => {
    if (loaded || !live) return;
    loaded = true;
    const look = live.host?.look ?? live.saved_look;
    for (const zone of zones) {
      const shown = look?.zones.find((z) => z.zone === zone.index);
      const perKey = shown?.effect === EFFECT.fixed && zone.location === 1 && !!look?.keys.length;
      edits[zone.index] = {
        effect: perKey ? PER_KEY : (shown?.effect ?? EFFECT.fixed),
        color: shown?.color ?? "#ffffff",
        seconds: shown?.period_ms ? shown.period_ms / 1000 : 5,
        direction: shown?.direction ?? 0,
      };
    }
    for (const group of groups) {
      const key = look?.keys.find(([k]) => group.keys.includes(k));
      groupColors[group.name] = key?.[1] ?? "#ffffff";
    }
    brightness = live.lighting?.brightness ?? null;
  });

  function effectsOf(zone: (typeof zones)[number]) {
    const ids = [...new Set(zone.effects.filter((e) => settableEffect(e.id)).map((e) => canonicalEffect(e.id)))];
    const list = ids.map((id) => ({ value: id, label: effectName(id) }));
    if (zone.location === 1 && lighting.keys.length && zone.effects.some((e) => e.id === EFFECT.fixed)) {
      list.splice(2, 0, { value: PER_KEY, label: t("devices.lights.perKey") });
    }
    return list;
  }

  function look(): LightsLook {
    const out: LightsLook = { zones: [], keys: [] };
    for (const zone of zones) {
      const edit = edits[zone.index];
      if (!edit) continue;
      if (edit.effect === PER_KEY) {
        out.zones.push({ zone: zone.index, effect: EFFECT.fixed, color: edit.color, period_ms: null, direction: null });
        for (const group of groups) {
          for (const key of group.keys) out.keys.push([key, groupColors[group.name] ?? edit.color]);
        }
        continue;
      }
      out.zones.push({
        zone: zone.index,
        effect: edit.effect,
        color: effectTakesColor(edit.effect) ? edit.color : null,
        period_ms: effectTakesPeriod(edit.effect) ? Math.round(edit.seconds * 1000) : null,
        direction: edit.effect === EFFECT.wave ? edit.direction : null,
      });
    }
    return out;
  }

  function allGroups(color: string) {
    for (const group of groups) groupColors[group.name] = color;
  }

  async function run(label: string, task: () => Promise<void>, done: string) {
    busy = label;
    error = message = null;
    try {
      await task();
      message = done;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
    await changed();
  }

  /** Asks for the "No warranty" box once per model, then runs `action`. */
  function guarded(action: () => void, toMemory = false) {
    if (noWarrantyAccepted(toMemory ? memoryWarrantyKey : warrantyKey)) action();
    else {
      waitingMemory = toMemory;
      waiting = action;
    }
  }

  function confirm() {
    const action = waiting;
    waiting = null;
    understood = false;
    acceptNoWarranty(waitingMemory ? memoryWarrantyKey : warrantyKey);
    action?.();
  }

  function show() {
    guarded(() => {
      const wanted = look();
      run(
        host ? t("devices.lights.showing") : t("devices.lights.taking"),
        () => api.logitechDriveLights(receiverId, device.slot, wanted),
        t("devices.lights.shows", { name }),
      );
    });
  }

  function giveBack() {
    run(
      t("devices.lights.givingBack"),
      () => api.logitechGiveBackLights(receiverId, device.slot),
      t("devices.lights.givenBack", { name }),
    );
  }

  function setBrightness() {
    if (brightness === null) return;
    const value = brightness;
    guarded(() =>
      run(t("devices.lights.settingBrightness"), () => api.logitechSetBrightness(receiverId, device.slot, value), t("devices.lights.brightnessSet", { value })),
    );
  }

  /** What differs from what the keyboard keeps now: only that is sent. */
  function memoryChange(): LightMemory {
    const out: LightMemory = {};
    const kept = memoryKept;
    if (!memory || !kept) return out;
    const same = (a: LightMemory["startup"], b: LightMemory["startup"]) =>
      !!a && !!b && a.enabled === b.enabled && a.colors[0] === b.colors[0] && a.colors[1] === b.colors[1];
    if (memory.startup && !same(memory.startup, kept.startup)) out.startup = memory.startup;
    if (memory.shutdown && !same(memory.shutdown, kept.shutdown)) out.shutdown = memory.shutdown;
    const seconds = (min: number | null, never: boolean) => (never ? NEVER_S : Math.max(1, Math.round((min ?? 0) * 60)));
    if (kept.idle_s != null) {
      const idle = seconds(memory.idleMin, memory.idleNever);
      if (idle !== kept.idle_s) out.idle_s = idle;
    }
    if (kept.sleep_s != null) {
      const sleep = seconds(memory.sleepMin, memory.sleepNever);
      if (sleep !== kept.sleep_s) out.sleep_s = sleep;
    }
    return out;
  }

  const memoryChanged = $derived(Object.keys(memoryChange()).length > 0);

  function saveMemory() {
    const change = memoryChange();
    guarded(async () => {
      busy = t("devices.lights.memSaving");
      error = message = null;
      try {
        const saved = await api.logitechSaveLightMemory(receiverId, device.slot, change);
        memory = memoryEditOf(saved.current);
        confirmKeep = true;
        message = t("devices.lights.memSaved", { name });
      } catch (e) {
        error = errorText(e);
      } finally {
        busy = null;
      }
      await changed();
    }, true);
  }

  async function keepMemory() {
    confirmKeep = false;
    let kept = true;
    try {
      kept = await api.logitechKeepLightMemory(receiverId, device.slot);
    } catch (e) {
      error = errorText(e);
    }
    await changed();
    if (kept) return;
    message = null;
    error = t("dialogs.keep.late");
    if (live?.light_memory) memory = memoryEditOf(live.light_memory.current);
  }

  async function undoMemory() {
    confirmKeep = false;
    error = message = null;
    try {
      const back = await api.logitechUndoLightMemory(receiverId, device.slot);
      memory = memoryEditOf(back.current);
      message = t("devices.lights.memUndone", { name });
    } catch (e) {
      error = errorText(e);
    }
    await changed();
  }

  function powerText(power: "full" | "dimmed" | "off"): string {
    if (power === "dimmed") return t("devices.lights.dimmed");
    if (power === "off") return t("devices.lights.off");
    return t("devices.lights.on");
  }
</script>

<div class="col lights">
  {#if readOnly.on}
    <div class="notice info">{t("devices.lights.readOnlyMode", { name })}</div>
  {/if}
  {#if live?.gave_back}
    <div class="notice info">{t("devices.lights.gaveBack", { name, reason: live.gave_back })}</div>
  {/if}
  {#if host}
    <p class="status">
      <b>{t("devices.lights.drives")}</b> · {powerText(host.power)}
      {#if host.retaken}<span class="muted">{t("devices.lights.retaken", { count: host.retaken })}</span>{/if}
    </p>
  {:else if !live?.drive_at_start}
    <p class="small muted">
      {t("devices.lights.intro")}
    </p>
  {/if}
  {#if live?.drive_at_start}
    <p class="small at-start" role="status">
      <b>{t("devices.lights.atStart")}</b>{t("devices.lights.atStartTail", { name })}
      {#if !host && live.waiting}{t("devices.lights.notNow", { reason: live.waiting })}{/if}
      {t("devices.lights.pressToStop", { button: host ? t("devices.lights.giveBack") : t("devices.lights.stopDriving") })}
    </p>
  {/if}

  {#each zones as zone (zone.index)}
    {@const edit = edits[zone.index]}
    {#if edit}
      <fieldset class="col zone">
        <legend>{zoneName(zone.location, device.kind)}</legend>
        <div class="row fields">
          <label class="col">
            <span class="small muted">{t("devices.lights.effect")}</span>
            <select bind:value={edit.effect} disabled={!!busy} aria-label={t("devices.lights.effectZone", { zone: zoneName(zone.location, device.kind) })}>
              {#each effectsOf(zone) as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
            </select>
          </label>
          {#if edit.effect === PER_KEY || effectTakesColor(edit.effect)}
            <label class="col">
              <span class="small muted">{edit.effect === PER_KEY ? t("devices.lights.allKeys") : t("devices.lights.colour")}</span>
              <input
                type="color"
                value={edit.color}
                disabled={!!busy}
                aria-label={t("devices.lights.colourZone", { zone: zoneName(zone.location, device.kind) })}
                oninput={(e) => {
                  edit.color = (e.target as HTMLInputElement).value;
                  if (edit.effect === PER_KEY) allGroups(edit.color);
                }}
              />
            </label>
          {/if}
          {#if effectTakesPeriod(edit.effect)}
            {@const [min, max] = PERIODS[edit.effect]}
            <label class="col">
              <span class="small muted">{t("devices.lights.round")}</span>
              <input type="number" {min} {max} step="0.5" bind:value={edit.seconds} disabled={!!busy} aria-label={t("devices.lights.seconds")} />
            </label>
          {/if}
          {#if edit.effect === EFFECT.wave}
            {@const caps = zone.effects.find((e) => canonicalEffect(e.id) === EFFECT.wave)?.caps ?? 0}
            <label class="col">
              <span class="small muted">{t("devices.lights.direction")}</span>
              <select bind:value={edit.direction} disabled={!!busy} aria-label={t("devices.lights.direction")}>
                {#each waveDirections(caps) as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
              </select>
            </label>
          {/if}
        </div>
        {#if edit.effect === PER_KEY}
          <div class="groups">
            {#each groups as group (group.name)}
              <label class="row group">
                <input
                  type="color"
                  value={groupColors[group.name] ?? edit.color}
                  disabled={!!busy}
                  aria-label={group.name}
                  oninput={(e) => (groupColors[group.name] = (e.target as HTMLInputElement).value)}
                />
                {group.name} <span class="muted small">({group.keys.length})</span>
              </label>
            {/each}
          </div>
        {/if}
      </fieldset>
    {/if}
  {/each}

  <div class="row actions">
    <button class="primary" disabled={!!busy || readOnly.on} onclick={show}>{host ? t("devices.lights.showOnKeyboard") : t("devices.lights.driveLights")}</button>
    {#if host}
      <button disabled={!!busy || readOnly.on} onclick={giveBack}>{t("devices.lights.giveBack")}</button>
    {:else if live?.drive_at_start}
      <button disabled={!!busy} onclick={giveBack}>{t("devices.lights.stopDriving")}</button>
    {/if}
    <span class="grow"></span>
    {#if busy}
      <span class="muted small" role="status">{busy}</span>
    {:else if message}
      <span class="saved small" role="status">{message}</span>
    {/if}
  </div>

  {#if lighting.brightness && brightness !== null}
    {@const b = lighting.brightness}
    <div class="row actions">
      <label class="row grow bright">
        {t("devices.lighting.brightness")}
        <input type="range" min={b.min} max={b.max} step="1" bind:value={brightness} disabled={!!busy} aria-label={t("devices.lighting.brightness")} />
        <span class="value">{brightness}</span>
      </label>
      <button disabled={!!busy || readOnly.on || brightness === live?.lighting?.brightness} onclick={setBrightness}>{t("devices.lights.setBrightness")}</button>
    </div>
    <p class="small muted">{t("devices.lights.keepsBrightness", { name })}</p>
  {/if}

  {#if live?.light_memory && memory}
    <fieldset class="col zone memory">
      <legend>{t("devices.lights.memTitle")}</legend>
      <p class="small muted">{t("devices.lights.memIntro", { name })}</p>
      <div class="row fields">
        {#each [["startup", t("devices.lights.memStartup")], ["shutdown", t("devices.lights.memShutdown")]] as const as [which, label] (which)}
          {@const effect = memory[which]}
          {#if effect}
            <div class="col">
              <label class="row"><input type="checkbox" bind:checked={effect.enabled} disabled={!!busy || confirmKeep || readOnly.on} /> {label}</label>
              <div class="row">
                <input type="color" bind:value={effect.colors[0]} disabled={!!busy || confirmKeep || readOnly.on || !effect.enabled} aria-label={t("devices.lights.memColourA", { label })} />
                <input type="color" bind:value={effect.colors[1]} disabled={!!busy || confirmKeep || readOnly.on || !effect.enabled} aria-label={t("devices.lights.memColourB", { label })} />
              </div>
            </div>
          {/if}
        {/each}
        {#if memoryKept?.idle_s != null}
          <div class="col">
            <label class="col">
              <span class="small muted">{t("devices.lights.memDim")}</span>
              <input type="number" min="0.5" max="1000" step="0.5" bind:value={memory.idleMin} disabled={!!busy || confirmKeep || readOnly.on || memory.idleNever} aria-label={t("devices.lights.memDim")} />
            </label>
            <label class="row small"><input type="checkbox" bind:checked={memory.idleNever} disabled={!!busy || confirmKeep || readOnly.on} /> {t("devices.lights.memNever")}</label>
          </div>
        {/if}
        {#if memoryKept?.sleep_s != null}
          <div class="col">
            <label class="col">
              <span class="small muted">{t("devices.lights.memOff")}</span>
              <input type="number" min="0.5" max="1000" step="0.5" bind:value={memory.sleepMin} disabled={!!busy || confirmKeep || readOnly.on || memory.sleepNever} aria-label={t("devices.lights.memOff")} />
            </label>
            <label class="row small"><input type="checkbox" bind:checked={memory.sleepNever} disabled={!!busy || confirmKeep || readOnly.on} /> {t("devices.lights.memNever")}</label>
          </div>
        {/if}
      </div>
      <div class="row actions">
        <button disabled={!!busy || confirmKeep || readOnly.on || !memoryChanged} onclick={saveMemory}>{t("devices.lights.memSave")}</button>
      </div>
    </fieldset>
  {/if}

  {#if confirmKeep}
    <KeepChangesDialog
      model={name}
      checkText={t("devices.lights.memCheck")}
      undoText={t("devices.lights.memUndoText")}
      onkeep={keepMemory}
      onundo={undoMemory}
    />
  {/if}

  {#if waiting}
    <div class="ask col">
      <p>
        <b>{t(waitingMemory ? "devices.lights.memAskTitle" : "devices.lights.askTitle", { name })}</b> {t(waitingMemory ? "devices.lights.memAskBody" : "devices.lights.askBody")}
      </p>
      <NoWarranty device={logitechName(name)} bind:accepted={understood} />
      <div class="row end">
        <button onclick={() => ((waiting = null), (understood = false))}>{t("devices.qmk.cancel")}</button>
        <button class="primary" disabled={!understood || readOnly.on} onclick={confirm}>{t("devices.lights.continue")}</button>
      </div>
    </div>
  {/if}
  {#if error}<div class="notice error">{error}</div>{/if}
</div>

<style>
  .lights {
    gap: 12px;
    margin-top: 14px;
  }

  p {
    margin: 0;
  }

  .zone {
    gap: 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    padding: 10px 14px 14px;
    margin: 0;
  }

  legend {
    padding: 0 6px;
    color: var(--muted);
  }

  .fields {
    gap: 16px;
    flex-wrap: wrap;
    align-items: flex-end;
  }

  .fields label {
    gap: 4px;
  }

  .fields input[type="number"] {
    width: 90px;
  }

  .groups {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
    gap: 6px 16px;
  }

  .group {
    gap: 8px;
    align-items: center;
  }

  .actions {
    gap: 8px;
    align-items: center;
  }

  .bright {
    gap: 10px;
    align-items: center;
  }

  .bright input {
    flex: 1;
    max-width: 260px;
  }

  .value {
    min-width: 3ch;
    font-variant-numeric: tabular-nums;
  }

  .ask {
    gap: 10px;
  }

  .at-start {
    color: var(--muted);
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
  }
</style>
