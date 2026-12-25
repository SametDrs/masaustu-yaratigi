import { expect, test } from "vitest";
import { lastEvent } from "./last-event";

test("last_event_is_told_in_the_largest_whole_unit", () => {
  const cases: [number | null, string][] = [
    [null, "Bu açılışta olay gelmedi"],
    [0, "Son olay az önce"],
    [9, "Son olay az önce"],
    [10, "Son olay 10 sn önce"],
    [59, "Son olay 59 sn önce"],
    [60, "Son olay 1 dk önce"],
    [3599, "Son olay 59 dk önce"],
    [3600, "Son olay 1 sa önce"],
    [180_000, "Son olay 50 sa önce"],
  ];
  for (const [seconds, text] of cases) expect(lastEvent(seconds)).toBe(text);
});
