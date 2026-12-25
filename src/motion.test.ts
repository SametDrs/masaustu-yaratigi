import { describe, expect, test } from "vitest";
import {
  clampSpot, fall, flee, homeAt, homeSpot, offScreen, opensChute, pace, step, stroll, strollX, targetPose,
  type Home, type Pose, type Screen, type Side, type Spot,
} from "./motion";

const screen: Screen = { height: 1080, left: 0, top: 0, right: 1920, bottom: 1032 };
const home = targetPose("calm", true, screen);
const center = targetPose("center", true, screen);
const hidden = targetPose("calm", false, screen);

const same = (a: Pose, b: Pose) => a.x === b.x && a.y === b.y && a.size === b.size && a.tilt === b.tilt;

test("off_the_screen_past_every_edge_and_not_while_a_part_shows", () => {
  for (const spot of [{ x: 0.5, y: 1 }, { x: 0.5, y: 0 }, { x: 0, y: 0.5 }, { x: 1, y: 0.5 }]) {
    expect(offScreen(targetPose("calm", false, screen, undefined, spot), screen)).toBe(true);
  }
  expect([home, center].some((pose) => offScreen(pose, screen))).toBe(false);
  expect(offScreen({ ...home, y: screen.height + 40 }, screen)).toBe(false); // its head peeks
});

/** Poses at 16 ms steps, from `from` until it rests on `target`. */
function walk(from: Pose, target: Pose, gait: "walk" | "float" = "walk"): Pose[] {
  const path = [from];
  while (!same(path[path.length - 1], target) && path.length < 1000) {
    path.push(step(path[path.length - 1], target, gait, 16));
  }
  return path;
}

/** Paces from the centre for `frames` steps of 16 ms. */
function pacing(frames: number, on: Screen = screen): Pose[] {
  const path = [targetPose("flushed", true, on)];
  let side: Side = -1;
  while (path.length <= frames) {
    const next = pace(path[path.length - 1], side, on, 16);
    path.push(next.pose);
    side = next.side;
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

  test("every_late_stage_is_at_the_centre", () => {
    for (const stage of ["impatient", "flushed", "pause", "sulk"] as const) {
      expect(targetPose(stage, true, screen)).toEqual(center);
    }
    expect(targetPose("bubble", true, screen)).toEqual(home);
  });
});

describe("pacing", () => {
  test("goes_left_then_right_again_and_again", () => {
    const xs = pacing(625).map((p) => p.x); // the 10 s between flushed and pause
    expect(xs[1]).toBeLessThan(center.x);
    expect(Math.min(...xs)).toBe(center.x - 240);
    expect(Math.max(...xs)).toBe(center.x + 240);
    const turns = xs.filter((x) => Math.abs(x - center.x) === 240);
    expect(turns.length).toBeGreaterThanOrEqual(4);
    turns.slice(1).forEach((x, i) => expect(x - center.x).toBe(center.x - turns[i]));
  });

  test("hops_without_jumps_and_stays_big", () => {
    const path = pacing(625);
    expectNoJump(path);
    expect(path.every((p) => p.size === 256 && p.y <= center.y && p.y >= center.y - 36)).toBe(true);
    const tops = path.filter((p, i) => i > 0 && i < 625 && p.y < path[i - 1].y && p.y <= path[i + 1].y);
    expect(tops.length).toBeGreaterThan(15);
    expect(Math.min(...path.map((p) => p.y))).toBeLessThan(center.y - 34);
  });

  test("leans_the_way_it_goes", () => {
    const path = pacing(625);
    expect(path[40].tilt).toBe(-8);
    expect(path.some((p) => p.tilt === 8)).toBe(true);
  });

  test("goes_home_or_to_the_centre_from_mid_hop", () => {
    const out = pacing(12);
    expect(out.at(-1)!.y).toBeLessThan(center.y);
    for (const target of [home, center]) {
      for (const gait of ["walk", "float"] as const) {
        const back = walk(out.at(-1)!, target, gait);
        expectNoJump(back);
        expect(back.at(-1)).toEqual(target);
      }
    }
  });

  test("stays_on_a_narrow_screen", () => {
    const narrow: Screen = { height: 480, left: 0, top: 0, right: 400, bottom: 440 };
    for (const { x } of pacing(300, narrow)) {
      expect(x - 128).toBeGreaterThanOrEqual(0);
      expect(x + 128).toBeLessThanOrEqual(400);
    }
  });

  test("stalled_frame_is_not_a_jump", () => {
    expect(center.x - pace(center, -1, screen, 5000).pose.x).toBeLessThanOrEqual(15);
  });
});

