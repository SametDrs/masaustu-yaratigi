import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { LINES, type Occasion, Shake, Speaker, wakeAfter } from "./lines";

const MINUTE = 60_000;

describe("speaker", () => {
  test("never_twice_in_a_row", () => {
    for (const random of [() => 0, () => 0.5, () => 0.999999, Math.random]) {
      const speaker = new Speaker(random);
      const last: Partial<Record<Occasion, string>> = {};
      for (let i = 0; i < 100; i++) {
        // Also with other occasions in between.
        for (const occasion of Object.keys(LINES) as Occasion[]) {
          const line = speaker.line(occasion);
          expect(LINES[occasion]).toContain(line);
          expect(line).not.toBe(last[occasion]);
          last[occasion] = line;
        }
      }
    }
  });

  test("every_line_gets_its_turn", () => {
    const steps = Array.from({ length: 100 }, (_, i) => (i * 37 % 100) / 100);
    let at = 0;
    const speaker = new Speaker(() => steps[at++ % steps.length]);
    for (const occasion of Object.keys(LINES) as Occasion[]) {
      const said = new Set(Array.from({ length: 200 }, () => speaker.line(occasion)));
      expect([...said].sort()).toEqual([...LINES[occasion]].sort());
    }
  });
});

describe("shake", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  /** Goes from one spot to the next in small moves, `ms` for each way. Tells how often it was a shake. */
  const moves = (shake: Shake, spots: number[], ms: number, heard = true) => {
    let shaken = 0;
    for (let i = 1; i < spots.length; i++) {
      for (let part = 1; part <= 10; part++) {
        vi.advanceTimersByTime(ms / 10);
        if (shake.add(spots[i - 1] + ((spots[i] - spots[i - 1]) * part) / 10, Date.now(), heard)) shaken++;
      }
    }
    return shaken;
  };
  const held = (x: number) => {
    const shake = new Shake();
    shake.press();
    shake.add(x, Date.now());
    return shake;
  };

  test("four_turns_shake_once_per_press", () => {
    const shake = held(500);
    expect(moves(shake, [500, 600, 500, 600, 500], 200)).toBe(0); // three turns
    expect(moves(shake, [500, 600], 200)).toBe(1);
    expect(moves(shake, [600, 500, 600, 500, 600, 500, 600], 100)).toBe(0);
    shake.press();
    expect(moves(shake, [600, 500, 600, 500, 600, 500], 200)).toBe(1);
  });

  test("slow_turns_do_not_shake", () => {
    expect(moves(held(500), [500, 600, 500, 600, 500, 600, 500, 600], 400)).toBe(0);
  });

  test("short_ways_do_not_shake", () => {
    expect(moves(held(500), [500, 559, 500, 559, 500, 559, 500, 559], 50)).toBe(0);
    // Nor do they end a long one.
    expect(moves(held(0), [0, 100, 60, 200, 160, 300, 260, 400, 360, 500], 50)).toBe(0);
  });

  test("around_the_spot_where_it_was_pressed", () => {
    expect(moves(held(500), [500, 540, 460, 540, 460, 540, 460, 540], 100)).toBe(1);
  });

  test("while_nobody_listens_it_only_keeps_count", () => {
    const shake = held(500);
    expect(moves(shake, [500, 600, 500, 600, 500, 600, 500], 100, false)).toBe(0);
    expect(moves(shake, [500, 600], 100)).toBe(1); // still shaken as somebody does
    expect(moves(shake, [600, 500, 600, 500, 600, 500, 600], 100)).toBe(0);
  });

  test("what_it_missed_makes_no_turn", () => {
    const shake = held(500);
    moves(shake, [500, 600], 100);
    moves(shake, [600, 100], 100, false); // one turn
    expect(moves(shake, [100, 0, 100, 0], 100)).toBe(0); // two more
    expect(moves(shake, [0, 100], 100)).toBe(1);
  });

  test("another_monitor_is_no_turn", () => {
    const shake = held(1500);
    expect(moves(shake, [1500, 1800, 1700, 1800, 1700], 100)).toBe(0); // three turns
    shake.rebase((x) => (x - 1920) / 1.5);
    const over = (x: number) => (x - 1920) / 1.5;
    expect(moves(shake, [1700, 1600, 1500].map(over), 100)).toBe(0); // the same way on
    expect(moves(shake, [1500, 1600].map(over), 100)).toBe(1);
  });
});

test("wakes_between_8_and_15_minutes", () => {
  expect(wakeAfter(0)).toBe(8 * MINUTE);
  expect(wakeAfter(0.5)).toBe(11.5 * MINUTE);
  expect(wakeAfter(0.999999)).toBeLessThan(15 * MINUTE);
  expect(wakeAfter(0.999999)).toBeGreaterThan(14.9 * MINUTE);
});
