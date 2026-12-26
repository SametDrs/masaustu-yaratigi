import { expect, test, vi } from "vitest";
import { homeOn, Homes, type Place, SAVE_WAIT } from "./homes";

const place = (x: number, screen: string | null = null): Place => ({ home: { x, y: 1 }, screen });
const settled = () => new Promise((resolve) => setTimeout(resolve));

/** An app that answers when told to. */
function app() {
  const sent: Place[] = [];
  const answers: { ok(): void; fail(): void }[] = [];
  const homes = new Homes((next) => {
    sent.push(next);
    return new Promise<void>((ok, fail) => answers.push({ ok, fail: () => fail(new Error("no")) }));
  });
  return { homes, sent, answers };
}

test("a_home_waits_until_the_one_before_is_saved", async () => {
  const { homes, sent, answers } = app();
  homes.save(place(0.1));
  homes.save(place(0.2));
  await settled();
  expect(sent).toEqual([place(0.1)]);
  answers[0].ok();
  await settled();
  expect(sent).toEqual([place(0.1), place(0.2)]);
});

test("the_echo_of_an_older_home_is_outdated_and_the_last_one_is_not", () => {
  const { homes } = app();
  homes.save(place(0.1));
  homes.save(place(0.2));
  expect(homes.outdated(place(0.1))).toBe(true);
  expect(homes.outdated(place(0.2))).toBe(false);
  expect(homes.outdated(place(0.1))).toBe(false); // by now somebody chose it
});

test("the_same_spot_on_another_screen_is_another_home", () => {
  const { homes } = app();
  homes.save(place(0.1, "a"));
  homes.save(place(0.1, "b"));
  expect(homes.outdated(place(0.1, "a"))).toBe(true);
  expect(homes.outdated(place(0.1, "b"))).toBe(false);
});

test("a_home_chosen_elsewhere_always_counts", () => {
  const { homes } = app();
  expect(homes.outdated({ home: null, screen: null })).toBe(false);
  homes.save(place(0.1));
  expect(homes.outdated({ home: null, screen: null })).toBe(false);
});

test("a_home_that_was_not_saved_has_no_echo_and_stops_nothing", async () => {
  const error = vi.spyOn(console, "error").mockImplementation(() => {});
  const { homes, sent, answers } = app();
  homes.save(place(0.1));
  homes.save(place(0.2));
  await settled();
  answers[0].ok();
  await settled();
  answers[1].fail();
  await settled();
  expect(homes.outdated(place(0.1))).toBe(false);
  homes.save(place(0.3));
  await settled();
  expect(sent.at(-1)).toEqual(place(0.3));
  expect(error).toHaveBeenCalledOnce();
  error.mockRestore();
});

test("writes_that_fail_after_their_echo_do_not_hide_what_is_still_to_come", async () => {
  const error = vi.spyOn(console, "error").mockImplementation(() => {});
  const { homes, answers } = app();
  homes.save(place(0.1));
  homes.save(place(0.2));
  homes.save(place(0.1));
  await settled();
  expect(homes.outdated(place(0.1))).toBe(true);
  answers[0].fail();
  await settled();
  expect(homes.outdated(place(0.2))).toBe(true); // the last one is still to come
  answers[1].fail();
  await settled();
  expect(homes.outdated(place(0.1))).toBe(false);
  answers[2].fail();
  await settled();
  expect(homes.outdated(place(0.1))).toBe(false);
  error.mockRestore();
});

test("an_echo_may_come_after_the_failure", async () => {
  const error = vi.spyOn(console, "error").mockImplementation(() => {});
  const { homes, answers } = app();
  homes.save(place(0.1));
  homes.save(place(0.2));
  homes.save(place(0.1));
  await settled();
  answers[0].fail();
  await settled();
  expect(homes.outdated(place(0.1))).toBe(true);
  answers[1].fail();
  await settled();
  expect(homes.outdated(place(0.2))).toBe(true);
  expect(homes.outdated(place(0.1))).toBe(false);
  error.mockRestore();
});

test("a_home_whose_saving_never_ends_holds_up_the_next_one_only_for_a_while", async () => {
  vi.useFakeTimers();
  const error = vi.spyOn(console, "error").mockImplementation(() => {});
  try {
    const { homes, sent, answers } = app();
    homes.save(place(0.1));
    homes.save(place(0.2));
    homes.save(place(0.3));
    await vi.advanceTimersByTimeAsync(SAVE_WAIT - 1);
    expect(sent).toEqual([place(0.1)]);
    await vi.advanceTimersByTimeAsync(1);
    expect(sent).toEqual([place(0.1), place(0.2)]);
    // Its echo may still come, and does not count any more.
    expect(homes.outdated(place(0.1))).toBe(true);
    answers[0].fail(); // nor does its end
    answers[1].ok();
    await vi.advanceTimersByTimeAsync(0);
    expect(sent.at(-1)).toEqual(place(0.3));
    answers[2].ok();
    await vi.advanceTimersByTimeAsync(0);
    expect(vi.getTimerCount()).toBe(0);
    expect(homes.outdated(place(0.2))).toBe(true);
    expect(homes.outdated(place(0.3))).toBe(false);
  } finally {
    error.mockRestore();
    vi.useRealTimers();
  }
});

test("a_home_names_the_monitor_it_is_on_and_nothing_for_the_primary_one", () => {
  const screen = { height: 1080, width: 1920, left: 0, top: 0, right: 1920, bottom: 1032 };
  expect(homeOn({ x: 960, y: 300 }, screen, "2", "1")).toEqual(place(0.5, "2"));
  expect(homeOn({ x: 960, y: 1032 }, screen, "1", "1")).toEqual(place(0.5, null));
  expect(homeOn({ x: 5000, y: 0 }, screen, "2", undefined)).toEqual(place(0.975, "2"));
  expect(homeOn({ x: 960, y: 0 }, screen, undefined, undefined)).toEqual(place(0.5, null));
});