describe("flight", () => {
  const start = { x: 1000, y: 1032, size: 96, tilt: 0 };
  const run = (from: Pose, side: Side, frames: number) => {
    const path = [from];
    for (let i = 0; i < frames; i++) {
      const next = flee(path[path.length - 1], side, screen, 16);
      path.push(next.pose);
      side = next.side;
    }
    return { path, side };
  };

  test("runs_with_hops_across_the_whole_width_and_turns_at_the_edges", () => {
    const { path } = run(start, 1, 600);
    expectNoJump(path);
    const xs = path.map((p) => p.x);
    expect([Math.min(...xs), Math.max(...xs)]).toEqual([48, 1872]);
    expect(path.every((p) => p.y <= 1032 && p.y >= 1000)).toBe(true);
    expect(path.some((p) => p.y < 1020)).toBe(true);
    expect(Math.abs(path[2].x - path[1].x)).toBeCloseTo(8); // 500 px/s
  });

  test("its_first_step_does_not_jump_wherever_it_starts", () => {
    for (let x = 900; x < 990; x += 5) {
      const { pose } = flee({ ...start, x }, 1, screen, 16, x);
      expect(Math.abs(pose.y - start.y)).toBeLessThan(8);
    }
  });

  test("from_the_air_it_drops_to_the_taskbar_first", () => {
    const { path } = run({ ...start, y: 400 }, -1, 120);
    expectNoJump(path);
    expect(path[1]).toMatchObject({ x: 1000, y: 408 });
    expect(path.at(-1)!.y).toBeGreaterThanOrEqual(1000);
    expect(path.at(-1)!.x).toBeLessThan(1000);
  });
});

describe("home", () => {
  const wide: Screen = { height: 1080, width: 1920, left: 60, top: 40, right: 1920, bottom: 1032 };
  const high: Home = homeAt({ x: 500, y: 400 }, wide);

  test("drop_is_kept_as_a_share_of_the_work_area", () => {
    expect(homeAt({ x: 990, y: 536 }, wide)).toEqual({ x: 0.5, y: 1 });
    expect(homeSpot(high, wide).x).toBeCloseTo(500, 1);
    // Half the resolution, half the way.
    const half: Screen = { height: 540, left: 0, top: 0, right: 960, bottom: 516 };
    expect(homeSpot({ x: 0.5, y: 1 }, half)).toEqual({ x: 480, y: 516 });
  });

  test("whole_creature_stays_visible", () => {
    const drops: [Spot, Spot][] = [
      [{ x: -500, y: -500 }, { x: 108, y: 136 }],
      [{ x: 9000, y: 9000 }, { x: 1872, y: 1032 }],
    ];
    for (const [drop, spot] of drops) {
      expect(clampSpot(drop, 96, wide)).toEqual(spot);
      expect(homeSpot(homeAt(drop, wide), wide).x).toBeCloseTo(spot.x, 1);
    }
    // A share that fits one screen may not fit a smaller one.
    const tiny: Screen = { height: 300, left: 0, top: 0, right: 300, bottom: 260 };
    expect(homeSpot({ x: 0, y: 0 }, tiny)).toEqual({ x: 48, y: 260 });
  });

  test("it_lives_on_the_taskbar_wherever_it_was_dropped", () => {
    for (const y of [0, 400, 1010, 1032]) expect(homeSpot(homeAt({ x: 500, y }, wide), wide).y).toBe(1032);
    // As older versions have saved it.
    expect(homeSpot({ x: 0.5, y: 0.25 }, wide)).toEqual({ x: 990, y: 1032 });
  });

  test("without_a_home_nothing_changes", () => {
    expect(homeSpot(null, screen)).toEqual({ x: home.x, y: home.y });
    expect([strollX(null, screen, 0), strollX(null, screen, 1)]).toEqual([1824, 1464]);
  });

  test("strolls_to_both_sides_of_its_home", () => {
    const { x } = homeSpot(high, wide);
    expect(strollX(high, wide, 0)).toBeCloseTo(x - 180);
    expect(strollX(high, wide, 1)).toBeCloseTo(x + 180);
    const edge = homeAt({ x: 1872, y: 1032 }, wide);
    expect(strollX(edge, wide, 1)).toBeLessThanOrEqual(1872);
  });

  test("with_a_range_it_strolls_anywhere_inside_it", () => {
    const range = { start: 25, end: 50 };
    for (const home of [null, homeAt({ x: 1800, y: 1032 }, wide)]) {
      expect([0, 0.5, 1].map((r) => strollX(home, wide, r, range))).toEqual([525, 757.5, 990]);
    }
    // The whole width reaches both ends, with the creature still on screen.
    const all = { start: 0, end: 100 };
    expect([strollX(null, wide, 0, all), strollX(null, wide, 1, all)]).toEqual([108, 1872]);
  });

  test("a_long_stroll_is_a_slow_walk", () => {
    const from = { x: 100, y: 1032, size: 96, tilt: 0 };
    for (const gait of ["walk", "float"] as const) {
      const next = stroll(from, { ...from, x: 1800 }, gait, 100);
      expect(Math.hypot(next.x - from.x, next.y - from.y)).toBeCloseTo(12);
    }
    // A short one is as before.
    const near = { ...from, x: 160 };
    expect(stroll(from, near, "walk", 16)).toEqual(step(from, near, "walk", 4));
  });

  test("alert_starts_at_the_home_and_returns_to_it", () => {
    const start = targetPose("bubble", true, wide, undefined, high);
    expect(start).toEqual({ ...homeSpot(high, wide), size: 96, tilt: 0 });
    const middle = targetPose("center", true, wide, undefined, high);
    expect(middle).toEqual(targetPose("center", true, wide));
    for (const gait of ["walk", "float"] as const) {
      const path = [...walk(start, middle, gait), ...walk(middle, start, gait)];
      expectNoJump(path);
      expect(path.at(-1)).toEqual(start);
    }
  });

  test("hides_below_its_home", () => {
    const out = targetPose("calm", false, wide, undefined, high);
    expect(out).toMatchObject({ x: homeSpot(high, wide).x, y: 1080 + 104 });
  });

  test("alert_goes_on_where_it_was_dropped", () => {
    const drop = { x: 500, y: 700 };
    for (const stage of ["center", "impatient", "flushed", "pause", "sulk"] as const) {
      expect(targetPose(stage, true, wide, undefined, high, drop)).toEqual({ ...drop, size: 256, tilt: 0 });
    }
    // It grows there without a jump, and is whole.
    const path = walk({ ...drop, size: 96, tilt: 0 }, targetPose("center", true, wide, undefined, high, drop));
    expectNoJump(path);
    expect(path.at(-1)!.size).toBe(256);
    expect(targetPose("center", true, wide, undefined, high, { x: 0, y: 0 })).toMatchObject({ x: 188, y: 296 });
  });

  test("paces_around_the_drop_without_leaving_the_screen", () => {
    for (const drop of [{ x: 960, y: 700 }, { x: 188, y: 296 }, { x: 260, y: 700 }, { x: 1792, y: 1032 }]) {
      const path = [targetPose("flushed", true, wide, undefined, null, drop)];
      let side: Side = -1;
      for (let i = 0; i < 400; i++) {
        const next = pace(path[path.length - 1], side, wide, 16, drop);
        path.push(next.pose);
        side = next.side;
      }
      expectNoJump(path);
      const xs = path.map((p) => p.x);
      expect(Math.min(...xs)).toBeGreaterThanOrEqual(188);
      expect(Math.max(...xs)).toBeLessThanOrEqual(1792);
      expect(Math.max(...xs) - Math.min(...xs)).toBeGreaterThan(200);
      expect(path.every((p) => p.y <= drop.y && p.y - 256 >= wide.top)).toBe(true);
    }
  });
});

