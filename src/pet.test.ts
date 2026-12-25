import { describe, expect, test } from "vitest";
import { LINGER, Pet, STROKE, TURNS, WITHIN } from "./pet";

/** Moves through `xs`, `every` milliseconds apart, and tells which moves were strokes of petting. */
const stroke = (pet: Pet, xs: number[], every = 100, from = 0) => xs.map((x, i) => pet.move(x, from + i * every));
const BACK_AND_FORTH = [0, 40, 0, 40, 0]; // the third turn is the last move

describe("pet", () => {
  test("starts_at_the_third_change_of_direction", () => {
    const pet = new Pet();
    expect(stroke(pet, BACK_AND_FORTH)).toEqual([false, false, false, false, true]);
    expect(pet.active(400)).toBe(true);
    expect([TURNS, STROKE, WITHIN, LINGER]).toEqual([3, 15, 2000, 1500]);
  });

  test("one_pass_never_counts", () => {
    const pet = new Pet();
    expect(stroke(pet, Array.from({ length: 40 }, (_, i) => i * 8))).not.toContain(true);
    expect(pet.active(4000)).toBe(false);
  });

  test("jitter_does_not_count", () => {
    const pet = new Pet();
    const shaking = Array.from({ length: 40 }, (_, i) => (i % 2) * (STROKE - 1));
    expect(stroke(pet, shaking, 20)).not.toContain(true);
  });

  test("jitter_within_a_pass_is_no_turn", () => {
    const pet = new Pet();
    expect(stroke(pet, [0, 30, 25, 50, 42, 70, 60, 90, 80, 110], 20)).not.toContain(true);
  });

  test("small_steps_make_up_a_stroke", () => {
    const pet = new Pet();
    expect(stroke(pet, [0, 8, 16, 8, 0, 8, 16, 8, 0], 50)).toContain(true);
  });

  test("slow_strokes_do_not_count", () => {
    const pet = new Pet();
    expect(stroke(pet, [0, 40, 0, 40, 0, 40, 0, 40], WITHIN / 2 + 1)).not.toContain(true);
  });

  test("leaving_starts_the_count_anew", () => {
    const pet = new Pet();
    stroke(pet, BACK_AND_FORTH.slice(0, 4));
    pet.leave();
    expect(stroke(pet, BACK_AND_FORTH.slice(0, 4), 100, 400)).not.toContain(true);
    expect(pet.move(0, 800)).toBe(true);
  });

  test("ends_a_while_after_the_last_stroke", () => {
    const pet = new Pet();
    stroke(pet, BACK_AND_FORTH);
    expect(pet.active(400 + LINGER - 1)).toBe(true);
    expect(pet.active(400 + LINGER)).toBe(false);
  });

  test("each_further_stroke_keeps_it_going_even_a_slow_one", () => {
    const pet = new Pet();
    stroke(pet, BACK_AND_FORTH);
    expect(pet.move(40, 1800)).toBe(true);
    expect(pet.active(1800 + LINGER - 1)).toBe(true);
  });

  test("reset_ends_it_at_once", () => {
    const pet = new Pet();
    stroke(pet, BACK_AND_FORTH);
    pet.reset();
    expect(pet.active(401)).toBe(false);
    expect(pet.move(40, 500)).toBe(false);
  });
});
