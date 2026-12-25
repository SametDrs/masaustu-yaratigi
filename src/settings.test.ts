import { expect, test } from "vitest";
import { apart } from "./settings";

test("sliders_stay_ten_points_apart", () => {
  expect(apart({ start: 20, end: 80 }, "start")).toEqual({ start: 20, end: 80 });
  expect(apart({ start: 80, end: 80 }, "start")).toEqual({ start: 70, end: 80 });
  expect(apart({ start: 20, end: 25 }, "end")).toEqual({ start: 20, end: 30 });
  expect(apart({ start: 100, end: 100 }, "start")).toEqual({ start: 90, end: 100 });
  expect(apart({ start: 0, end: 0 }, "end")).toEqual({ start: 0, end: 10 });
});
