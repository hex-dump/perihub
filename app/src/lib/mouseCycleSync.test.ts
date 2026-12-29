import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  applyPhaseLock,
  LIVE_RGB_POLL_MS,
  parseHexRgb,
  rgbHueTurn,
  shortestPhaseDeltaMs,
  startLiveCycleSync,
} from "./mouseCycleSync";

function mockAnimatedElement(initialTime: number, animationName = "svelte-abc123-mouse-rgb-cycle") {
  const anim = { animationName, currentTime: initialTime } as unknown as Animation;
  const element = {
    getAnimations: () => [anim],
  } as unknown as Element;
  return { element, anim };
}

function setDocumentHidden(hidden: boolean) {
  Object.defineProperty(document, "hidden", { value: hidden, configurable: true });
  document.dispatchEvent(new Event("visibilitychange"));
}

describe("mouseCycleSync math", () => {
  it("maps the 6-segment RGB cycle stops and real RGB samples to hue turns", () => {
    expect(parseHexRgb("#00dcff")).toEqual([0x00, 0xdc, 0xff]);
    expect(parseHexRgb("bad")).toBeNull();

    expect(rgbHueTurn(255, 0, 0)).toBeCloseTo(0, 6);
    expect(rgbHueTurn(255, 255, 0)).toBeCloseTo(1 / 6, 6);
    expect(rgbHueTurn(0, 255, 0)).toBeCloseTo(2 / 6, 6);
    expect(rgbHueTurn(0, 255, 255)).toBeCloseTo(3 / 6, 6);
    expect(rgbHueTurn(0, 0, 255)).toBeCloseTo(4 / 6, 6);
    expect(rgbHueTurn(255, 0, 255)).toBeCloseTo(5 / 6, 6);

    // Brightness-scaled orange (#804000) has the same hue as full-brightness (#ff8000): 30° = 1/12 turn.
    expect(rgbHueTurn(0x80, 0x40, 0x00)).toBeCloseTo(1 / 12, 6);
    // Actual G502 HERO sample: #22d864 -> green-cyan between 120° and 180°.
    const sampleHue = rgbHueTurn(0x22, 0xd8, 0x64)!;
    expect(sampleHue).toBeCloseTo((2 + (0x64 - 0x22) / (0xd8 - 0x22)) / 6, 6);

    expect(rgbHueTurn(0, 0, 0)).toBeNull();
    expect(rgbHueTurn(128, 128, 128)).toBeNull();
    expect(rgbHueTurn(255, 255, 255)).toBeNull();
  });

  it("phase-locks animation.currentTime with half-RTT compensation and no jumps on wrap", () => {
    expect(shortestPhaseDeltaMs(4980, 20, 5000)).toBeCloseTo(40, 6);
    expect(shortestPhaseDeltaMs(5010, 4990, 5000)).toBeCloseTo(-20, 6);

    // Wrap forward across cycle boundary: stays near 5000ms instead of jumping back to ~20ms.
    const forward = mockAnimatedElement(4980);
    // #ff0000 is hue 0; with 40ms RTT, target phase is 20ms -> delta +40ms -> 5020ms.
    expect(applyPhaseLock(forward.element, "#ff0000", 5000, 40)).toBe(true);
    expect(forward.anim.currentTime).toBeCloseTo(5020, 6);

    // Wrap backward near 0 stays non-negative.
    const nearZero = mockAnimatedElement(10);
    // #ff0006 is just under 360° (hue ≈ 0.99608 -> ~4980.4ms on 5000ms period).
    expect(applyPhaseLock(nearZero.element, "#ff0006", 5000, 0)).toBe(true);
    expect(nearZero.anim.currentTime as number).toBeGreaterThan(4900);
    expect(nearZero.anim.currentTime as number).toBeLessThan(5000);

    // Achromatic sample leaves currentTime unchanged.
    const dark = mockAnimatedElement(1234);
    expect(applyPhaseLock(dark.element, "#000000", 5000, 10)).toBe(false);
    expect(dark.anim.currentTime).toBe(1234);
  });
});

