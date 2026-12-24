import { describe, expect, test } from "vitest";
import { step, targetPose, type Pose, type Screen } from "./motion";

const screen: Screen = { height: 1080, left: 0, top: 0, right: 1920, bottom: 1032 };
const home = targetPose("calm", true, screen);
const center = targetPose("center", true, screen);
const hidden = targetPose("calm", false, screen);

const same = (a: Pose, b: Pose) => a.x === b.x && a.y === b.y && a.size === b.size && a.tilt === b.tilt;

/** Poses at 16 ms steps, from `from` until it rests on `target`. */
function walk(from: Pose, target: Pose, gait: "walk" | "float" = "walk"): Pose[] {
  const path = [from];
  while (!same(path[path.length - 1], target) && path.length < 1000) {
    path.push(step(path[path.length - 1], target, gait, 16));
  }
  return path;
}

function expectNoJump(path: Pose[]) {
  path.slice(1).forEach((p, i) => {
    expect(Math.hypot(p.x - path[i].x, p.y - path[i].y)).toBeLessThanOrEqual(30);
    expect(Math.abs(p.size - path[i].size)).toBeLessThanOrEqual(30);
  });
}

describe("motion", () => {
  test("reaches_center_without_jump", () => {
    for (const gait of ["walk", "float"] as const) {
      const path = walk(home, center, gait);
      expectNoJump(path);
      expect(path.at(-1)).toEqual(center);
      expect(path.at(-1)!.size).toBe(256);
      expect(path.length * 16).toBeGreaterThan(1500);
      expect(path.length * 16).toBeLessThan(3000);
    }
  });

  test("turns_back_midway", () => {
    const out = walk(home, center).slice(0, 60);
    const back = walk(out.at(-1)!, home);
    expectNoJump([...out, ...back.slice(1)]);
    expect(back.at(-1)).toEqual(home);
  });

  test("returns_to_96", () => {
    const path = walk(center, home);
    expectNoJump(path);
    expect(path.at(-1)!.size).toBe(96);
  });

  test("float_path_is_curved", () => {
    const off = (p: Pose) =>
      Math.abs((center.x - home.x) * (p.y - home.y) - (center.y - home.y) * (p.x - home.x)) /
      Math.hypot(center.x - home.x, center.y - home.y);
    expect(Math.max(...walk(home, center, "float").map(off))).toBeGreaterThan(50);
    expect(Math.max(...walk(home, center, "walk").map(off))).toBeLessThan(1);
  });

  test("tilts_toward_direction", () => {
    expect(walk(home, center)[20].tilt).toBeLessThan(0);
    expect(walk(center, home)[20].tilt).toBeGreaterThan(0);
    expect(walk(home, center).at(-1)!.tilt).toBe(0);
  });

  test("hides_below_bottom_edge", () => {
    expect(hidden.y - hidden.size).toBeGreaterThanOrEqual(screen.height);
    expect(walk(home, hidden).at(-1)).toEqual(hidden);
  });

  test("enters_from_bottom_edge", () => {
    const path = walk(hidden, home);
    expectNoJump(path);
    expect(path[1].y).toBeLessThan(hidden.y);
    expect(path.at(-1)).toEqual(home);
  });
});
