import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import {
  entered, fromDesktop, inside, Lookout, loudness, type Monitor, monitorAt, neighbour, onDesktop, onlyAside, pixels, sameMonitor,
  screenOf, SETTLED, toDesktop,
} from "./surroundings";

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

/** A monitor with a taskbar of 48 CSS pixels at its foot. */
const named = (name: string, x: number, y: number, width: number, height: number, scaleFactor = 1): Monitor => ({
  name, position: { x, y }, size: { width, height }, scaleFactor,
  workArea: { position: { x, y }, size: { width, height: height - 48 * scaleFactor } },
});
const first = named("1", 0, 0, 1920, 1080);
const large = named("2", 1920, 0, 2880, 1800, 1.5);
const west = named("3", -1280, 200, 1280, 720);
const desk = [first, large, west];

test("a_spot_is_the_same_on_the_desktop_at_every_scale", () => {
  expect(toDesktop({ x: 100, y: 50 }, first)).toEqual({ x: 100, y: 50 });
  expect(toDesktop({ x: 100, y: 50 }, large)).toEqual({ x: 2070, y: 75 });
  expect(toDesktop({ x: 100, y: 50 }, west)).toEqual({ x: -1180, y: 250 });
  expect(fromDesktop({ x: 2070, y: 75 }, large)).toEqual({ x: 100, y: 50 });
  expect(fromDesktop({ x: -1180, y: 250 }, west)).toEqual({ x: 100, y: 50 });
  expect(fromDesktop({ x: -10, y: 250 }, first)).toEqual({ x: -10, y: 250 });
});

test("a_neighbour_touches_that_side_and_reaches_that_height", () => {
  expect(neighbour(desk, first, "right", 500)).toBe(large);
  expect(neighbour(desk, first, "left", 500)).toBe(west);
  expect(neighbour(desk, large, "left", 500)).toBe(first);
  expect(neighbour(desk, west, "right", 500)).toBe(first);
  // Above and below the lower, smaller one there is nothing.
  expect(neighbour(desk, first, "left", 199)).toBeUndefined();
  expect(neighbour(desk, first, "left", 200)).toBe(west);
  expect(neighbour(desk, first, "left", 919)).toBe(west);
  expect(neighbour(desk, first, "left", 920)).toBeUndefined();
  expect(neighbour(desk, large, "left", 1100)).toBeUndefined();
  expect(neighbour(desk, large, "right", 500)).toBeUndefined();
  expect(neighbour(desk, west, "left", 500)).toBeUndefined();
  expect(neighbour([first, named("4", 0, 1080, 1920, 1080)], first, "right", 500)).toBeUndefined();
  expect(neighbour([], first, "right", 500)).toBeUndefined();
});

test("the_monitor_under_the_pointer", () => {
  expect(monitorAt(desk, { x: 1919, y: 0 })).toBe(first);
  expect(monitorAt(desk, { x: 1920, y: 0 })).toBe(large);
  expect(monitorAt(desk, { x: -1, y: 500 })).toBe(west);
  expect(monitorAt(desk, { x: -1, y: 100 })).toBeUndefined();
  expect(monitorAt(desk, { x: 4799, y: 1799 })).toBe(large);
  expect(monitorAt(desk, { x: 4800, y: 1799 })).toBeUndefined();
});

test("a_hand_on_the_border_has_entered_nothing_yet", () => {
  expect(entered(desk, first, { x: 1919, y: 500 })).toBeUndefined();
  expect(entered(desk, first, { x: 1920, y: 500 })).toBeUndefined();
  // 24 CSS pixels deep, which are more on the large one. Its other edges do not count.
  expect(entered(desk, first, { x: 1920 + 34, y: 500 })).toBeUndefined();
  expect(entered(desk, first, { x: 1920 + 35, y: 500 })).toBe(large);
  expect(entered(desk, first, { x: 1920 + 35, y: 0 })).toBe(large);
  expect(entered(desk, first, { x: 4799, y: 1799 })).toBe(large);
  expect(entered(desk, first, { x: -23, y: 500 })).toBeUndefined();
  expect(entered(desk, first, { x: -24, y: 500 })).toBe(west);
  expect(entered(desk, first, { x: -500, y: 100 })).toBeUndefined(); // nothing there
  // As deep on the way back.
  expect(entered(desk, large, { x: 1897, y: 500 })).toBeUndefined();
  expect(entered(desk, large, { x: 1896, y: 500 })).toBe(first);
});

test("the_pointer_stays_where_it_is_when_the_window_moves_under_it", () => {
  const last = { x: 1950, y: 400 };
  // Still seen from the first monitor, then already from the second.
  expect(onDesktop({ x: 1960, y: 402 }, [first, large], last)).toEqual({ x: 1960, y: 402 });
  expect(onDesktop({ x: 40, y: 402 }, [first, large], last)).toEqual({ x: 1960, y: 402 });
  expect(onDesktop({ x: 40, y: 402 }, [first], last)).toEqual({ x: 40, y: 402 });
  expect(onDesktop({ x: 1275, y: 102 }, [first, west], { x: -8, y: 300 })).toEqual({ x: -5, y: 302 });
});

test("whatever_the_scale_and_height_it_arrives_inside_the_work_area", () => {
  for (const from of desk) {
    for (const to of desk) {
      for (const spot of [{ x: -30, y: 90 }, { x: 1950, y: 1070 }, { x: 900, y: 2000 }, { x: 5, y: -10 }]) {
        const pose = { ...fromDesktop(toDesktop(spot, from), to), size: 96, tilt: 5 };
        const { left, right, top, bottom } = screenOf(to);
        const { x, y, size, tilt } = inside(pose, screenOf(to));
        expect(x).toBeGreaterThanOrEqual(left + 48);
        expect(x).toBeLessThanOrEqual(right - 48);
        expect(y).toBeGreaterThanOrEqual(top + 96);
        expect(y).toBeLessThanOrEqual(bottom);
        expect([size, tilt]).toEqual([96, 5]);
      }
    }
  }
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

  test("a_monitor_that_was_asked_for_is_handed_on_in_the_hand", async () => {
    const followed: string[] = [];
    const answers = ["A", "B"];
    const lookout = new Lookout(
      () => Promise.resolve({ name: answers.shift()! }),
      ({ name }) => name !== "B",
      ({ name }) => followed.push(name),
    );
    await lookout.measure();
    expect(followed).toEqual([]);
    await lookout.measure();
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
    expect(onlyAside(before, { ...before, muted: true })).toBe(true);
    expect(onlyAside({ ...before, muted: true }, before)).toBe(true);
    expect(onlyAside(before, { ...before, hint: "a" })).toBe(true);
    expect(onlyAside({ ...before, hint: "a" }, { ...before, hint: null })).toBe(true);
  });

  test("anything_else_does", () => {
    expect(onlyAside(before, { ...before })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: false })).toBe(false); // missing means false
    expect(onlyAside(before, { ...before, muted: false })).toBe(false);
    expect(onlyAside(before, { ...before, hint: null })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: true, visible: false })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: true, view: { stage: "calm" } })).toBe(false);
  });
});