describe("fall", () => {
  const drop = (y: number, size = 96): Pose => ({ x: 700, y, size, tilt: 0 });
  const down = (from: Pose, target: Pose, chute = opensChute(from, screen)) => {
    const path = [from];
    for (let age = 16; path.length < 1000 && !same(path[path.length - 1], target); age += 16) {
      path.push(fall(path[path.length - 1], target, age, chute, 16));
    }
    return path;
  };
  const land = { x: 700, y: 1032, size: 96, tilt: 0 };

  test("opens_the_chute_only_when_dropped_from_high_enough", () => {
    expect([100, 800, 892, 893, 1000, 1032].map((y) => opensChute(drop(y), screen)))
      .toEqual([true, true, true, false, false, false]);
  });

  test("glides_down_swaying_and_lands_right_below", () => {
    const path = down(drop(300), land);
    expectNoJump(path);
    expect(path.at(-1)).toEqual(land);
    path.slice(1).forEach((p, i) => expect(p.y).toBeGreaterThanOrEqual(path[i].y));
    const xs = path.map((p) => p.x - 700);
    expect(Math.max(...xs)).toBeGreaterThan(5);
    expect(Math.min(...xs)).toBeLessThan(-5);
    expect(Math.max(...xs.map(Math.abs))).toBeLessThanOrEqual(20);
    expect(Math.max(...path.map((p) => Math.abs(p.tilt)))).toBeGreaterThan(3);
    expect(path.length * 16).toBeGreaterThan(2500);
    expect(path.length * 16).toBeLessThan(4500);
  });

  test("from_low_it_drops_straight_and_quickly", () => {
    const path = down(drop(920), land);
    expectNoJump(path);
    expect(path.at(-1)).toEqual(land);
    expect(path.every((p) => p.x === 700)).toBe(true);
    expect(path.length * 16).toBeLessThan(600);
  });

  test("shrinks_on_the_way_when_the_alert_was_seen", () => {
    const path = down(drop(500, 256), land);
    expectNoJump(path);
    expect(path.at(-1)).toEqual(land);
  });

  test("a_stalled_frame_is_no_jump", () => {
    expect(fall(drop(300), land, 5000, true, 5000).y).toBeLessThan(320);
  });
});
