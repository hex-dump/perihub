// Browser pointer event rate tester for PeriHub's website.
// Measures browser-delivered pointer/mouse event rate ONLY (never claims to measure true USB polling rate).
// Zero dependencies, no storage, no cookies, no network calls, textContent/createElement only.
(function (root, factory) {
  const api = factory();
  root.PeriHubPollingTester = api;
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  }
  if (typeof document !== "undefined") {
    const start = () => api.init(document);
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", start, { once: true });
    } else {
      start();
    }
  }
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  const DEFAULT_DURATION_MS = 3000;
  const ALLOWED_DURATIONS_MS = new Set([3000, 5000, 10000]);
  const DEFAULT_PAUSE_THRESHOLD_MS = 100;
  const DEFAULT_MAX_SAMPLES = 4096;
  const DEFAULT_MIN_EVENTS = 20;
  const DEFAULT_MIN_ACTIVE_MS = 500;
  const DEFAULT_MIN_POSITIVE_INTERVALS = 5;

  function interpolate(text, values) {
    return text.replace(/\{(\d)\}/g, (whole, i) => (i < values.length ? String(values[i]) : whole));
  }

  function defaultT(text, ...values) {
    return interpolate(text, values);
  }

  function makeTranslator(strings) {
    const table = strings && typeof strings === "object" && !Array.isArray(strings) ? strings : {};
    return function t(text, ...values) {
      const found = Object.hasOwn(table, text) && typeof table[text] === "string" ? table[text] : text;
      return interpolate(found, values);
    };
  }

  function loadStrings(doc) {
    try {
      const node = doc && typeof doc.getElementById === "function" ? doc.getElementById("tool-strings") : null;
      const parsed = JSON.parse((node && node.textContent) || "{}");
      return makeTranslator(parsed);
    } catch {
      return defaultT;
    }
  }

  function detectEventStream(target, pointerEventCtor) {
    const ctor = pointerEventCtor !== undefined
      ? pointerEventCtor
      : typeof PointerEvent !== "undefined"
        ? PointerEvent
        : null;
    const hasCoalesced = Boolean(ctor && ctor.prototype && typeof ctor.prototype.getCoalescedEvents === "function");

    if (target && "onpointerrawupdate" in target) {
      return {
        eventType: "pointerrawupdate",
        useCoalesced: hasCoalesced,
        isPointer: true,
        method: hasCoalesced ? "pointerrawupdate + getCoalescedEvents" : "pointerrawupdate",
      };
    }
    if (ctor && hasCoalesced) {
      return {
        eventType: "pointermove",
        useCoalesced: true,
        isPointer: true,
        method: "pointermove + getCoalescedEvents",
      };
    }
    if (ctor) {
      return {
        eventType: "pointermove",
        useCoalesced: false,
        isPointer: true,
        method: "pointermove",
      };
    }
    return {
      eventType: "mousemove",
      useCoalesced: false,
      isPointer: false,
      method: "mousemove",
    };
  }

  function quantile(sorted, p) {
    if (!sorted.length) return null;
    if (sorted.length === 1) return Math.round(sorted[0]);
    const idx = p * (sorted.length - 1);
    const lo = Math.floor(idx);
    const hi = Math.ceil(idx);
    const frac = idx - lo;
    const value = sorted[lo] + (sorted[hi] - sorted[lo]) * frac;
    return Number.isFinite(value) ? Math.round(value) : null;
  }

  function createPollingEngine(options) {
    const opts = options || {};
    const durationMs = Number.isFinite(opts.durationMs) && opts.durationMs > 0
      ? opts.durationMs
      : DEFAULT_DURATION_MS;
    const pauseThresholdMs = Number.isFinite(opts.pauseThresholdMs) && opts.pauseThresholdMs > 0
      ? opts.pauseThresholdMs
      : DEFAULT_PAUSE_THRESHOLD_MS;
    const maxSamples = Number.isInteger(opts.maxSamples) && opts.maxSamples >= 16
      ? opts.maxSamples
      : DEFAULT_MAX_SAMPLES;
    const minEvents = Number.isInteger(opts.minEvents) && opts.minEvents >= 2
      ? opts.minEvents
      : DEFAULT_MIN_EVENTS;
    const minActiveMs = Number.isFinite(opts.minActiveMs) && opts.minActiveMs >= 0
      ? opts.minActiveMs
      : DEFAULT_MIN_ACTIVE_MS;
    const minPositiveIntervals = Number.isInteger(opts.minPositiveIntervals) && opts.minPositiveIntervals >= 1
      ? opts.minPositiveIntervals
      : DEFAULT_MIN_POSITIVE_INTERVALS;
    const method = typeof opts.method === "string" && opts.method ? opts.method : "pointermove";
    const useCoalesced = opts.useCoalesced !== false;
    const t = typeof opts.t === "function" ? opts.t : defaultT;

    const ring = new Float64Array(maxSamples);
    let sampleWriteIdx = 0;
    let sampleLen = 0;
    let sampleBufferTruncated = false;

    let state = "idle";
    let interruptReason = "";
    let startTs = null;
    let lastTs = null;
    let prevTs = null;
    let burstEvents = 0;
    let activeMs = 0;
    let effectiveIntervals = 0;
    let positiveIntervalCount = 0;
    let eventCount = 0;
    let outerEventCount = 0;
    let coalescedUsed = false;
    let ignoredNonMouseCount = 0;
    let zeroDtCount = 0;
    let pauseCount = 0;
    let negativeOrInvalidDtCount = 0;
    let uniqueTimestampCount = 0;
    let welfordMean = 0;
    let welfordM2 = 0;

    function resetState() {
      ring.fill(0);
      sampleWriteIdx = 0;
      sampleLen = 0;
      sampleBufferTruncated = false;
      state = "idle";
      interruptReason = "";
      startTs = null;
      lastTs = null;
      prevTs = null;
      burstEvents = 0;
      activeMs = 0;
      effectiveIntervals = 0;
      positiveIntervalCount = 0;
      eventCount = 0;
      outerEventCount = 0;
      coalescedUsed = false;
      ignoredNonMouseCount = 0;
      zeroDtCount = 0;
      pauseCount = 0;
      negativeOrInvalidDtCount = 0;
      uniqueTimestampCount = 0;
      welfordMean = 0;
      welfordM2 = 0;
    }

    function start() {
      resetState();
      state = "running";
    }

    function pushRateSample(rateHz) {
      if (!Number.isFinite(rateHz) || rateHz <= 0) return;
      ring[sampleWriteIdx] = rateHz;
      sampleWriteIdx = (sampleWriteIdx + 1) % maxSamples;
      if (sampleLen < maxSamples) {
        sampleLen += 1;
      } else {
        sampleBufferTruncated = true;
      }
      // Streaming Welford variance across all positive intervals (O(1) memory).
      const n = positiveIntervalCount;
      const delta = rateHz - welfordMean;
      welfordMean += delta / n;
      const delta2 = rateHz - welfordMean;
      welfordM2 += delta * delta2;
    }

    function ingestSample(ts) {
      if (typeof ts !== "number" || !Number.isFinite(ts) || ts < 0) {
        negativeOrInvalidDtCount += 1;
        return;
      }
      if (startTs === null) {
        startTs = ts;
        lastTs = ts;
        prevTs = ts;
        uniqueTimestampCount = 1;
        eventCount = 1;
        return;
      }

      const dt = ts - prevTs;
      if (dt < 0) {
        negativeOrInvalidDtCount += 1;
        return;
      }

      eventCount += 1;
      lastTs = ts;

      if (dt === 0) {
        // Group identical timestamps into the current burst so we never divide by zero.
        zeroDtCount += 1;
        burstEvents += 1;
        return;
      }

      uniqueTimestampCount += 1;

      if (dt > pauseThresholdMs) {
        pauseCount += 1;
        burstEvents = 0;
        prevTs = ts;
        return;
      }

      const eventsInSpan = 1 + burstEvents;
      burstEvents = 0;
      activeMs += dt;
      effectiveIntervals += eventsInSpan;
      positiveIntervalCount += 1;
      prevTs = ts;

      const instantHz = (eventsInSpan * 1000) / dt;
      pushRateSample(instantHz);
    }

    function isMousePointer(event) {
      if (!event || typeof event.pointerType !== "string" || event.pointerType === "") {
        return true;
      }
      return event.pointerType === "mouse";
    }

    function ingestEvent(event) {
      if (state !== "running" || !event) return false;
      if (!isMousePointer(event)) {
        ignoredNonMouseCount += 1;
        return false;
      }

      outerEventCount += 1;

      if (useCoalesced && typeof event.getCoalescedEvents === "function") {
        const list = event.getCoalescedEvents();
        if (Array.isArray(list) && list.length > 0) {
          coalescedUsed = true;
          // Count ONLY coalesced samples; never double-count the outer wrapper event.
          for (const inner of list) {
            if (!isMousePointer(inner)) {
              ignoredNonMouseCount += 1;
              continue;
            }
            ingestSample(inner.timeStamp);
          }
          return true;
        }
      }

      ingestSample(event.timeStamp);
      return true;
    }

    function stop() {
      if (state === "running") state = "stopped";
      return getResult();
    }

    function interrupt(reason) {
      if (state === "running") {
        state = "interrupted";
        interruptReason = reason || t("Test interrupted before completion.");
      }
      return getResult();
    }

    function finish() {
      if (state === "running") {
        if (
          eventCount < minEvents ||
          activeMs < minActiveMs ||
          positiveIntervalCount < minPositiveIntervals
        ) {
          state = "insufficient";
        } else {
          state = "complete";
        }
      }
      return getResult();
    }

    function getResult() {
      const elapsedMs = startTs !== null && lastTs !== null ? Math.max(0, lastTs - startTs) : 0;
      const transitions = Math.max(0, eventCount - 1);
      const lowResolutionWarning =
        (transitions > 0 && zeroDtCount >= 5 && zeroDtCount / transitions >= 0.1) ||
        (positiveIntervalCount === 0 && zeroDtCount > 0);

      const canEstimate =
        activeMs > 0 &&
        effectiveIntervals > 0 &&
        positiveIntervalCount >= minPositiveIntervals &&
        (state === "running" || state === "complete" || state === "stopped" || (state === "interrupted" && activeMs >= minActiveMs));

      const rawEstimated = canEstimate ? (effectiveIntervals * 1000) / activeMs : null;
      const estimatedHz = rawEstimated !== null && Number.isFinite(rawEstimated)
        ? Math.round(rawEstimated)
        : null;

      let p10Hz = null;
      let medianHz = null;
      let p90Hz = null;
      if (canEstimate && sampleLen > 0) {
        const sorted = Array.from(ring.subarray(0, sampleLen)).sort((a, b) => a - b);
        p10Hz = quantile(sorted, 0.1);
        medianHz = quantile(sorted, 0.5);
        p90Hz = quantile(sorted, 0.9);
      }

      let cvPct = null;
      if (canEstimate && positiveIntervalCount >= 2 && welfordMean > 0) {
        const variance = Math.max(0, welfordM2 / (positiveIntervalCount - 1));
        const val = (Math.sqrt(variance) / welfordMean) * 100;
        cvPct = Number.isFinite(val) ? Math.round(val * 10) / 10 : null;
      } else if (canEstimate) {
        cvPct = 0;
      }

      const warnings = [];
      if (state === "interrupted" && interruptReason) {
        warnings.push(interruptReason);
      }
      if (lowResolutionWarning) {
        warnings.push(t("Repeated identical timestamps were observed. Limited browser clock resolution can reduce accuracy."));
      }
      if (pauseCount > 0) {
        warnings.push(
          pauseCount === 1
            ? t("Detected 1 pause longer than {0} ms; paused gaps were excluded from the active rate.", pauseThresholdMs)
            : t("Detected {0} pauses longer than {1} ms; paused gaps were excluded from the active rate.", pauseCount, pauseThresholdMs)
        );
      }
      if (sampleBufferTruncated) {
        warnings.push(t("Percentile spread uses the most recent {0} intervals while total event count and active duration stay exact.", maxSamples));
      }
      if (state !== "idle" && !coalescedUsed) {
        warnings.push(t("Coalesced events were not provided for this run. Browser or display batching may report a lower rate than the device sends."));
      }
      if (negativeOrInvalidDtCount > 0) {
        warnings.push(
          negativeOrInvalidDtCount === 1
            ? t("Skipped 1 invalid or non-monotonic timestamp.")
            : t("Skipped {0} invalid or non-monotonic timestamps.", negativeOrInvalidDtCount)
        );
      }

      return {
        method,
        status: state,
        durationMs,
        elapsedMs: Math.round(elapsedMs * 10) / 10,
        activeMs: Math.round(activeMs * 10) / 10,
        eventCount,
        outerEventCount,
        coalescedUsed,
        ignoredNonMouseCount,
        zeroDtCount,
        pauseCount,
        negativeOrInvalidDtCount,
        uniqueTimestampCount,
        positiveIntervalCount,
        effectiveIntervals,
        lowResolutionWarning,
        interrupted: state === "interrupted",
        interruptReason,
        sampleCount: sampleLen,
        sampleBufferTruncated,
        maxSamples,
        estimatedHz,
        medianHz,
        p10Hz,
        p90Hz,
        cvPct,
        warnings,
      };
    }

    function debugBufferSize() {
      return sampleLen;
    }

    return {
      start,
      ingestEvent,
      stop,
      interrupt,
      finish,
      reset: resetState,
      getResult,
      debugBufferSize,
    };
  }

  function el(doc, tag, className, text) {
    const node = doc.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  }

  function formatStatusLabel(status, t) {
    switch (status) {
      case "idle": return t("Ready");
      case "running": return t("Measuring...");
      case "complete": return t("Complete");
      case "stopped": return t("Stopped early");
      case "interrupted": return t("Interrupted");
      case "insufficient": return t("Not enough movement");
      default: return status;
    }
  }

  function init(doc) {
    const rootEl = doc.getElementById("polling-tester");
    if (!rootEl || rootEl.dataset.testerInit === "1") return null;
    rootEl.dataset.testerInit = "1";
    const t = loadStrings(doc);

    const pad = doc.getElementById("polling-pad") || rootEl.querySelector("[data-polling-pad]");
    const startBtn = doc.getElementById("polling-start") || rootEl.querySelector("[data-polling-start]");
    const stopBtn = doc.getElementById("polling-stop") || rootEl.querySelector("[data-polling-stop]");
    const retryBtn = doc.getElementById("polling-retry") || rootEl.querySelector("[data-polling-retry]");
    const durationEl = doc.getElementById("polling-duration") || rootEl.querySelector("[data-polling-duration]");
    const statusEl = doc.getElementById("polling-status") || rootEl.querySelector("[data-polling-status]");
    const hzEl = doc.getElementById("polling-hz") || rootEl.querySelector("[data-polling-hz]");
    const medianEl = doc.getElementById("polling-median") || rootEl.querySelector("[data-polling-median]");
    const spreadEl = doc.getElementById("polling-spread") || rootEl.querySelector("[data-polling-spread]");
    const cvEl = doc.getElementById("polling-cv") || rootEl.querySelector("[data-polling-cv]");
    const methodEl = doc.getElementById("polling-method") || rootEl.querySelector("[data-polling-method]");
    const samplesEl = doc.getElementById("polling-samples") || rootEl.querySelector("[data-polling-samples]");
    const activeEl = doc.getElementById("polling-active-ms") || rootEl.querySelector("[data-polling-active-ms]");
    const pausesEl = doc.getElementById("polling-pauses") || rootEl.querySelector("[data-polling-pauses]");
    const zeroDtEl = doc.getElementById("polling-zero-dt") || rootEl.querySelector("[data-polling-zero-dt]");
    const progressEl = doc.getElementById("polling-progress") || rootEl.querySelector("[data-polling-progress]");
    const warningsEl = doc.getElementById("polling-warnings") || rootEl.querySelector("[data-polling-warnings]");
    const interpretationEl = doc.getElementById("polling-interpretation") || rootEl.querySelector("[data-polling-interpretation]");

    if (!pad || !startBtn) return null;

    const win = doc.defaultView || (typeof window !== "undefined" ? window : null);
    const stream = detectEventStream(pad, win ? win.PointerEvent : undefined);
    let engine = null;
    let rafId = 0;
    let stopTimer = 0;
    let runStartWall = 0;
    let listenerAttached = false;

    if (methodEl) methodEl.textContent = stream.method;

    function getSelectedDuration() {
      const parsed = Number(durationEl ? durationEl.value : DEFAULT_DURATION_MS);
      return ALLOWED_DURATIONS_MS.has(parsed) ? parsed : DEFAULT_DURATION_MS;
    }

    function detachStream() {
      if (!listenerAttached) return;
      pad.removeEventListener(stream.eventType, onMove);
      listenerAttached = false;
    }

    function clearTimers() {
      if (stopTimer) {
        clearTimeout(stopTimer);
        stopTimer = 0;
      }
      if (rafId && win && typeof win.cancelAnimationFrame === "function") {
        win.cancelAnimationFrame(rafId);
        rafId = 0;
      }
    }

    function renderResult(res, isRunning) {
      if (statusEl) statusEl.textContent = formatStatusLabel(res.status, t);
      if (hzEl) hzEl.textContent = res.estimatedHz !== null ? `${res.estimatedHz} Hz` : t("N/A");
      if (medianEl) medianEl.textContent = res.medianHz !== null ? `${res.medianHz} Hz` : t("N/A");
      if (spreadEl) {
        spreadEl.textContent =
          res.p10Hz !== null && res.p90Hz !== null ? t("{0} to {1} Hz", res.p10Hz, res.p90Hz) : t("N/A");
      }
      if (cvEl) cvEl.textContent = res.cvPct !== null ? `${res.cvPct}%` : t("N/A");
      if (methodEl) {
        methodEl.textContent = res.coalescedUsed ? t("{0} (coalesced active)", stream.method) : stream.method;
      }
      if (samplesEl) samplesEl.textContent = String(res.eventCount);
      if (activeEl) activeEl.textContent = `${Math.round(res.activeMs)} ms`;
      if (pausesEl) pausesEl.textContent = String(res.pauseCount);
      if (zeroDtEl) zeroDtEl.textContent = String(res.zeroDtCount);

      if (progressEl) {
        const nowWall = win && win.performance ? win.performance.now() : Date.now();
        const pct = isRunning
          ? Math.min(100, Math.round(((nowWall - runStartWall) / res.durationMs) * 100))
          : res.status === "complete"
            ? 100
            : 0;
        progressEl.value = pct;
      }

      if (warningsEl) {
        warningsEl.replaceChildren();
        if (res.status === "insufficient") {
          warningsEl.append(
            el(doc, "li", "", t("Not enough continuous mouse movement was recorded. Press Retry and move the mouse steadily inside the pad."))
          );
        }
        for (const msg of res.warnings) {
          warningsEl.append(el(doc, "li", "", msg));
        }
        warningsEl.hidden = warningsEl.children.length === 0;
      }

      if (interpretationEl) {
        const showInterpretation =
          !isRunning &&
          (res.status === "complete" || res.status === "stopped") &&
          typeof res.medianHz === "number" &&
          Number.isFinite(res.medianHz);
        interpretationEl.hidden = !showInterpretation;
      }

      pad.classList.toggle("is-running", isRunning);
      startBtn.disabled = isRunning;
      if (stopBtn) stopBtn.disabled = !isRunning;
      if (retryBtn) retryBtn.hidden = isRunning || res.status === "idle";
      if (durationEl) durationEl.disabled = isRunning;
    }

    function tick() {
      if (!engine) return;
      const res = engine.getResult();
      if (res.status !== "running") return;
      renderResult(res, true);
      if (win && typeof win.requestAnimationFrame === "function") {
        rafId = win.requestAnimationFrame(tick);
      }
    }

    function onMove(event) {
      if (engine) engine.ingestEvent(event);
    }

    function finalize(action, reason) {
      detachStream();
      clearTimers();
      if (!engine) return;
      const res = action === "stop"
        ? engine.stop()
        : action === "interrupt"
          ? engine.interrupt(reason)
          : engine.finish();
      renderResult(res, false);
    }

    function beginRun() {
      detachStream();
      clearTimers();
      const durationMs = getSelectedDuration();
      engine = createPollingEngine({
        durationMs,
        method: stream.method,
        useCoalesced: stream.useCoalesced,
        t,
      });
      engine.start();
      runStartWall = win && win.performance ? win.performance.now() : Date.now();
      pad.addEventListener(stream.eventType, onMove, { passive: true });
      listenerAttached = true;
      renderResult(engine.getResult(), true);

      stopTimer = setTimeout(() => finalize("finish"), durationMs);
      if (win && typeof win.requestAnimationFrame === "function") {
        rafId = win.requestAnimationFrame(tick);
      }
    }

    startBtn.addEventListener("click", beginRun);
    if (retryBtn) retryBtn.addEventListener("click", beginRun);
    if (stopBtn) {
      stopBtn.addEventListener("click", () => finalize("stop"));
    }

    pad.addEventListener("pointercancel", () => {
      if (listenerAttached) finalize("interrupt", t("Pointer input was cancelled during the run."));
    });
    pad.addEventListener("pointerleave", () => {
      if (listenerAttached) finalize("interrupt", t("Pointer left the test pad before the run finished."));
    });

    if (win) {
      win.addEventListener("blur", () => {
        if (listenerAttached) finalize("interrupt", t("Window lost focus before the run finished."));
      });
    }
    doc.addEventListener("visibilitychange", () => {
      if (doc.hidden && listenerAttached) {
        finalize("interrupt", t("Tab became hidden before the run finished."));
      }
    });

    // Initial idle display.
    engine = createPollingEngine({
      durationMs: getSelectedDuration(),
      method: stream.method,
      useCoalesced: stream.useCoalesced,
      t,
    });
    renderResult(engine.getResult(), false);
    return { stream, beginRun };
  }

  return {
    DEFAULT_DURATION_MS,
    DEFAULT_PAUSE_THRESHOLD_MS,
    DEFAULT_MAX_SAMPLES,
    detectEventStream,
    createPollingEngine,
    init,
  };
});
