import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ago, label, Press, Still, stillWanted, type Status } from "./sessions";

test("time_is_told_in_minutes_and_hours", () => {
  const cases: [number, string][] = [
    [0, "<1 dk"],
    [59, "<1 dk"],
    [60, "1 dk"],
    [299, "4 dk"],
    [3599, "59 dk"],
    [3600, "1 sa 0 dk"],
    [3900, "1 sa 5 dk"],
    [90_000, "25 sa 0 dk"],
  ];
  for (const [seconds, text] of cases) expect(ago(seconds)).toBe(text);
});

test("every_status_has_its_words", () => {
  const cases: [Status, string][] = [
    ["working", "çalışıyor"],
    ["approval", "onay bekliyor"],
    ["question", "soru sordu"],
    ["done", "bitti"],
    ["failed", "hata verdi"],
    ["idle", "boşta"],
  ];
  for (const [status, text] of cases) expect(label({ status })).toBe(text);
});

test("an_answer_opens_no_card_once_the_pointer_has_left", () => {
  expect(stillWanted(false, false)).toBe(true);
  expect(stillWanted(false, true)).toBe(false);
  // An open one is closed by its own timer, and until then it goes on.
  expect(stillWanted(true, true)).toBe(true);
});

test("nothing_is_replaced_during_a_press", () => {
  const draw = vi.fn();
  const press = new Press<number>(draw);
  press.show(1);
  press.down();
  press.show(2);
  press.show(3);
  expect(draw.mock.calls).toEqual([[1]]);
  expect(press.up()).toBe(true);
  expect(draw.mock.calls).toEqual([[1], [3]]); // only the newest
  expect(press.up()).toBe(false);
  press.show(4);
  expect(draw).toHaveBeenLastCalledWith(4);
});

test("a_card_closed_during_a_press_shows_nothing_more", () => {
  const draw = vi.fn();
  const press = new Press<number>(draw);
  press.down();
  press.show(1);
  press.forget();
  expect(press.up()).toBe(false);
  expect(draw).not.toHaveBeenCalled();
  press.show(2); // open again
  expect(draw).toHaveBeenCalledTimes(1);
});

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

const still = () => {
  const rested = vi.fn();
  return { rested, hand: new Still(rested) };
};

test("a_hand_that_does_not_move_is_still_after_half_a_second", () => {
  const { rested, hand } = still();
  hand.move(10, 10);
  vi.advanceTimersByTime(499);
  hand.move(13, 10); // a tremble
  expect(rested).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(rested).toHaveBeenCalledTimes(1);
  hand.move(12, 11);
  vi.advanceTimersByTime(5000);
  expect(rested).toHaveBeenCalledTimes(1); // told once
});

test("moving_starts_the_wait_again", () => {
  const { rested, hand } = still();
  hand.move(10, 10);
  vi.advanceTimersByTime(400);
  hand.move(14, 10);
  vi.advanceTimersByTime(499);
  expect(rested).not.toHaveBeenCalled();
  vi.advanceTimersByTime(1);
  expect(rested).toHaveBeenCalledTimes(1);
});

test("creeping_on_is_moving", () => {
  const { rested, hand } = still();
  for (let x = 0; x <= 20; x += 2) {
    hand.move(x, 0);
    vi.advanceTimersByTime(200);
  }
  expect(rested).not.toHaveBeenCalled();
});

test("leaving_stops_the_wait", () => {
  const { rested, hand } = still();
  hand.move(10, 10);
  vi.advanceTimersByTime(400);
  hand.leave();
  vi.advanceTimersByTime(5000);
  expect(rested).not.toHaveBeenCalled();
  hand.move(10, 10); // back at the same place
  vi.advanceTimersByTime(500);
  expect(rested).toHaveBeenCalledTimes(1);
});

test("after_a_press_the_hand_has_to_move_first", () => {
  const { rested, hand } = still();
  hand.move(10, 10);
  hand.spent(10, 10);
  hand.move(11, 10);
  vi.advanceTimersByTime(5000);
  expect(rested).not.toHaveBeenCalled();
  hand.move(20, 10);
  vi.advanceTimersByTime(500);
  expect(rested).toHaveBeenCalledTimes(1);
});
