import { describe, expect, test } from "vitest";
import { CAP, lag, more, row, shown, toward, Trail, UNLIMITED } from "./helpers";
import type { Pose, Screen } from "./motion";

const screen: Screen = { height: 1080, left: 0, top: 0, right: 1920, bottom: 1032 };
const at = (x: number, y = 1032): Pose => ({ x, y, size: 96, tilt: 0 });
const inside = ({ size, spots, label }: ReturnType<typeof row>) =>
  [...spots, ...(label ? [label] : [])].every((s) => s.x - size / 2 >= -0.001 && s.x + size / 2 <= 1920.001);

describe("how many", () => {
  test("up_to_the_limit_and_the_rest_in_a_number", () => {
    expect(shown(3, 4)).toEqual({ shown: 3, more: 0 });
    expect(shown(7, 4)).toEqual({ shown: 4, more: 3 });
    expect(shown(7, 0)).toEqual({ shown: 0, more: 0 });
    expect(shown(7, UNLIMITED)).toEqual({ shown: 7, more: 0 });
    expect(shown(CAP + 5, UNLIMITED)).toEqual({ shown: CAP, more: 5 });
    expect([more(0), more(3)]).toEqual(["", "+3"]);
  });
});

describe("row", () => {
  test("behind_the_way_it_walks_on_its_feet_line", () => {
    const { size, spots } = row(3, at(900), -1, screen, false);
    expect(size).toBe(40);
    expect(spots.map((s) => s.y)).toEqual([1032, 1032, 1032]);
    expect(spots[0].x - 20).toBeGreaterThanOrEqual(948);
    expect(spots[1].x - spots[0].x).toBe(44);
    expect(row(3, at(900), 1, screen, false).spots[0].x).toBeLessThan(900);
  });

  test("the_other_side_without_room", () => {
    const placed = row(4, at(1824), -1, screen, true);
    expect(placed.side).toBe(-1);
    expect(placed.size).toBe(40);
    expect(inside(placed)).toBe(true);
    expect(placed.label!.x).toBeLessThan(placed.spots[3].x);
  });

  test("shrinks_then_overlaps_to_stay_inside", () => {
    for (const n of [1, 8, 30, 60, CAP]) {
      for (const x of [48, 960, 1872]) {
        const placed = row(n, at(x), -1, screen, n === CAP);
        expect(placed.spots).toHaveLength(n);
        expect(placed.size).toBeGreaterThanOrEqual(14);
        expect(placed.size).toBeLessThanOrEqual(40);
        expect(inside(placed)).toBe(true);
      }
    }
    const crowd = row(CAP, at(960), -1, screen, false);
    expect(crowd.size).toBe(14);
    expect(Math.abs(crowd.spots[1].x - crowd.spots[0].x)).toBeLessThan(14);
  });
});

describe("huddled", () => {
  test("they_lean_into_each_other_on_the_same_side", () => {
    const apart = row(4, at(900), -1, screen, true);
    const close = row(4, at(900), -1, screen, true, true);
    expect([close.side, close.size]).toEqual([apart.side, apart.size]);
    expect(close.spots[0]).toEqual(apart.spots[0]);
    const step = close.spots[1].x - close.spots[0].x;
    expect(step).toBeGreaterThan(0);
    expect(step).toBeLessThan(close.size);
    expect(close.label!.x).toBeLessThan(apart.label!.x);
    expect(inside(close)).toBe(true);
  });

  test("a_crowd_already_closer_than_that_stays_as_it_is", () => {
    expect(row(CAP, at(960), -1, screen, false, true).spots).toEqual(row(CAP, at(960), -1, screen, false).spots);
    expect(row(1, at(900), -1, screen, false, true).spots).toEqual(row(1, at(900), -1, screen, false).spots);
  });
});

describe("train", () => {
  test("each_is_where_the_creature_was_a_little_earlier", () => {
    const trail = new Trail();
    trail.add(0, { x: 0, y: 0 });
    trail.add(100, { x: 10, y: 0 });
    trail.add(200, { x: 20, y: 0 });
    trail.add(300, { x: 20, y: 0 }); // standing
    expect(trail.at(150).x).toBe(10);
    expect(trail.at(-50).x).toBe(0);
    expect(trail.at(5000).x).toBe(20);
    expect(trail.moved).toBe(200);
  });

  test("a_long_train_does_not_lag_for_ever", () => {
    expect(lag(0, 2)).toBeLessThan(lag(1, 2));
    expect(lag(CAP - 1, CAP)).toBeLessThanOrEqual(900);
  });

  test("moves_without_jumping_and_arrives", () => {
    const to = { x: 500, y: 0 };
    let spot = { x: 0, y: 0 };
    expect(toward(spot, to, 16).x).toBeGreaterThan(0);
    expect(toward(spot, to, 16).x).toBeLessThan(100);
    for (let i = 0; i < 200; i++) spot = toward(spot, to, 16);
    expect(spot).toEqual(to);
  });
});