describe("startLiveCycleSync lifecycle", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    setDocumentHidden(false);
  });

  afterEach(() => {
    vi.useRealTimers();
    setDocumentHidden(false);
  });

  it("does not poll outside Tauri or under prefers-reduced-motion", () => {
    const { element } = mockAnimatedElement(0);
    const readLogoRgb = vi.fn(async () => "#00ff00");

    const stopNonTauri = startLiveCycleSync({
      element,
      periodMs: 6000,
      readLogoRgb,
      isTauriRuntime: () => false,
    });
    const stopReduced = startLiveCycleSync({
      element,
      periodMs: 6000,
      readLogoRgb,
      isTauriRuntime: () => true,
      reducedMotion: () => true,
    });

    vi.advanceTimersByTime(LIVE_RGB_POLL_MS * 3);
    expect(readLogoRgb).not.toHaveBeenCalled();
    stopNonTauri();
    stopReduced();
  });

  it("polls every 750ms with one request at a time, accounts for RTT, and cleans up on unmount", async () => {
    const { element, anim } = mockAnimatedElement(0);
    let clock = 1000;
    let resolveFirst!: (rgb: string | null) => void;
    const readLogoRgb = vi
      .fn<() => Promise<string | null>>()
      .mockImplementationOnce(
        () =>
          new Promise((resolve) => {
            resolveFirst = (rgb) => {
              clock += 40; // 40ms roundtrip
              resolve(rgb);
            };
          }),
      )
      .mockImplementation(async () => {
        clock += 20;
        return "#0000ff"; // hue 4/6 -> 4000ms on 6000ms period + 10ms half-RTT = 4010ms
      });

    const stop = startLiveCycleSync({
      element,
      periodMs: 6000,
      readLogoRgb,
      isTauriRuntime: () => true,
      reducedMotion: () => false,
      now: () => clock,
    });

    // While first request is still in flight, advancing time must not overlap a second request.
    expect(readLogoRgb).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(LIVE_RGB_POLL_MS * 2);
    expect(readLogoRgb).toHaveBeenCalledTimes(1);

    // Resolve first request with #00ff00 (hue 2/6 -> 2000ms + 20ms half-RTT = 2020ms).
    resolveFirst("#00ff00");
    await Promise.resolve();
    expect(anim.currentTime).toBeCloseTo(2020, 6);

    // Next poll fires after 750ms.
    await vi.advanceTimersByTimeAsync(LIVE_RGB_POLL_MS);
    expect(readLogoRgb).toHaveBeenCalledTimes(2);
    expect(anim.currentTime).toBeCloseTo(4010, 6);

    // Cleanup stops further polling.
    stop();
    await vi.advanceTimersByTimeAsync(LIVE_RGB_POLL_MS * 3);
    expect(readLogoRgb).toHaveBeenCalledTimes(2);
  });

  it("pauses while hidden, ignores stale async responses, and resumes when visible", async () => {
    const { element, anim } = mockAnimatedElement(0);
    let resolveInFlight!: (rgb: string | null) => void;
    const readLogoRgb = vi
      .fn<() => Promise<string | null>>()
      .mockImplementationOnce(() => new Promise((resolve) => (resolveInFlight = resolve)))
      .mockResolvedValue("#00ffff"); // hue 3/6 -> 3000ms on 6000ms period

    const stop = startLiveCycleSync({
      element,
      periodMs: 6000,
      readLogoRgb,
      isTauriRuntime: () => true,
      reducedMotion: () => false,
      now: () => 0,
    });

    expect(readLogoRgb).toHaveBeenCalledTimes(1);

    // Hide while first read is in flight: stale reply must be ignored and no further polls run.
    setDocumentHidden(true);
    resolveInFlight("#00ff00");
    await Promise.resolve();
    expect(anim.currentTime).toBe(0);

    await vi.advanceTimersByTimeAsync(LIVE_RGB_POLL_MS * 3);
    expect(readLogoRgb).toHaveBeenCalledTimes(1);

    // Becoming visible resumes immediately.
    setDocumentHidden(false);
    await Promise.resolve();
    expect(readLogoRgb).toHaveBeenCalledTimes(2);
    expect(anim.currentTime).toBeCloseTo(3000, 6);

    stop();
  });

  it("stops permanently on unsupported (null) or failed reads", async () => {
    const unsupported = mockAnimatedElement(500);
    const readNull = vi.fn(async () => null);
    const stopNull = startLiveCycleSync({
      element: unsupported.element,
      periodMs: 6000,
      readLogoRgb: readNull,
      isTauriRuntime: () => true,
      reducedMotion: () => false,
    });
    await Promise.resolve();
    await vi.advanceTimersByTimeAsync(LIVE_RGB_POLL_MS * 3);
    expect(readNull).toHaveBeenCalledTimes(1);
    expect(unsupported.anim.currentTime).toBe(500);
    stopNull();

    const failed = mockAnimatedElement(700);
    const readErr = vi.fn(async () => {
      throw new Error("HID++ error 0x02");
    });
    const stopErr = startLiveCycleSync({
      element: failed.element,
      periodMs: 6000,
      readLogoRgb: readErr,
      isTauriRuntime: () => true,
      reducedMotion: () => false,
    });
    await Promise.resolve();
    await vi.advanceTimersByTimeAsync(LIVE_RGB_POLL_MS * 3);
    expect(readErr).toHaveBeenCalledTimes(1);
    expect(failed.anim.currentTime).toBe(700);
    stopErr();
  });
});
