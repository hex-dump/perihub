import { isTauri } from "@tauri-apps/api/core";
import { api, type Rgb } from "./api";

/** Poll interval for reading the live G502 HERO logo RGB over HID++ 0x8070 fn 0x0C. */
export const LIVE_RGB_POLL_MS = 750;
/** Maximum retry delay after consecutive transient read errors while visible. */
export const LIVE_RGB_MAX_BACKOFF_MS = 12_000;

export interface LiveCycleSyncOptions {
  element: Element;
  periodMs: number;
  readLogoRgb?: () => Promise<Rgb | null>;
  isTauriRuntime?: () => boolean;
  pollMs?: number;
  maxBackoffMs?: number;
  now?: () => number;
  doc?: Document;
  reducedMotion?: () => boolean;
}

function positiveMod(value: number, period: number): number {
  return ((value % period) + period) % period;
}

/** Parses `#rrggbb` into 8-bit RGB channels, or `null` if malformed. */
export function parseHexRgb(hex: string): [number, number, number] | null {
  const match = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!match) return null;
  return [
    Number.parseInt(match[1], 16),
    Number.parseInt(match[2], 16),
    Number.parseInt(match[3], 16),
  ];
}

/**
 * Converts RGB channels to hue in turns `[0, 1)`, matching the linear 6-segment
 * `#ff0000 -> #ffff00 -> #00ff00 -> #00ffff -> #0000ff -> #ff00ff -> #ff0000` cycle.
 * Returns `null` for achromatic samples (black/grey/white) where hue is undefined.
 */
export function rgbHueTurn(r: number, g: number, b: number): number | null {
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const delta = max - min;
  if (delta <= 0) return null;
  let h6: number;
  if (max === r) h6 = (g - b) / delta + (g < b ? 6 : 0);
  else if (max === g) h6 = (b - r) / delta + 2;
  else h6 = (r - g) / delta + 4;
  return positiveMod(h6 / 6, 1);
}

/** Shortest signed phase adjustment in `(-periodMs / 2, periodMs / 2]` so wrap-around never jumps. */
export function shortestPhaseDeltaMs(currentMs: number, targetPhaseMs: number, periodMs: number): number {
  const currentPhase = positiveMod(currentMs, periodMs);
  const targetPhase = positiveMod(targetPhaseMs, periodMs);
  let delta = targetPhase - currentPhase;
  if (delta > periodMs / 2) delta -= periodMs;
  else if (delta <= -periodMs / 2) delta += periodMs;
  return delta;
}

function findCycleAnimation(element: Element): Animation | null {
  if (typeof element.getAnimations !== "function") return null;
  const animations = element.getAnimations();
  return (
    animations.find((anim) => {
      const name = (anim as CSSAnimation).animationName;
      return typeof name === "string" && name.includes("mouse-rgb-cycle");
    }) ??
    animations[0] ??
    null
  );
}

/** Phase-locks the element's CSS cycle animation to `rgbHex`, compensating for half the roundtrip time. */
export function applyPhaseLock(element: Element, rgbHex: string, periodMs: number, rttMs: number): boolean {
  if (!Number.isFinite(periodMs) || periodMs <= 0) return false;
  const rgb = parseHexRgb(rgbHex);
  if (!rgb) return false;
  const hueTurn = rgbHueTurn(rgb[0], rgb[1], rgb[2]);
  if (hueTurn === null) return false;
  const animation = findCycleAnimation(element);
  if (!animation) return false;
  if (typeof animation.currentTime !== "number" || !Number.isFinite(animation.currentTime)) return false;

  const targetPhaseMs = positiveMod(hueTurn * periodMs + Math.max(0, rttMs) / 2, periodMs);
  const delta = shortestPhaseDeltaMs(animation.currentTime, targetPhaseMs, periodMs);
  let nextTime = animation.currentTime + delta;
  while (nextTime < 0) nextTime += periodMs;
  animation.currentTime = nextTime;
  return true;
}

const defaultReducedMotion = () =>
  typeof window !== "undefined" && Boolean(window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches);

/**
 * Polls the wired G502 HERO's live logo RGB at most one request at a time while visible in Tauri,
 * phase-locking the synced CSS cycle animation. Returns a cleanup function.
 */
export function startLiveCycleSync(options: LiveCycleSyncOptions): () => void {
  const {
    element,
    periodMs,
    readLogoRgb = () => api.mouseLiveLogoRgb(),
    isTauriRuntime = () => isTauri(),
    pollMs = LIVE_RGB_POLL_MS,
    maxBackoffMs = LIVE_RGB_MAX_BACKOFF_MS,
    now = () => performance.now(),
    doc = typeof document !== "undefined" ? document : undefined,
    reducedMotion = defaultReducedMotion,
  } = options;

  if (!isTauriRuntime() || !Number.isFinite(periodMs) || periodMs <= 0 || reducedMotion()) {
    return () => {};
  }

  const basePollMs = Number.isFinite(pollMs) && pollMs > 0 ? pollMs : LIVE_RGB_POLL_MS;
  const backoffCapMs = Math.max(
    basePollMs,
    Number.isFinite(maxBackoffMs) && maxBackoffMs > 0 ? maxBackoffMs : LIVE_RGB_MAX_BACKOFF_MS,
  );

  let stopped = false;
  let inFlight = false;
  let generation = 0;
  let consecutiveFailures = 0;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const clearTimer = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
  };

  const stop = () => {
    if (stopped) return;
    stopped = true;
    generation++;
    clearTimer();
    doc?.removeEventListener("visibilitychange", onVisibilityChange);
  };

  const nextBackoffMs = (failures: number): number =>
    Math.min(backoffCapMs, basePollMs * 2 ** Math.min(failures, 30));

  const scheduleNext = (delayMs: number) => {
    if (stopped || doc?.hidden || reducedMotion()) return;
    clearTimer();
    timer = setTimeout(() => {
      timer = null;
      void pollOnce();
    }, delayMs);
  };

  const pollOnce = async () => {
    if (stopped || inFlight || doc?.hidden || reducedMotion()) return;
    inFlight = true;
    const token = generation;
    const startedAt = now();
    try {
      const rgb = await readLogoRgb();
      const finishedAt = now();
      if (stopped || token !== generation || doc?.hidden || reducedMotion()) return;
      if (rgb === null) {
        stop();
        return;
      }
      consecutiveFailures = 0;
      applyPhaseLock(element, rgb, periodMs, Math.max(0, finishedAt - startedAt));
      scheduleNext(basePollMs);
    } catch {
      if (stopped || token !== generation || doc?.hidden || reducedMotion()) return;
      consecutiveFailures += 1;
      scheduleNext(nextBackoffMs(consecutiveFailures));
    } finally {
      inFlight = false;
      if (!stopped && !doc?.hidden && !reducedMotion() && timer === null && token !== generation) {
        void pollOnce();
      }
    }
  };

  const onVisibilityChange = () => {
    if (stopped) return;
    if (doc?.hidden) {
      generation++;
      consecutiveFailures = 0;
      clearTimer();
    } else if (!inFlight && timer === null) {
      void pollOnce();
    }
  };

  doc?.addEventListener("visibilitychange", onVisibilityChange);
  if (!doc?.hidden) {
    void pollOnce();
  }

  return stop;
}
