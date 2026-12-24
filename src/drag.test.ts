import { expect, test } from "vitest";
import { Drag } from "./drag";

const at = (x: number, y = 0) => ({ x, y });

test("short_press_is_a_click", () => {
  const drag = new Drag();
  drag.press(at(100), at(110, 20));
  expect(drag.move(at(105))).toBeUndefined();
  expect(drag.move(at(96, 3))).toBeUndefined();
  expect(drag.active).toBe(false);
  expect(drag.end()).toBe(false);
  expect(drag.clicks).toBe(true);
});

test("moving_more_than_5_px_drags_and_never_clicks", () => {
  const drag = new Drag();
  drag.press(at(100), at(110, 20));
  expect(drag.move(at(106))).toEqual(at(116, 20));
  // Coming back does not turn it into a click again.
  expect(drag.move(at(100))).toEqual(at(110, 20));
  expect(drag.active).toBe(true);
  expect(drag.end()).toBe(true);
  expect(drag.clicks).toBe(false);
  drag.press(at(0), at(0));
  drag.end();
  expect(drag.clicks).toBe(true);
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
