import { expect, test } from "vitest";
import { latest } from "./latest";

/** Asks whose answers come when the test says so. */
function slow() {
  const asks: { resolve: (answer: string) => void; reject: (error: unknown) => void }[] = [];
  const used: string[] = [];
  const ask = latest(
    () => new Promise<string>((resolve, reject) => asks.push({ resolve, reject })),
    (answer) => used.push(answer),
  );
  return { ask, asks, used };
}

test("an_answer_that_comes_after_a_newer_one_is_dropped", async () => {
  const { ask, asks, used } = slow();
  const both = [ask(), ask()];
  asks[1].resolve("new");
  await both[1];
  asks[0].resolve("old");
  await both[0];
  expect(used).toEqual(["new"]);
});

test("answers_in_order_are_all_used", async () => {
  const { ask, asks, used } = slow();
  const both = [ask(), ask()];
  asks[0].resolve("old");
  await both[0];
  asks[1].resolve("new");
  await both[1];
  expect(used).toEqual(["old", "new"]);
});

test("a_failure_is_passed_on_and_drops_nothing", async () => {
  const { ask, asks, used } = slow();
  const both = [ask(), ask()];
  asks[1].reject("broken");
  await expect(both[1]).rejects.toBe("broken");
  asks[0].resolve("old");
  await both[0];
  expect(used).toEqual(["old"]);
});
