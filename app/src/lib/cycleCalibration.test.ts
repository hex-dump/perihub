import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  CYCLE_CALIBRATION_STORAGE_KEY,
  calibratedCyclePeriodMs,
  cancelPendingCycleCalibration,
  cycleCalibrationPhaseNonce,
  effectiveCyclePeriodMs,
  isCycleCalibrationInvalid,
  isCycleCalibrationPending,
  reloadCycleCalibration,
  resetCycleCalibration,
  tapCycleRed,
} from "./cycleCalibration.svelte";

beforeEach(() => {
  localStorage.clear();
  reloadCycleCalibration();
});

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
  reloadCycleCalibration();
});

describe("cycleCalibration", () => {
  it("starts uncalibrated with no hardcoded defaults and uses performance.now() delta on two taps", () => {
    expect(calibratedCyclePeriodMs(4000)).toBeNull();
    expect(effectiveCyclePeriodMs(4000)).toBe(4000);
    expect(cycleCalibrationPhaseNonce()).toBe(0);

    const now = vi.spyOn(performance, "now");
    now.mockReturnValueOnce(1000).mockReturnValueOnce(6420.4);

    expect(tapCycleRed(4000)).toBe("waiting");
    expect(isCycleCalibrationPending(4000)).toBe(true);
    expect(cycleCalibrationPhaseNonce()).toBe(1);
    expect(calibratedCyclePeriodMs(4000)).toBeNull();

    expect(tapCycleRed(4000)).toBe("calibrated");
    expect(isCycleCalibrationPending(4000)).toBe(false);
    expect(isCycleCalibrationInvalid(4000)).toBe(false);
    expect(cycleCalibrationPhaseNonce()).toBe(2);
    expect(calibratedCyclePeriodMs(4000)).toBe(5420);
    expect(effectiveCyclePeriodMs(4000)).toBe(5420);
    expect(effectiveCyclePeriodMs(5000)).toBe(5000);
    expect(JSON.parse(localStorage.getItem(CYCLE_CALIBRATION_STORAGE_KEY)!)).toEqual({ "4000": 5420 });
  });

  it("validates 0.5x to 3x nominal range, rejects out-of-range samples without overwriting, and allows retry", () => {
    expect(tapCycleRed(4000, 1000)).toBe("waiting");
    expect(tapCycleRed(4000, 6200)).toBe("calibrated");
    expect(calibratedCyclePeriodMs(4000)).toBe(5200);

    // Too fast (< 0.5x = 2000ms)
    expect(tapCycleRed(4000, 10000)).toBe("waiting");
    expect(tapCycleRed(4000, 11999)).toBe("invalid");
    expect(isCycleCalibrationInvalid(4000)).toBe(true);
    expect(isCycleCalibrationPending(4000)).toBe(false);
    expect(calibratedCyclePeriodMs(4000)).toBe(5200);

    // Too slow (> 3x = 12000ms)
    expect(tapCycleRed(4000, 20000)).toBe("waiting");
    expect(isCycleCalibrationInvalid(4000)).toBe(false);
    expect(tapCycleRed(4000, 32001)).toBe("invalid");
    expect(isCycleCalibrationInvalid(4000)).toBe(true);
    expect(calibratedCyclePeriodMs(4000)).toBe(5200);

    // Boundary values (exact 0.5x and exact 3x) are accepted on retry
    expect(tapCycleRed(4000, 40000)).toBe("waiting");
    expect(tapCycleRed(4000, 42000)).toBe("calibrated");
    expect(calibratedCyclePeriodMs(4000)).toBe(2000);

    expect(tapCycleRed(4000, 50000)).toBe("waiting");
    expect(tapCycleRed(4000, 62000)).toBe("calibrated");
    expect(calibratedCyclePeriodMs(4000)).toBe(12000);
  });

  it("stores calibrations independently per nominal period, supports cancel and reset", () => {
    expect(tapCycleRed(4000, 0)).toBe("waiting");
    expect(tapCycleRed(4000, 5500)).toBe("calibrated");
    expect(tapCycleRed(8000, 0)).toBe("waiting");
    expect(tapCycleRed(8000, 10500)).toBe("calibrated");

    expect(tapCycleRed(4000, 1000)).toBe("waiting");
    cancelPendingCycleCalibration();
    expect(isCycleCalibrationPending(4000)).toBe(false);

    resetCycleCalibration(4000);
    expect(calibratedCyclePeriodMs(4000)).toBeNull();
    expect(calibratedCyclePeriodMs(8000)).toBe(10500);
    expect(JSON.parse(localStorage.getItem(CYCLE_CALIBRATION_STORAGE_KEY)!)).toEqual({ "8000": 10500 });

    resetCycleCalibration(8000);
    expect(localStorage.getItem(CYCLE_CALIBRATION_STORAGE_KEY)).toBeNull();
  });

  it("reloads valid entries from localStorage and ignores malformed data or storage errors", () => {
    localStorage.setItem(
      CYCLE_CALIBRATION_STORAGE_KEY,
      JSON.stringify({ "4000": 5600.6, "5000": 100, bad: 5000, "6000": "nope" }),
    );
    reloadCycleCalibration();
    expect(calibratedCyclePeriodMs(4000)).toBe(5601);
    expect(calibratedCyclePeriodMs(5000)).toBeNull();
    expect(calibratedCyclePeriodMs(6000)).toBeNull();

    localStorage.setItem(CYCLE_CALIBRATION_STORAGE_KEY, "{not-json");
    reloadCycleCalibration();
    expect(calibratedCyclePeriodMs(4000)).toBeNull();

    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("denied");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("quota");
    });
    vi.spyOn(Storage.prototype, "removeItem").mockImplementation(() => {
      throw new Error("denied");
    });

    expect(() => reloadCycleCalibration()).not.toThrow();
    expect(tapCycleRed(4000, 100)).toBe("waiting");
    expect(tapCycleRed(4000, 5100)).toBe("calibrated");
    expect(calibratedCyclePeriodMs(4000)).toBe(5000);
    expect(() => resetCycleCalibration(4000)).not.toThrow();
    expect(calibratedCyclePeriodMs(4000)).toBeNull();
  });
});
