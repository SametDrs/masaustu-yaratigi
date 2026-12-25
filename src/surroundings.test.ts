import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { Lookout, loudness, onlyAside, pixels, sameMonitor, screenOf, SETTLED } from "./surroundings";

const monitor = (x: number, width: number) => ({ position: { x, y: 0 }, size: { width, height: 1080 } });

describe("sameMonitor", () => {
  test("by_its_position_and_size", () => {
    expect(sameMonitor(monitor(0, 1920), monitor(0, 1920))).toBe(true);
    expect(sameMonitor(monitor(0, 1920), monitor(1920, 1920))).toBe(false);
    expect(sameMonitor(monitor(0, 1920), monitor(0, 2560))).toBe(false);
  });
});

test("what_touches_on_the_page_touches_in_pixels_at_every_scale", () => {
  for (const ratio of [1, 1.25, 1.5, 1.75, 2.25]) {
    for (let y = 100; y < 101; y += 0.05) {
      const height = 41.3;
      const card = pixels(10, y - height, 220, height, ratio);
      const creature = pixels(50, y, 96, 80, ratio);
      expect(card.y + card.height).toBeGreaterThanOrEqual(creature.y);
      expect(card.y + card.height).toBeLessThanOrEqual(creature.y + 2);
    }
  }
  expect(pixels(10, 20, 30, 40, 1)).toEqual({ x: 10, y: 20, width: 30, height: 40 });
});

test("the_screen_is_the_monitor_in_css_pixels_from_its_own_corner", () => {
  const second = {
    position: { x: -2880, y: 100 },
    size: { width: 2880, height: 1800 },
    workArea: { position: { x: -2820, y: 100 }, size: { width: 2820, height: 1725 } },
  };
  expect(screenOf({ ...second, scaleFactor: 1.5 })).toEqual({
    height: 1200, width: 1920, left: 40, top: 0, right: 1920, bottom: 1150,
  });
});

describe("Lookout", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  /** Measurements are answered by hand, in any order. */
  function watch() {
    const answers: ((name: string) => void)[] = [];
    const followed: string[] = [];
    const state = { held: false };
    const lookout = new Lookout(
      () => new Promise<{ name: string }>((resolve) => answers.push((name) => resolve({ name }))),
      () => state.held,
      ({ name }) => followed.push(name),
    );
    return { lookout, answers, followed, state };
  }

  test("an_older_monitor_never_replaces_a_newer_one", async () => {
    const { lookout, answers, followed } = watch();
    const both = [lookout.measure(), lookout.measure()];
    answers[1]("B");
    await both[1];
    answers[0]("A");
    await both[0];
    expect(followed).toEqual(["B"]);
  });

  test("while_held_only_the_newest_is_kept_for_the_release", async () => {
    const { lookout, answers, followed, state } = watch();
    const first = lookout.measure();
    state.held = true; // pressed while it was being measured
    answers[0]("A");
    await first;
    const second = lookout.measure();
    answers[1]("B");
    await second;
    lookout.settle();
    expect(followed).toEqual([]);
    state.held = false;
    lookout.settle();
    expect(followed).toEqual(["B"]); // at once, not after what waits behind it
    lookout.settle();
    expect(followed).toEqual(["B"]);
  });

  test("a_measurement_that_ends_after_the_release_counts_at_once", async () => {
    const { lookout, answers, followed, state } = watch();
    state.held = true;
    const only = lookout.measure();
    state.held = false;
    lookout.settle();
    expect(followed).toEqual([]);
    answers[0]("A");
    await only;
    expect(followed).toEqual(["A"]);
  });

  test("changes_close_together_are_measured_again_once", () => {
    const { lookout, answers } = watch();
    void lookout.changed();
    vi.advanceTimersByTime(SETTLED - 1);
    void lookout.changed();
    expect(answers.length).toBe(2);
    vi.advanceTimersByTime(SETTLED - 1);
    expect(answers.length).toBe(2);
    vi.advanceTimersByTime(1);
    expect(answers.length).toBe(3);
    vi.advanceTimersByTime(SETTLED * 2);
    expect(answers.length).toBe(3);
  });

  test("a_failed_measurement_changes_nothing", async () => {
    const error = vi.spyOn(console, "error").mockImplementation(() => {});
    const followed: object[] = [];
    const lookout = new Lookout(() => Promise.reject("gone"), () => false, (monitor) => followed.push(monitor));
    await lookout.changed();
    expect(followed).toEqual([]);
    expect(error).toHaveBeenCalledWith("gone");
    error.mockRestore();
  });
});

describe("loudness", () => {
  test("silent_when_quiet_off_or_at_zero", () => {
    expect(loudness(true, 50, false)).toBeCloseTo(0.4);
    expect(loudness(true, 50, undefined)).toBeCloseTo(0.4);
    expect([loudness(true, 50, true), loudness(false, 50, false), loudness(true, 0, false)]).toEqual([0, 0, 0]);
  });
});

describe("onlyAside", () => {
  const before = { view: { stage: "center" }, visible: true, helpers: 1 };

  test("little_ones_and_quiet_disturb_nothing", () => {
    expect(onlyAside(before, { ...before, helpers: 2 })).toBe(true);
    expect(onlyAside(before, { ...before, quiet: true })).toBe(true);
    expect(onlyAside(before, { ...before, helpers: 0, quiet: true })).toBe(true);
    expect(onlyAside(before, { ...before, hint: "a" })).toBe(true);
    expect(onlyAside({ ...before, hint: "a" }, { ...before, hint: null })).toBe(true);
  });

  test("anything_else_does", () => {
    expect(onlyAside(before, { ...before })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: false })).toBe(false); // missing means false
    expect(onlyAside(before, { ...before, hint: null })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: true, visible: false })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: true, view: { stage: "calm" } })).toBe(false);
  });
});
