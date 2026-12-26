import { expect, test } from "vitest";
import { Crossing } from "./crossing";

test("it_waits_until_the_window_is_there", () => {
  const crossing = new Crossing();
  expect([crossing.waiting, crossing.active]).toEqual([false, false]);
  crossing.ask("2", true);
  expect([crossing.waiting, crossing.active, crossing.wants("2"), crossing.wants("1")]).toEqual([true, true, true, false]);
  // A move that failed is told, too.
  expect(crossing.reach("1", false)).toBeUndefined();
  expect(crossing.waiting).toBe(true);
  expect(crossing.reach("2", true)).toEqual({ how: "there", keep: true });
  expect([crossing.waiting, crossing.active]).toEqual([false, false]);
  expect(crossing.reach("2", false)).toBeUndefined();
});

test("a_monitor_nobody_asked_for_is_none_of_its_business", () => {
  const crossing = new Crossing();
  expect(crossing.reach("2", true)).toBeUndefined();
  expect(crossing.reach(null, true)).toBeUndefined();
  expect(crossing.reach(undefined, true)).toBeUndefined();
  crossing.ask("2", true);
  expect(crossing.reach("3", true)).toBeUndefined();
});

test("without_an_answer_that_side_is_shut_until_it_is_pardoned", () => {
  const crossing = new Crossing();
  crossing.ask("2", true);
  expect(crossing.refuses("2")).toBe(false);
  expect(crossing.giveUp()).toBe(true);
  expect([crossing.waiting, crossing.refuses("2"), crossing.refuses("1")]).toEqual([false, true, false]);
  crossing.pardon();
  expect(crossing.refuses("2")).toBe(false);
});

test("a_late_answer_still_counts_until_it_is_forgotten", () => {
  const crossing = new Crossing();
  crossing.ask("2", true);
  crossing.giveUp();
  expect(crossing.wants("2")).toBe(true);
  expect(crossing.reach("2", true)).toEqual({ how: "late", keep: true });
  expect([crossing.active, crossing.refuses("2")]).toEqual([false, false]);
  crossing.ask("2", true);
  crossing.giveUp();
  crossing.forget();
  expect([crossing.active, crossing.wants("2")]).toEqual([false, false]);
  expect(crossing.reach("2", true)).toBeUndefined();
});

test("called_back_it_only_passes_through_and_keeps_nothing", () => {
  const crossing = new Crossing();
  crossing.ask("2", true);
  crossing.ask("1", false);
  expect(crossing.reach("2", true)).toEqual({ how: "through", keep: false });
  expect(crossing.waiting).toBe(true);
  expect(crossing.reach("1", true)).toEqual({ how: "there", keep: false });
  // The window had not left yet.
  crossing.ask("2", true);
  crossing.ask("1", false);
  expect(crossing.reach("1", false)).toEqual({ how: "there", keep: false });
  expect(crossing.reach("2", true)).toEqual({ how: "late", keep: false });
});

test("called_back_after_giving_up_it_keeps_nothing_either", () => {
  const crossing = new Crossing();
  crossing.ask("2", true);
  crossing.giveUp();
  crossing.ask("1", false);
  expect(crossing.giveUp()).toBe(false);
  expect(crossing.reach("2", true)).toEqual({ how: "late", keep: false });
});

test("in_the_hand_again_nothing_from_before_makes_a_home", () => {
  const crossing = new Crossing();
  crossing.ask("2", true);
  crossing.giveUp();
  crossing.disown();
  expect(crossing.reach("2", true)).toEqual({ how: "late", keep: false });
  // Dropped on the way there, it still lives there, but not where it was to go before.
  crossing.ask("3", true);
  crossing.giveUp();
  crossing.ask("2", true);
  crossing.disown();
  expect(crossing.reach("2", true)).toEqual({ how: "there", keep: true });
  expect(crossing.reach("3", true)).toEqual({ how: "late", keep: false });
});

test("asked_twice_for_the_same_one_answer_is_enough", () => {
  const crossing = new Crossing();
  crossing.ask("2", true);
  crossing.giveUp();
  crossing.pardon();
  crossing.ask("2", true);
  expect(crossing.reach("2", true)).toEqual({ how: "there", keep: true });
  expect(crossing.active).toBe(false);
});
