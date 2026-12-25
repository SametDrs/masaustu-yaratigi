import { describe, expect, test } from "vitest";
import { CALM_AFTER, cornered, HOLD_FOR, PHRASES, Poke } from "./poke";

/** Clicks `times` in a row, a tenth of a second apart, and tells the reactions. */
const hit = (poke: Poke, times: number, from = 0) =>
  Array.from({ length: times }, (_, i) => poke.click(from + i * 100, false).reaction);

describe("poke", () => {
  test("squash_then_hurt_at_three_then_flee_at_six", () => {
    const poke = new Poke();
    expect(hit(poke, 7)).toEqual(["squash", "squash", "hurt", "hurt", "hurt", "flee", "turn"]);
  });

  test("only_the_first_click_of_a_series_is_first", () => {
    const poke = new Poke();
    expect([0, 100, 200].map((t) => poke.click(t, false).first)).toEqual([true, false, false]);
    poke.reset();
    expect(poke.click(300, false).first).toBe(true);
  });

  test("hurt_from_the_third_click", () => {
    const poke = new Poke();
    hit(poke, 2);
    expect([poke.active, poke.hurt]).toEqual([true, false]);
    hit(poke, 1, 200);
    expect(poke.hurt).toBe(true);
  });

  test("calms_down_after_four_seconds_without_a_touch", () => {
    const poke = new Poke();
    expect(poke.calm(10_000)).toBe(false); // nothing to calm
    poke.click(1000, false);
    expect(poke.calm(1000 + CALM_AFTER - 1)).toBe(false);
    expect(poke.calm(1000 + CALM_AFTER)).toBe(true);
    expect(CALM_AFTER).toBe(4000);
  });

  test("a_click_in_flight_extends_it", () => {
    const poke = new Poke();
    hit(poke, 6);
    expect(poke.click(3000, false).reaction).toBe("turn");
    expect(poke.calm(500 + CALM_AFTER)).toBe(false);
    expect(poke.calm(3000 + CALM_AFTER)).toBe(true);
  });

  test("it_does_not_calm_down_while_held_and_counts_from_the_release", () => {
    const poke = new Poke();
    poke.click(0, false);
    poke.press(1000);
    expect(poke.calm(60_000)).toBe(false);
    poke.release(60_000);
    expect(poke.calm(60_000 + CALM_AFTER - 1)).toBe(false);
    expect(poke.calm(60_000 + CALM_AFTER)).toBe(true);
  });

  test("a_phrase_only_when_cornered_in_flight", () => {
    const poke = new Poke();
    for (let i = 0; i < 6; i++) expect(poke.click(i, true).phrase).toBeUndefined();
    expect(poke.click(7, false).phrase).toBeUndefined();
    expect(PHRASES).toContain(poke.click(8, true).phrase);
  });

  test("cornered_near_either_edge", () => {
    const screen = { left: 0, right: 1920 };
    expect([48, 150, 1800, 1872].map((x) => cornered(x, screen))).toEqual([true, true, true, true]);
    expect([200, 960, 1700].map((x) => cornered(x, screen))).toEqual([false, false, false]);
  });

  test("a_long_hold_brings_one_phrase", () => {
    const poke = new Poke();
    expect(poke.longHold(10_000)).toBeUndefined(); // not held
    poke.press(0);
    expect(poke.longHold(HOLD_FOR - 1)).toBeUndefined();
    expect(PHRASES).toContain(poke.longHold(HOLD_FOR));
    expect(poke.longHold(HOLD_FOR * 2)).toBeUndefined();
    poke.release(HOLD_FOR * 2);
    expect(poke.longHold(HOLD_FOR * 4)).toBeUndefined();
  });

  test("knows_that_this_press_brought_a_phrase", () => {
    const poke = new Poke();
    poke.press(0);
    expect(poke.spoke).toBe(false);
    poke.longHold(HOLD_FOR);
    poke.release(HOLD_FOR + 100);
    expect(poke.spoke).toBe(true);
    poke.press(HOLD_FOR * 3);
    expect(poke.spoke).toBe(false);
  });

  test("an_alert_ends_the_series", () => {
    const poke = new Poke();
    hit(poke, 6);
    poke.reset();
    expect([poke.active, poke.hurt, poke.calm(60_000)]).toEqual([false, false, false]);
    expect(hit(poke, 1)).toEqual(["squash"]);
  });

  test("never_the_same_phrase_twice_in_a_row", () => {
    expect(PHRASES.length).toBeGreaterThanOrEqual(4);
    expect(PHRASES.length).toBeLessThanOrEqual(5);
    for (const random of [() => 0, () => 0.999999, Math.random]) {
      const poke = new Poke(random);
      let last = "";
      for (let i = 0; i < 200; i++) {
        const phrase = poke.phrase();
        expect(PHRASES).toContain(phrase);
        expect(phrase).not.toBe(last);
        last = phrase;
        if (i % 7 === 0) poke.reset();
      }
    }
  });
});
