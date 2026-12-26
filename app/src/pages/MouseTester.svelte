<script lang="ts">
  // Tests of the mouse in this window: polling rate, DPI and clicks. Read-only: nothing is sent to the
  // mouse, the page only looks at the events the window receives.
  import Rail, { type RailItem } from "../components/Rail.svelte";
  import { onMount } from "svelte";
  import { t } from "../lib/i18n/index.svelte";
  import Term from "../components/Term.svelte";
  import {
    buttonNames,
    CHATTER_MS,
    DOUBLE_MS,
    ClickTracker,
    PollingMeter,
    pollingSource,
    countsPerInch,
    refreshRate,
    type ClickKind,
    type DpiSource,
  } from "../lib/mouseTest";

  const REFRESH_EVERY_MS = 200;
  const LOG_LINES = 8;

  const source = pollingSource({
    raw: "onpointerrawupdate" in window,
    coalesced: typeof PointerEvent !== "undefined" && typeof PointerEvent.prototype.getCoalescedEvents === "function",
  });
  const meter = new PollingMeter({ source });
  let stats = $state(meter.stats());
  let refresh = $state<number | null>(null);
  let moving = $state(false);

  function onPointer(e: PointerEvent) {
    if (e.pointerType !== "mouse") return;
    moving = true;
    if (source === "coalesced") {
      const list = e.getCoalescedEvents();
      const events = list.length > 0 ? list : [e];
      meter.noteBurst(events.length);
      for (const c of events) meter.add(c.timeStamp);
    } else {
      meter.add(e.timeStamp);
    }
  }

  let pollArea = $state<HTMLElement>();
  $effect(() => {
    // pointerrawupdate is not in the DOM typings of every setup, so the listener is added by hand.
    const area = pollArea;
    if (!area) return;
    const type = source === "raw" ? "pointerrawupdate" : "pointermove";
    area.addEventListener(type, onPointer as EventListener);
    return () => area.removeEventListener(type, onPointer as EventListener);
  });

  function resetPolling() {
    meter.reset();
    stats = meter.stats();
    moving = false;
  }

  // --- DPI ---

  type DpiState = "idle" | "measuring" | "done";
  let dpiArea = $state<HTMLElement>();
  let distance = $state(10);
  let dpiState = $state<DpiState>("idle");
  let dpiSource = $state<DpiSource>("pointer");
  let dpiNote = $state<string | null>(null);
  let dx = $state(0);
  let dy = $state(0);
  const counts = $derived(Math.hypot(dx, dy));
  const cpi = $derived(countsPerInch(counts, distance));

  function onMove(e: MouseEvent) {
    dx += e.movementX;
    dy += e.movementY;
  }

  function onLockChange() {
    if (dpiState === "measuring" && document.pointerLockElement !== dpiArea) finish();
  }

  async function startDpi() {
    dx = 0;
    dy = 0;
    dpiNote = null;
    dpiSource = "pointer";
    dpiState = "measuring";
    const area = dpiArea;
    if (!area?.requestPointerLock) return;
    // Raw counts need a lock without the system's adjustments (the pointer speed and acceleration).
    try {
      await (area.requestPointerLock({ unadjustedMovement: true }) as unknown as Promise<void> | undefined);
      if (document.pointerLockElement === area) dpiSource = "raw";
    } catch {
      try {
        await (area.requestPointerLock() as unknown as Promise<void> | undefined);
      } catch {
        // No lock: the movement over the box is used.
      }
    }
  }

  function finish() {
    if (dpiState !== "measuring") return;
    dpiState = "done";
    if (document.pointerLockElement) document.exitPointerLock();
  }

  function onDpiKey(e: KeyboardEvent) {
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      if (dpiState === "measuring") finish();
      else startDpi();
    }
  }

  // --- Clicks ---

  const clicks = new ClickTracker();
  let clickRows = $state<{ button: number; presses: number; doubles: number; chatter: number; shortest: number | null }[]>([]);
  let log = $state<{ id: number; button: number; gap: number | null; kind: ClickKind }[]>([]);
  let logId = 0;

  function onClick(e: MouseEvent) {
    e.preventDefault();
    const kind = clicks.press(e.button, e.timeStamp);
    const s = clicks.get(e.button)!;
    log = [{ id: logId++, button: e.button, gap: s.last, kind }, ...log].slice(0, LOG_LINES);
    clickRows = clicks.buttons().map((button) => ({ button, ...clicks.get(button)! }));
  }

  /** Stops the extra buttons from going back or forward in the page, and the menu from opening. */
  const quiet = (e: Event) => e.preventDefault();

  function resetClicks() {
    clicks.reset();
    clickRows = [];
    log = [];
  }

  const buttonName = (b: number) => buttonNames()[b] ?? t("mouse.button.generic", { n: b + 1 });
  const hz = (n: number) => (n >= 100 ? Math.round(n) : n.toFixed(1)).toString();
  const worn = $derived(clickRows.filter((r) => r.chatter > 0));

  onMount(() => {
    const timer = setInterval(() => document.hidden || (stats = meter.stats()), REFRESH_EVERY_MS);
    // The screen refresh, to tell a mouse apart from a window that reports once for each frame.
    const gaps: number[] = [];
    let frame = 0;
    let before = 0;
    const tick = (t: number) => {
      if (before) gaps.push(t - before);
      if (gaps.length > 120) gaps.shift();
      before = t;
      if (gaps.length % 20 === 10) {
        refresh = refreshRate(gaps);
        meter.setRefresh(refresh);
      }
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    document.addEventListener("pointerlockchange", onLockChange);
    document.addEventListener("mousemove", onMove);
    return () => {
      clearInterval(timer);
      cancelAnimationFrame(frame);
      document.removeEventListener("pointerlockchange", onLockChange);
      document.removeEventListener("mousemove", onMove);
      if (document.pointerLockElement) document.exitPointerLock();
    };
  });

  let section = $state("polling");
  const sections: RailItem[] = $derived([
    { id: "polling", label: t("mouse.perf.pollingRate"), icon: "pulse" },
    { id: "dpi", label: t("mouse.tester.dpiCheck"), icon: "dpi" },
    { id: "clicks", label: t("mouse.tester.clickTest"), icon: "mouse" },
  ]);
</script>

<header class="page-head">
  <h1>{t("mouse.tester.title")}</h1>
</header>

<p class="lead">
  {t("mouse.tester.lead")}
</p>

<Rail label={t("mouse.tester.title")} items={sections} at={section} onpick={(id) => (section = id)}>
  <section class="card col" hidden={section !== "polling"}>
    <div class="row">
      <h2 class="grow"><Term term="polling">{t("mouse.perf.pollingRate")}</Term></h2>
      <button type="button" class="tiny" onclick={resetPolling}>{t("mouse.tester.reset")}</button>
    </div>
    <p class="muted small">
      {t("mouse.tester.pollingHelp")}
    </p>
    <div class="pad" role="application" aria-label={t("mouse.tester.moveHere")} bind:this={pollArea}>
      {#if !moving}<span class="muted">{t("mouse.tester.moveHere")}</span>{/if}
    </div>

    {#if source === "frames"}
      <div class="notice warn">
        <b>{t("mouse.tester.frames.title")}</b> {t("mouse.tester.frames.body", { times: refresh ? Math.round(refresh) : "60" })}
      </div>
    {:else if stats.verdict === "capped"}
      <div class="notice warn"><b>{t("mouse.tester.capped.title")}</b> {stats.reason} {t("mouse.tester.capped.none")}</div>
    {:else if source === "coalesced"}
      <div class="notice info">
        {t("mouse.tester.coalesced")}
      </div>
    {/if}

    {#if source !== "frames" && stats.verdict !== "capped"}
      <div class="stats">
        <div class="stat"><span class="muted small">{t("mouse.tester.now")}</span><b>{stats.verdict === "ok" ? hz(stats.live) : "–"}</b><span class="muted small">Hz</span></div>
        <div class="stat"><span class="muted small">{t("mouse.tester.average")}</span><b>{stats.verdict === "ok" ? hz(stats.average) : "–"}</b><span class="muted small">Hz</span></div>
        <div class="stat"><span class="muted small">{t("mouse.tester.lowest")}</span><b>{stats.verdict === "ok" && stats.min ? hz(stats.min) : "–"}</b><span class="muted small">Hz</span></div>
        <div class="stat"><span class="muted small">{t("mouse.tester.highest")}</span><b>{stats.verdict === "ok" && stats.max ? hz(stats.max) : "–"}</b><span class="muted small">Hz</span></div>
      </div>
      {#if stats.verdict === "waiting"}
        <p class="muted small">{moving ? t("mouse.tester.keepMoving") : t("mouse.tester.waiting")}</p>
      {/if}
    {/if}
  </section>

  <section class="card col" hidden={section !== "dpi"}>
    <h2>{t("mouse.tester.dpiCheck")}</h2>
    <p class="muted small">
      {t("mouse.tester.dpiHelp")}
    </p>
    <label class="row small">
      {t("mouse.tester.distance")}
      <input type="number" min="1" max="100" step="0.5" bind:value={distance} disabled={dpiState === "measuring"} />
      {t("mouse.tester.cm")}
    </label>
    <div
      class="pad dpi"
      class:live={dpiState === "measuring"}
      role="button"
      tabindex="0"
      aria-label={t("mouse.tester.dpiArea")}
      bind:this={dpiArea}
      onclick={() => (dpiState === "measuring" ? finish() : startDpi())}
      onkeydown={onDpiKey}
    >
      {#if dpiState === "measuring"}
        <span><b>{Math.round(counts)}</b> {t("mouse.tester.countsStop")}</span>
      {:else if dpiState === "done"}
        <span>{t("mouse.tester.again")}</span>
      {:else}
        <span class="muted">{t("mouse.tester.start")}</span>
      {/if}
    </div>
    <div class="ruler" aria-hidden="true">
      {#each Array.from({ length: 11 }, (_, i) => i) as i (i)}<span class="tick" style:left="{i * 10}%"><i>{i * 10}%</i></span>{/each}
    </div>
    {#if dpiState === "done"}
      {#if cpi}
        <div class="stats">
          <div class="stat"><span class="muted small">{t("mouse.tester.counts")}</span><b>{Math.round(counts)}</b></div>
          <div class="stat"><span class="muted small">{t("mouse.tester.distance")}</span><b>{distance}</b><span class="muted small">{t("mouse.tester.cm")}</span></div>
          <div class="stat"><span class="muted small">{t("mouse.tester.measured")}</span><b>{dpiSource === "raw" ? "" : "≈ "}{Math.round(cpi)}</b><span class="muted small">{t("mouse.perf.dpi")}</span></div>
        </div>
      {:else}
        <p class="muted small">{t("mouse.tester.noMovement")}</p>
      {/if}
      {#if dpiSource === "raw"}
        <p class="muted small">
          {t("mouse.tester.raw")}
          {#if window.devicePixelRatio !== 1}
            {t("mouse.tester.scaling", { percent: Math.round(window.devicePixelRatio * 100) })}
          {/if}
        </p>
      {:else}
        <div class="notice warn">
          <b>{t("mouse.tester.approx.title")}</b> {t("mouse.tester.approx.body")}
        </div>
      {/if}
      <p class="muted small">{t("mouse.tester.dpiTolerance")}</p>
    {/if}
    {#if dpiNote}<p class="muted small">{dpiNote}</p>{/if}
  </section>

  <section class="card col" hidden={section !== "clicks"}>
    <div class="row">
      <h2 class="grow">{t("mouse.tester.clickTest")}</h2>
      <button type="button" class="tiny" onclick={resetClicks}>{t("mouse.tester.reset")}</button>
    </div>
    <p class="muted small">
      {t("mouse.tester.clickHelp", { chatter: CHATTER_MS, double: DOUBLE_MS })}
    </p>
    <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
    <div
      class="pad"
      role="application"
      aria-label={t("mouse.tester.clickArea")}
      onmousedown={onClick}
      onmouseup={quiet}
      onauxclick={quiet}
      oncontextmenu={quiet}
    >
      <span class="muted">{t("mouse.tester.clickHere")}</span>
    </div>
    {#if worn.length > 0}
      <div class="notice error" role="alert">
        <b>{t("mouse.tester.unwanted")}</b>
        {worn.map((r) => t("mouse.tester.buttonCount", { button: buttonName(r.button), n: r.chatter })).join(", ")}. {t("mouse.tester.unwantedHint")}
      </div>
    {:else if clickRows.length > 0}
      <div class="notice ok">{t("mouse.tester.noUnwanted")}</div>
    {/if}
    {#if clickRows.length > 0}
      <table>
        <thead>
          <tr><th>{t("mouse.tester.col.button")}</th><th>{t("mouse.tester.col.presses")}</th><th>{t("mouse.tester.col.doubles")}</th><th>{t("mouse.tester.col.tooFast", { ms: CHATTER_MS })}</th><th>{t("mouse.tester.col.shortest")}</th></tr>
        </thead>
        <tbody>
          {#each clickRows as r (r.button)}
            <tr>
              <td>{buttonName(r.button)}</td>
              <td>{r.presses}</td>
              <td>{r.doubles}</td>
              <td class:bad={r.chatter > 0}>{r.chatter}</td>
              <td>{r.shortest === null ? "–" : t("mouse.tester.ms", { ms: Math.round(r.shortest) })}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      <ul class="log muted small">
        {#each log as l (l.id)}
          <li class:bad={l.kind === "chatter"}>
            {buttonName(l.button)}:
            {l.gap === null || l.gap > DOUBLE_MS
              ? t("mouse.tester.log.single")
              : t("mouse.tester.log.gap", { ms: Math.round(l.gap), kind: l.kind === "chatter" ? t("mouse.tester.log.tooFast") : t("mouse.tester.log.double") })}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</Rail>

<style>
  .card { max-width: 900px; padding: 24px; border: none; border-radius: 14px; }
  .card[hidden] { display: none; }

  .pad {
    display: flex;
    align-items: center;
    justify-content: center;
    height: clamp(180px, 38vh, 380px);
    border: 1px dashed var(--line-strong);
    border-radius: 12px;
    background: var(--panel-2);
    user-select: none;
    touch-action: none;
  }

  .pad.dpi {
    height: clamp(120px, 26vh, 260px);
    cursor: pointer;
  }

  .pad.live {
    border-style: solid;
    border-color: var(--accent);
  }

  .ruler {
    position: relative;
    height: 22px;
    margin: -6px 0 6px;
    border-top: 2px solid var(--line-strong);
  }

  .tick {
    position: absolute;
    top: 0;
    height: 8px;
    border-left: 2px solid var(--line-strong);
  }

  .tick i {
    position: absolute;
    top: 10px;
    left: -12px;
    font-size: 11px;
    font-style: normal;
    color: var(--faint);
  }

  .stats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 4px 28px;
  }

  .stat {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }

  .stat span:first-child {
    min-width: 0;
    margin-right: 4px;
  }

  .stat b {
    font-size: 26px;
    font-variant-numeric: tabular-nums;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 14px;
  }

  th,
  td {
    text-align: left;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
  }

  .bad {
    color: var(--bad);
    font-weight: 600;
  }

  .log {
    margin: 0;
    padding-left: 18px;
  }
</style>
