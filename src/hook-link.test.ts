import { expect, test } from "vitest";
import type { Health } from "./ayarlar-api";
import { HookLink, type Shown } from "./hook-link";

/** An app whose answers come when the test says so. */
function fake() {
  const asked: { what: string; answer: (value?: Health) => void; fail: (error: string) => void }[] = [];
  const ask = <T>(what: string) =>
    new Promise<T>((resolve, reject) => asked.push({ what, answer: resolve as never, fail: reject }));
  const shown: Shown[] = [];
  const link = new HookLink(
    { hookStatus: () => ask("status"), setHooks: (add) => ask(add ? "add" : "remove") },
    (next) => shown.push(next),
  );
  /** Waits for the next question, which has to be this one. */
  const next = async (what: string) => {
    await new Promise((resolve) => setTimeout(resolve));
    expect(asked.map((one) => one.what)).toEqual([what]);
    return asked.shift()!;
  };
  return { link, shown, next };
}
const health = (hooks: Health["hooks"], blocker: Health["blocker"] = null) => ({ hooks, blocker });

test("a_refresh_during_a_change_waits_for_it", async () => {
  const { link, shown, next } = fake();
  void link.refresh();
  (await next("status")).answer(health("missing"));
  void link.press();
  const done = link.refresh(); // the window got the focus
  const change = await next("add");
  expect(link.busy).toBe(true);
  expect(shown.length).toBe(1);
  change.answer();
  (await next("status")).answer(health("installed"));
  (await next("status")).answer(health("installed"));
  await done;
  expect(link.busy).toBe(false);
  expect(shown.map(({ text }) => text)).toEqual(["Kurulu değil", "Kurulu", "Kurulu"]);
});

test("a_change_during_a_refresh_comes_after_it", async () => {
  const { link, shown, next } = fake();
  void link.refresh();
  const done = link.press();
  (await next("status")).answer(health("missing"));
  (await next("add")).answer();
  (await next("status")).answer(health("installed"));
  await done;
  expect(shown.at(-1)).toEqual({ text: "Kurulu", error: false, action: "Kaldır", last: true });
});

test("a_failure_stays_beside_the_state_until_the_next_change", async () => {
  const { link, shown, next } = fake();
  const first = link.refresh();
  (await next("status")).answer(health("installed"));
  await first;
  void link.press();
  (await next("remove")).fail("Biri değiştirilmedi.");
  (await next("status")).answer(health("missing"));
  const failed = { text: "Kurulu değil. Biri değiştirilmedi.", error: true, action: "Kur", last: false };
  void link.refresh();
  (await next("status")).answer(health("missing"));
  void link.refresh();
  (await next("status")).fail("Okunamadı.");
  expect(link.busy).toBe(false);
  const done = link.press();
  (await next("add")).answer();
  (await next("status")).answer(health("installed"));
  await done;
  expect(shown.slice(1, 3)).toEqual([failed, failed]);
  expect(shown[3]).toEqual({ text: "Biri değiştirilmedi.", error: true, last: false });
  expect(shown[4].text).toBe("Kurulu");
});

test("only_a_certain_blocker_hides_the_last_event", async () => {
  const { link, shown, next } = fake();
  for (const blocker of ["disabled", "urls"] as const) {
    const done = link.refresh();
    (await next("status")).answer(health("installed", blocker));
    await done;
  }
  expect(shown.map(({ error, last }) => [error, last])).toEqual([[true, false], [true, true]]);
  expect(shown[1].text).toContain("engelliyor olabilir");
});
