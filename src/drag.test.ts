import { expect, test } from "vitest";
import { Drag, POKE_SLOP } from "./drag";

const at = (x: number, y = 0) => ({ x, y });

test("short_press_is_a_click", () => {
  const drag = new Drag();
  drag.press(at(100), at(110, 20));
  expect(drag.move(at(112))).toBeUndefined();
  expect(drag.move(at(90, 3))).toBeUndefined();
  expect(drag.active).toBe(false);
  expect(drag.end()).toBe(false);
  expect(drag.clicks).toBe(true);
});

test("moving_more_than_12_px_drags_and_never_clicks", () => {
  const drag = new Drag();
  drag.press(at(100), at(110, 20));
  expect(drag.move(at(113))).toEqual(at(123, 20));
  // Coming back does not turn it into a click again.
  expect(drag.move(at(100))).toEqual(at(110, 20));
  expect(drag.active).toBe(true);
  expect(drag.end()).toBe(true);
  expect(drag.clicks).toBe(false);
  drag.press(at(0), at(0));
  drag.end();
  expect(drag.clicks).toBe(true);
});

test("a_hand_that_slips_while_poking_still_clicks", () => {
  const drag = new Drag();
  drag.press(at(100), at(100), POKE_SLOP);
  expect(drag.move(at(132))).toBeUndefined();
  expect(drag.end()).toBe(false);
  expect(drag.clicks).toBe(true);
  // A real pull still drags, and the next press is as sensitive as ever.
  drag.press(at(100), at(100), POKE_SLOP);
  expect(drag.move(at(133))).toEqual(at(133));
  drag.end();
  drag.press(at(100), at(100));
  expect(drag.move(at(113))).toEqual(at(113));
});

test("a_window_that_moves_under_the_hand_is_no_drag", () => {
  const drag = new Drag();
  drag.rebase(({ x, y }) => ({ x: x - 1920, y }));
  drag.press(at(1900), at(1890, 20));
  drag.rebase(({ x, y }) => ({ x: x - 1920, y }));
  expect(drag.move(at(-10))).toBeUndefined();
  expect(drag.move(at(-33))).toEqual(at(-43, 20)); // held where it was pressed
});

test("every_ending_is_final", () => {
  const drag = new Drag();
  drag.press(at(0), at(0));
  drag.move(at(50));
  expect(drag.end()).toBe(true);
  // Pointer up, lost capture and the app may all report the same ending.
  expect(drag.end()).toBe(false);
  expect(drag.active).toBe(false);
  expect(drag.move(at(90))).toBeUndefined();
});

test("nothing_moves_without_a_press", () => {
  expect(new Drag().move(at(500))).toBeUndefined();
  expect(new Drag().end()).toBe(false);
});

test("cancelled_press_is_not_a_click", () => {
  const drag = new Drag();
  drag.press(at(0), at(0));
  drag.cancel();
  drag.end();
  expect(drag.clicks).toBe(false);
  drag.press(at(0), at(0));
  drag.end();
  expect(drag.clicks).toBe(true);
});
