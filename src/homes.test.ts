import { expect, test, vi } from "vitest";
import { Homes, type Place } from "./homes";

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
