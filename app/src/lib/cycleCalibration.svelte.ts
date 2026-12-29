// Local preview-only RGB cycle calibration for the wired G502 HERO drawing.
// Stored strictly in localStorage per nominal period; never modifies device settings or hardware.

export const CYCLE_CALIBRATION_STORAGE_KEY = "perihub.g502CycleCalibration";

const MIN_RATIO = 0.5;
const MAX_RATIO = 3;

type CalibrationMap = Record<string, number>;

export type TapCycleResult = "waiting" | "calibrated" | "invalid";

function isValidDuration(nominalMs: number, measuredMs: number): boolean {
  return (
    Number.isFinite(nominalMs) &&
    nominalMs > 0 &&
    Number.isFinite(measuredMs) &&
    measuredMs >= nominalMs * MIN_RATIO &&
    measuredMs <= nominalMs * MAX_RATIO
  );
}

function loadCalibrations(): CalibrationMap {
  const result: CalibrationMap = {};
  try {
    const raw: unknown = JSON.parse(localStorage.getItem(CYCLE_CALIBRATION_STORAGE_KEY) ?? "{}");
    if (raw && typeof raw === "object" && !Array.isArray(raw)) {
      for (const [key, value] of Object.entries(raw as Record<string, unknown>)) {
        if (!/^[1-9]\d*$/.test(key) || typeof value !== "number") continue;
        const nominal = Number(key);
        if (isValidDuration(nominal, value)) result[key] = Math.round(value);
      }
    }
  } catch {
    /* storage unavailable or malformed */
  }
  return result;
}

function saveCalibrations(map: CalibrationMap): void {
  try {
    if (Object.keys(map).length > 0) {
      localStorage.setItem(CYCLE_CALIBRATION_STORAGE_KEY, JSON.stringify(map));
    } else {
      localStorage.removeItem(CYCLE_CALIBRATION_STORAGE_KEY);
    }
  } catch {
    /* storage unavailable */
  }
}

const state = $state<{
  byNominalMs: CalibrationMap;
  pendingNominalMs: number | null;
  pendingStartMs: number | null;
  invalidNominalMs: number | null;
  phaseNonce: number;
}>({
  byNominalMs: loadCalibrations(),
  pendingNominalMs: null,
  pendingStartMs: null,
  invalidNominalMs: null,
  phaseNonce: 0,
});

/** Calibrated preview duration in ms for a nominal period, or null if uncalibrated. */
export function calibratedCyclePeriodMs(nominalMs: number): number | null {
  return state.byNominalMs[String(nominalMs)] ?? null;
}

/** Preview duration in ms to use on the synced G502 HERO drawing. */
export function effectiveCyclePeriodMs(nominalMs: number): number {
  return calibratedCyclePeriodMs(nominalMs) ?? nominalMs;
}

/** Monotonic counter incremented when the synced cycle preview should align to red (t = 0). */
export function cycleCalibrationPhaseNonce(): number {
  return state.phaseNonce;
}

export function isCycleCalibrationPending(nominalMs: number): boolean {
  return state.pendingNominalMs === nominalMs && state.pendingStartMs !== null;
}

export function isCycleCalibrationInvalid(nominalMs: number): boolean {
  return state.invalidNominalMs === nominalMs;
}

/**
 * First tap aligns the drawing to red and starts measuring; second tap measures the elapsed
 * time via performance.now(), validates [0.5x, 3x] nominal period, saves on success, and re-aligns.
 */
export function tapCycleRed(nominalMs: number, now = performance.now()): TapCycleResult {
  if (!Number.isFinite(nominalMs) || nominalMs <= 0 || !Number.isFinite(now)) {
    return "invalid";
  }
  if (state.pendingNominalMs !== nominalMs || state.pendingStartMs === null) {
    state.pendingNominalMs = nominalMs;
    state.pendingStartMs = now;
    state.invalidNominalMs = null;
    state.phaseNonce += 1;
    return "waiting";
  }
  const delta = now - state.pendingStartMs;
  state.pendingNominalMs = null;
  state.pendingStartMs = null;
  if (!isValidDuration(nominalMs, delta)) {
    state.invalidNominalMs = nominalMs;
    return "invalid";
  }
  const next: CalibrationMap = { ...state.byNominalMs, [String(nominalMs)]: Math.round(delta) };
  state.byNominalMs = next;
  state.invalidNominalMs = null;
  saveCalibrations(next);
  state.phaseNonce += 1;
  return "calibrated";
}

/** Discards any in-progress sample or invalid-attempt feedback. */
export function cancelPendingCycleCalibration(): void {
  state.pendingNominalMs = null;
  state.pendingStartMs = null;
  state.invalidNominalMs = null;
}

/** Clears stored calibration for one nominal period and discards any pending sample. */
export function resetCycleCalibration(nominalMs: number): void {
  cancelPendingCycleCalibration();
  const key = String(nominalMs);
  if (!(key in state.byNominalMs)) return;
  const next: CalibrationMap = { ...state.byNominalMs };
  delete next[key];
  state.byNominalMs = next;
  saveCalibrations(next);
}

/** Reloads saved calibrations from localStorage and resets transient state (used by tests). */
export function reloadCycleCalibration(): void {
  state.byNominalMs = loadCalibrations();
  state.pendingNominalMs = null;
  state.pendingStartMs = null;
  state.invalidNominalMs = null;
  state.phaseNonce = 0;
}
