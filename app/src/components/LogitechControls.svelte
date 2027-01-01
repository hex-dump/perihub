<script lang="ts">
  // The wheels, buttons and Easy-Switch of a Logitech device PeriHub knows by its features, such as the MX
  // Master 3S (HID++ 0x2110 SmartShift, 0x2121 high-resolution wheel, 0x2150 thumb wheel, 0x1b04 buttons,
  // 0x1814 Easy-Switch). Changes are experimental: they go to the device's RAM, and PeriHub sets them again
  // every time the device connects. Easy-Switch is only read: switching would take the device away.
  import { api, errorText, type ButtonRule, type ControlChange, type LogitechLive, type MouseControl } from "../lib/api";
  import { t } from "../lib/i18n/index.svelte";
  import { THUMB_WHEEL, controlName, logitechName } from "../lib/logitechFeatures";
  import { acceptNoWarranty, noWarrantyAccepted } from "../lib/noWarranty";
  import { readOnly } from "../lib/readOnly.svelte";
  import LogitechActions from "./LogitechActions.svelte";
  import NoWarranty from "./NoWarranty.svelte";
  import Status from "./Status.svelte";

  interface Props {
    receiverId: number;
    slot: number;
    /** The device's name, such as "MX Master 3S For Business". */
    name: string;
    /** "mouse", "keyboard"… */
    kind: string;
    live: LogitechLive;
    /** PeriHub has the device open (it answers). */
    open: boolean;
    /** Reads the device again once a change is done. */
    changed: () => Promise<void>;
  }

  let { receiverId, slot, name, kind, live, open, changed }: Props = $props();

  const controls = $derived(live.controls!);
  const changeable = $derived(!!live.controls_changeable && open);
  /** The wheels and buttons, which PeriHub never changes on a keyboard: there only its Fn keys and backlight. */
  const wheels = $derived(changeable && !live.fn_keys_only);
  const saved = $derived(live.saved_controls);
  const anySaved = $derived(
    live.restore_available || !!saved &&
      (saved.smartshift !== null ||
        saved.high_resolution !== null ||
        saved.wheel_inverted !== null ||
        saved.thumb_inverted !== null ||
        (saved.hires_scrolling ?? null) !== null ||
        (saved.fn_media_first ?? null) !== null ||
        saved.remaps.length > 0 || !!saved.actions?.length),
  );
  /** The "No warranty" box is asked once per model, apart from the DPI's. */
  const warrantyKey = $derived(`controls:${name}`);

  // What the page shows for each setting, from what the device reports until the user changes it.
  let freeSpin = $state<boolean | null>(null);
  let threshold = $state<number | null>(null);
  let alwaysRatchet = $state<boolean | null>(null);
  let highRes = $state<boolean | null>(null);
  let wheelInverted = $state<boolean | null>(null);
  let thumbInverted = $state<boolean | null>(null);
  // The older high-resolution scrolling switch (0x2120) and the Fn key swap of office devices.
  let legacyHires = $state<boolean | null>(null);
  /** F1–F12 give the standard F keys without Fn: the opposite of the device's "media first" bit. */
  let standardF = $state<boolean | null>(null);
  let lightOn = $state<boolean | null>(null);
  let lightLevel = $state<number | null>(null);

  // Before the controls are drawn: a bound checkbox turns a null into false, and the device's value would never show.
  $effect.pre(() => {
    const s = controls.smartshift;
    if (s && freeSpin === null) {
      freeSpin = s.free_spin;
      alwaysRatchet = s.threshold === 255;
      threshold = s.threshold === 255 ? s.default_threshold || 10 : s.threshold;
    }
    const w = controls.hires_wheel;
    if (w && highRes === null) {
      highRes = w.high_resolution;
      wheelInverted = w.inverted;
    }
    if (controls.thumbwheel && thumbInverted === null) thumbInverted = controls.thumbwheel.inverted;
    if (controls.hires_scrolling != null && legacyHires === null) legacyHires = controls.hires_scrolling;
    if (controls.fn_swap && standardF === null) standardF = !controls.fn_swap.media_first;
    if (controls.backlight && lightOn === null) {
      lightOn = controls.backlight.on;
      lightLevel = controls.backlight.level;
    }
  });

  let busy = $state<string | null>(null);
  let error = $state<string | null>(null);
  let message = $state<string | null>(null);
  /** The change waiting for the "No warranty" box. */
  let pending = $state<(() => void) | null>(null);
  let pendingLight = $state(false);
  let understood = $state(false);

  /** The question and the result are under the buttons, out of sight when a keyboard lists many. */
  let answer = $state<HTMLElement | null>(null);
  $effect(() => {
    if (pending || error || message) answer?.scrollIntoView?.({ block: "nearest" });
  });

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
    // Shown again from what the device reports now.
    freeSpin = highRes = thumbInverted = legacyHires = standardF = lightOn = null;
  }

  function guarded(task: () => void) {
    if (busy || readOnly.on || !changeable) return;
    if (noWarrantyAccepted(warrantyKey)) task();
    else pending = task;
  }

  function send(change: ControlChange, label: string) {
    pendingLight = change.kind === "backlight";
    guarded(() => run(t("devices.mx.sending", { kind }), () => api.logitechSetControl(receiverId, slot, change), label));
  }

  function saveRules(rules: ButtonRule[]) {
    guarded(() => run(t("devices.mx.updatingActions"), () => api.logitechSetActions(receiverId, slot, rules), t("devices.mx.actionsSaved")));
  }

  function confirm() {
    const p = pending;
    pending = null;
    understood = false;
    acceptNoWarranty(warrantyKey);
    if (!readOnly.on && changeable) p?.();
  }

  function setWheel() {
    if (freeSpin === null || threshold === null) return;
    const value = alwaysRatchet ? 255 : Math.round(threshold);
    send({ kind: "smart_shift", free_spin: freeSpin, threshold: value }, t("devices.mx.ratchetSet"));
  }

  function setScroll() {
    if (highRes === null || wheelInverted === null) return;
    send({ kind: "hires_wheel", high_resolution: highRes, inverted: wheelInverted }, t("devices.mx.scrollingSet"));
  }

  function setThumb() {
    if (thumbInverted === null) return;
    send({ kind: "thumbwheel", inverted: thumbInverted }, t("devices.mx.thumbSet"));
  }

  function setLegacyHires() {
    if (legacyHires === null) return;
    send({ kind: "hires_scrolling", on: legacyHires }, t("devices.mx.legacyHiresSet"));
  }

  function setFnSwap() {
    if (standardF === null) return;
    send({ kind: "fn_swap", media_first: !standardF }, t("devices.mx.fnSet"));
  }

  function setBacklight() {
    if (lightOn === null || lightLevel === null) return;
    send({ kind: "backlight", on: lightOn, level: lightLevel }, t("devices.mx.backlightSet"));
  }

  function remap(control: MouseControl, to: number) {
    const done = to === control.cid
      ? t("devices.mx.ownAgain", { control: controlName(control.cid) })
      : t("devices.mx.nowDoes", { control: controlName(control.cid), target: controlName(to) });
    send({ kind: "remap", control: control.cid, to }, done);
  }

  function reset() {
    run(
      t("devices.mx.puttingBack", { kind }),
      () => api.logitechResetControls(receiverId, slot),
      t("devices.mx.backDone", { kind }),
    );
  }

  const diverted = (c: MouseControl) => c.reporting !== null && (c.reporting & 0x15) !== 0;
  const thumbTaken = $derived(!!live.taken_buttons?.includes(THUMB_WHEEL));
  const thresholdOk = $derived(threshold !== null && threshold >= 1 && threshold <= 254);
</script>

<section class="card">
  <h2>
    {t("devices.mx.title")}
    {#if live.controls_changeable}
      <Status kind="experimental" label={t("devices.peripheral.statusExperimental")} chip />
    {:else}
      <Status kind="readonly" label={t("devices.peripheral.statusReadOnly")} chip />
    {/if}
  </h2>
  {#if !open}
    <p class="muted">{t("devices.mx.asleep", { name })}</p>
  {:else if live.controls_changeable && live.fn_keys_only}
    <p class="small muted">{t((controls.fn_swap?.host ?? null) === null ? "devices.mx.fnAgain" : "devices.mx.fnKept")}</p>
  {:else if live.controls_changeable}
    <p class="small muted">{t("devices.mx.changeableNote", { kind })} {t("devices.mx.feedback")}</p>
  {:else}
    <p class="small muted">{t("devices.mx.readOnlyNote", { kind })}</p>
  {/if}

  {#if controls.smartshift}
    {@const s = controls.smartshift}
    <h3>{t("devices.mx.smartShiftTitle")}</h3>
    <p class="small muted">
      {t("devices.mx.ratchetNow", {
        state: s.free_spin
          ? t("devices.mx.stateFreeSpin")
          : s.threshold === 255 ? t("devices.mx.stateAlways") : t("devices.mx.statePast", { threshold: s.threshold }),
        kind,
        threshold: s.default_threshold,
      })}
    </p>
    {#if wheels}
      <div class="row field">
        <select bind:value={freeSpin} disabled={!!busy} aria-label={t("devices.mx.wheelMode")}>
          <option value={false}>{t("devices.mx.ratchet")}</option>
          <option value={true}>{t("devices.mx.freeSpin")}</option>
        </select>
        {#if freeSpin === false}
          <label class="row inline">
            <input type="checkbox" bind:checked={alwaysRatchet} disabled={!!busy} /> {t("devices.mx.alwaysRatchet")}
          </label>
          {#if !alwaysRatchet}
            <label class="row inline">
              {t("devices.mx.spinsPast")}
              <input type="number" min="1" max="254" step="1" bind:value={threshold} disabled={!!busy} aria-label={t("devices.mx.threshold")} />
            </label>
          {/if}
        {/if}
        <button class="primary" disabled={!!busy || readOnly.on || (freeSpin === false && !alwaysRatchet && !thresholdOk)} onclick={setWheel}>
          {t("devices.mx.setRatchet")}
        </button>
      </div>
      <p class="small muted">{t("devices.mx.thresholdHint")}</p>
    {/if}
  {/if}

  {#if controls.hires_wheel}
    {@const w = controls.hires_wheel}
    <h3>{t("devices.mx.scrollingTitle")}</h3>
    <p class="small muted">
      {t("devices.mx.scrollNow", {
        hires: t(w.high_resolution ? "devices.mx.on" : "devices.mx.off"),
        steps: w.multiplier,
        direction: t(w.inverted ? "devices.mx.otherWay" : "devices.mx.normalDirection"),
      })}
      {#if w.ratchet !== null}{t("devices.mx.ratchetSwitch", { state: t(w.ratchet ? "devices.mx.ratcheted" : "devices.mx.free") })}{/if}
      {#if w.diverted}{t("devices.mx.wheelDiverted")}{/if}
    </p>
    {#if wheels}
      <div class="row field">
        <label class="row inline"><input type="checkbox" bind:checked={highRes} disabled={!!busy} /> {t("devices.mx.highRes")}</label>
        {#if w.has_invert}
          <label class="row inline">
            <input type="checkbox" bind:checked={wheelInverted} disabled={!!busy} /> {t("devices.mx.scrollOtherWay")}
          </label>
        {/if}
        <button class="primary" disabled={!!busy || readOnly.on} onclick={setScroll}>{t("devices.mx.setScrolling")}</button>
      </div>
      <p class="small muted">{t("devices.mx.highResHint")}</p>
    {/if}
  {/if}

  {#if controls.hires_scrolling != null}
    <h3>{t("devices.mx.legacyHiresTitle")}</h3>
    <p class="small muted">
      {t("devices.mx.legacyHiresNow", { state: t(controls.hires_scrolling ? "devices.mx.on" : "devices.mx.off") })}
    </p>
    {#if wheels}
      <div class="row field">
        <label class="row inline"><input type="checkbox" bind:checked={legacyHires} disabled={!!busy} /> {t("devices.mx.highRes")}</label>
        <button class="primary" disabled={!!busy || readOnly.on} onclick={setLegacyHires}>{t("devices.mx.setScrolling")}</button>
      </div>
    {/if}
  {/if}

  {#if controls.backlight}
    <h3>{t("devices.logitech.backlight")}</h3>
    {#if changeable}
      <p class="small muted">{t("devices.mx.backlightNote")}</p>
      <div class="row field">
        <label class="row inline"><input type="checkbox" bind:checked={lightOn} disabled={!!busy} /> {t("devices.mx.backlightOn")}</label>
        <input type="range" min="0" max={controls.backlight.levels - 1} step="1" bind:value={lightLevel} disabled={!!busy || !lightOn} aria-label={t("devices.mx.backlightLevel")} />
        <span class="small muted">{lightLevel} / {controls.backlight.levels - 1}</span>
        <button class="primary" disabled={!!busy || readOnly.on} onclick={setBacklight}>{t("devices.mx.backlightApply")}</button>
      </div>
    {/if}
  {/if}

  {#if controls.fn_swap}
    <h3>{t("devices.mx.fnTitle")}</h3>
    <p class="small muted">
      {t(controls.fn_swap.media_first ? "devices.mx.fnMedia" : "devices.mx.fnStandard")}
    </p>
    {#if changeable}
      <div class="row field">
        <label class="row inline"><input type="checkbox" bind:checked={standardF} disabled={!!busy} /> {t("devices.mx.fnLabel")}</label>
        <button class="primary" disabled={!!busy || readOnly.on} onclick={setFnSwap}>{t("devices.mx.fnApply")}</button>
      </div>
    {/if}
  {/if}

  {#if controls.thumbwheel}
    {@const thumb = controls.thumbwheel}
    <h3>{t("devices.mx.thumbTitle")}</h3>
    <p class="small muted">
      {t("devices.mx.thumbNow", { direction: t(thumb.inverted ? "devices.mx.otherWay" : "devices.mx.normalDirection") })}
      {#if thumbTaken}{t("devices.mx.thumbTaken")}{:else if thumb.diverted}{t("devices.mx.thumbDiverted")}{/if}
    </p>
    {#if wheels}
      <div class="row field">
        <label class="row inline">
          <input type="checkbox" bind:checked={thumbInverted} disabled={!!busy} /> {t("devices.mx.scrollOtherWay")}
        </label>
        <button class="primary" disabled={!!busy || readOnly.on} onclick={setThumb}>{t("devices.mx.setThumb")}</button>
      </div>
    {/if}
  {/if}

  {#if controls.controls.length}
    <h3>{t("devices.mx.buttonsTitle")}</h3>
    <table class="buttons">
      <tbody>
        {#each controls.controls as control (control.cid)}
          <tr>
            <th scope="row">{controlName(control.cid)}</th>
            <td>
              {#if wheels && control.targets.length}
                <select
                  aria-label={t("devices.mx.whatDoes", { control: controlName(control.cid) })}
                  value={control.mapped_to}
                  disabled={!!busy || readOnly.on}
                  onchange={(e) => remap(control, Number((e.currentTarget as HTMLSelectElement).value))}
                >
                  {#each control.targets as target (target)}
                    <option value={target}>{target === control.cid ? t("devices.mx.ownAction") : controlName(target)}</option>
                  {/each}
                </select>
              {:else if control.mapped_to !== control.cid}
                {t("devices.mx.does", { control: controlName(control.mapped_to) })}
              {:else}
                <span class="muted">{t(control.targets.length ? "devices.mx.ownAction" : "devices.mx.fixed")}</span>
              {/if}
              {#if live.taken_buttons?.includes(control.cid)}<span class="small muted"> · {t("devices.mx.handled")}</span>{:else if diverted(control)}<span class="small muted"> · {t("devices.mx.takenByOther")}</span>{/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="small muted">{t("devices.mx.buttonsHint", { kind })}</p>
  {/if}

  {#if wheels && live.actions_changeable}
    <LogitechActions eligible={live.software_buttons ?? []} controls={controls.controls} rules={saved?.actions ?? []} taken={live.taken_buttons ?? []}
      disabled={!!busy || readOnly.on || !!pending} dpi={live.dpi !== null}
      thumb={!!controls.thumbwheel && (!controls.thumbwheel.diverted || thumbTaken)} save={saveRules} />
  {:else if wheels}
    <h3>{t("devices.mx.actionsTitle")} <Status kind="idle" label={t("devices.mx.needsReport")} chip /></h3>
    <p class="small muted">{t("devices.mx.actionsNeedReport", { kind })}</p>
  {/if}
  {#if live.buttons_waiting}<p role="status">{t("devices.mx.waiting", { reason: live.buttons_waiting })}</p>{/if}
  {#if live.controls_error}<p class="notice error" role="alert">{live.controls_error}</p>{/if}
  {#each [...controls.read_errors, ...(controls.office_errors ?? [])] as problem}<p class="notice error">{problem}</p>{/each}

  {#if open && (changeable || live.restore_available) && anySaved}
    <div class="row end">
      <button disabled={!!busy || readOnly.on} onclick={reset}>{t("devices.mx.backToOwn")}</button>
    </div>
  {/if}
  <div bind:this={answer}>
  {#if busy}
    <p class="muted small" role="status">{busy}</p>
  {:else if message}
    <p class="saved small" role="status">{message}</p>
  {/if}
  {#if pending}
    <div class="ask col">
      <p>
        {#if live.fn_keys_only}
          <b>{t(pendingLight ? "devices.mx.backlightAsk" : "devices.mx.fnAsk", { name })}</b> {t("devices.mx.fnAskBody", { button: t("devices.mx.backToOwn") })}
        {:else}
          <b>{t("devices.mx.ask", { name })}</b> {t("devices.mx.askBody", { kind })}
        {/if}
      </p>
      <NoWarranty device={logitechName(name)} bind:accepted={understood} />
      <div class="row end">
        <button onclick={() => ((pending = null), (understood = false))}>{t("devices.qmk.cancel")}</button>
        <button class="primary" disabled={!understood || readOnly.on} onclick={confirm}>{t("devices.mx.changeIt")}</button>
      </div>
    </div>
  {/if}
  {#if error}<div class="notice error" role="alert">{error}</div>{/if}
  </div>
</section>

<style>
  h2 {
    margin: 0 0 12px;
    font-size: 1rem;
  }

  h3 {
    margin: 14px 0 6px;
    font-size: 0.9rem;
  }

  .card {
    margin-top: 16px;
  }

  .field {
    gap: 10px;
    align-items: center;
    flex-wrap: wrap;
    margin-bottom: 6px;
  }

  .inline {
    gap: 6px;
    align-items: center;
  }

  .field input[type="number"] {
    width: 80px;
  }

  .buttons {
    border-collapse: collapse;
    margin-bottom: 8px;
  }

  .buttons th {
    text-align: left;
    font-weight: normal;
    color: var(--muted);
    padding: 4px 24px 4px 0;
  }

  .buttons td {
    padding: 4px 0;
  }

  .ask {
    gap: 10px;
    margin-top: 12px;
  }

  .end {
    justify-content: flex-end;
    gap: 8px;
    margin-top: 10px;
  }

  p {
    margin: 0 0 10px;
  }
</style>
