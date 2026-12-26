import { expect, test } from "vitest";
import { fliesOn, type Flight, fly, onward, Throw, thrown } from "./flight";
import { type Pose, type Screen, SMALL, type Spot } from "./motion";

const screen: Screen = { height: 1080, width: 1920, left: 40, top: 20, right: 1880, bottom: 1040 };
const closed = { left: false, right: false };
const pose = (x: number, y: number, size = SMALL): Pose => ({ x, y, size, tilt: 0 });
const flight = (x = 0, y = 0, age = 0, chute = false): Flight => ({ velocity: { x, y }, age, chute });

/** Every frame until it lands. */
function whole(from: Pose, velocity: Spot) {
  let state = { pose: from, flight: flight(velocity.x, velocity.y) };
  const frames = [];
  for (let i = 0; i < 2000; i++) {
    const next = fly(state.pose, state.flight, screen, closed, 16);
    frames.push(next);
    if (next.landed) return frames;
    state = next;
  }
  throw new Error("never landed");
}

test("throw_speed_is_the_average_of_the_last_100_ms", () => {
  const hand = new Throw();
  hand.press();
  hand.add({ x: 0, y: 500 }, 0);
  for (let t = 200; t <= 280; t += 20) hand.add({ x: t, y: 500 - 2 * t }, t);
  const { x, y } = hand.velocity(280);
  expect(x).toBeCloseTo(1000);
  expect(y).toBeCloseTo(-2000);
});

test("a_hand_that_stopped_100_ms_ago_throws_nothing", () => {
  const hand = new Throw();
  hand.press();
  hand.add({ x: 0, y: 0 }, 0);
  hand.add({ x: 100, y: 50 }, 20);
  expect(hand.velocity(120)).toEqual({ x: 0, y: 0 });
});

test("a_new_press_forgets_the_last_throw", () => {
  const hand = new Throw();
  hand.add({ x: 0, y: 0 }, 0);
  hand.add({ x: 100, y: 0 }, 20);
  hand.press();
  expect(hand.velocity(20)).toEqual({ x: 0, y: 0 });
});

test("a_jitter_after_holding_still_is_no_throw", () => {
  const hand = new Throw();
  hand.press();
  hand.add({ x: 0, y: 0 }, 0);
  hand.add({ x: 3, y: 0 }, 500);
  hand.add({ x: 9, y: 0 }, 508);
  expect(thrown(hand.velocity(510))).toBe(false);
});

test("throw_speed_is_capped_at_3000_and_keeps_its_direction", () => {
  const hand = new Throw();
  hand.add({ x: 0, y: 0 }, 0);
  hand.add({ x: 300, y: -400 }, 20);
  const { x, y } = hand.velocity(20);
  expect(x).toBeCloseTo(1800);
  expect(y).toBeCloseTo(-2400);
});

test("a_window_that_moves_under_the_hand_does_not_change_its_speed", () => {
  const hand = new Throw();
  for (let t = 0; t <= 40; t += 20) hand.add({ x: 1900 + t, y: 500 }, t);
  // From now on seen from a monitor of scale 2, to the right of one of scale 1.
  hand.rebase(({ x, y }) => ({ x: (x - 1920) / 2, y: y / 2 }));
  hand.add({ x: 20, y: 250 }, 60);
  hand.add({ x: 30, y: 250 }, 80);
  const { x, y } = hand.velocity(80);
  expect(x).toBeCloseTo(500);
  expect(y).toBeCloseTo(0);
});

test("a_throw_goes_on_as_fast_at_another_scale", () => {
  const from = { velocity: { x: 1500, y: -600 }, age: 400, chute: true };
  expect(onward(from, 1, 1.5)).toEqual({ velocity: { x: 1000, y: -400 }, age: 400, chute: true });
  expect(onward(from, 1.5, 1)).toEqual({ velocity: { x: 2250, y: -900 }, age: 400, chute: true });
});

test("only_600_or_faster_is_a_throw", () => {
  expect(thrown({ x: 0, y: 0 })).toBe(false);
  expect(thrown({ x: 599, y: 0 })).toBe(false);
  expect(thrown({ x: -360, y: -480 })).toBe(true);
});

test("an_upward_throw_rises_first_and_opens_no_chute_before_the_top", () => {
  const frames = whole(pose(500, 800), { x: 100, y: -900 });
  expect(frames[0].pose.y).toBeLessThan(800);
  const opened = frames.findIndex((f) => f.flight.chute);
  expect(opened).toBeGreaterThan(0);
  expect(frames[opened - 1].flight.velocity.y).toBeGreaterThan(0);
});

test("a_low_throw_never_opens_the_chute_and_lands_on_the_bottom", () => {
  const frames = whole(pose(500, 1020), { x: 700, y: -200 });
  expect(frames.some((f) => f.flight.chute)).toBe(false);
  expect(frames.at(-1)!.pose.y).toBe(screen.bottom);
});

test("a_high_one_opens_the_chute_only_after_300_ms_of_age_while_descending", () => {
  const early = fly(pose(500, 300), flight(800, 100, 200), screen, closed, 16);
  expect(early.flight.chute).toBe(false);
  const rising = fly(pose(500, 300), flight(800, -600, 400), screen, closed, 16);
  expect(rising.flight.chute).toBe(false);
  const open = fly(pose(500, 300), flight(800, 100, 290), screen, closed, 16);
  expect(open.flight.chute).toBe(true);
  expect(open.flight.velocity.y).toBe(220);
});

test("too_low_for_the_chute_it_stays_closed_however_old", () => {
  const next = fly(pose(500, 950), flight(0, 100, 400), screen, closed, 16);
  expect(next.flight.chute).toBe(false);
});

test("under_the_chute_the_sideways_speed_fades", () => {
  let state = { pose: pose(500, 100), flight: flight(800, 220, 400, true) };
  for (let i = 0; i < 10; i++) state = fly(state.pose, state.flight, screen, closed, 50);
  expect(state.flight.velocity.x).toBeCloseTo(800 / Math.E);
  expect(state.flight.velocity.y).toBe(220);
});

test("it_falls_and_leans_with_its_speed_no_more_than_20_degrees", () => {
  const next = fly(pose(500, 300), flight(3000, 0), screen, closed, 50);
  expect(next.flight).toEqual({ velocity: { x: 3000, y: 90 }, age: 50, chute: false });
  let state = { pose: pose(100, 300), flight: flight(3000, -900) };
  for (let i = 0; i < 10; i++) state = fly(state.pose, state.flight, screen, closed, 50);
  expect(state.pose.tilt).toBeGreaterThan(19);
  expect(state.pose.tilt).toBeLessThanOrEqual(20);
});

test("it_bounces_off_the_work_area_where_there_is_no_neighbour", () => {
  const right = fly(pose(1820, 300), flight(1000, 0), screen, closed, 50);
  expect(right.pose.x).toBe(screen.right - SMALL / 2);
  expect(right.flight.velocity.x).toBe(-500);
  expect(right.out).toBeUndefined();
  const left = fly(pose(100, 300), flight(-1000, 0), screen, closed, 50);
  expect(left.pose.x).toBe(screen.left + SMALL / 2);
  expect(left.flight.velocity.x).toBe(500);
});

test("toward_a_neighbour_it_is_out_once_its_middle_passes_the_window_edge", () => {
  const open = { left: true, right: true };
  const near = fly(pose(1860, 300), flight(1000, 0), screen, open, 50);
  expect(near.out).toBeUndefined();
  expect(near.pose.x).toBe(1910);
  const right = fly(near.pose, near.flight, screen, open, 50);
  expect(right.out).toBe("right");
  expect(right.pose.x).toBe(1960);
  expect(right.flight.velocity.x).toBe(1000);
  expect(fly(pose(30, 300), flight(-1000, 0), screen, open, 50).out).toBe("left");
  const noWidth = { ...screen, width: undefined };
  expect(fly(pose(1870, 300), flight(1000, 0), noWidth, open, 16).out).toBe("right");
});

/** Sideways and down under the chute, `open` as long as it is higher than `until`. */
function sink(from: Pose, vx: number, until = Infinity, dt = 16) {
  let state = { pose: from, flight: flight(vx, 220, 400, true) };
  const frames = [from];
  for (let i = 0; i < 2000; i++) {
    const open = state.pose.y < until;
    const next = fly(state.pose, state.flight, screen, { left: open, right: open }, dt);
    frames.push(next.pose);
    if (next.landed || next.out) return { frames, out: next.out, leap: leapOf(frames) };
    state = next;
  }
  throw new Error("never landed");
}
const leapOf = (frames: Pose[]) => Math.max(...frames.slice(1).map((pose, i) => Math.abs(pose.x - frames[i].x)));

test("sinking_past_the_work_area_it_eases_back_inside_before_it_lands", () => {
  for (const [from, vx, edge] of [
    [pose(1870, 800), 0, 1832], [pose(1800, 800), 150, 1832], [pose(1915, 890), 0, 1832],
    [pose(45, 800), -30, 88], [pose(100, 700), -160, 88],
  ] as const) {
    const { frames, out, leap } = sink(from, vx);
    expect(out).toBeUndefined();
    expect(frames.at(-1)!.x).toBeCloseTo(edge);
    expect(leap).toBeLessThan(5);
  }
});

test("below_a_shorter_neighbour_it_eases_back_too", () => {
  for (const [from, vx] of [[pose(1880, 600), 0], [pose(1880, 600), 60], [pose(1840, 680), 300]] as const) {
    const { frames, out, leap } = sink(from, vx, 700);
    expect(out).toBeUndefined();
    expect(frames.at(-1)!.x).toBeLessThanOrEqual(1832.001);
    expect(leap).toBeLessThan(5);
  }
});

test("where_the_neighbour_ends_it_bounces_and_goes_no_further_out", () => {
  for (const chute of [true, false]) {
    const next = fly(pose(1900, 300), flight(1500, 220, 400, chute), screen, closed, 16);
    expect(next.out).toBeUndefined();
    expect(next.flight.velocity.x).toBeLessThan(-600);
    expect(next.pose.x).toBeLessThanOrEqual(1900);
    expect(next.pose.x).toBeGreaterThan(1890); // no leap either
  }
});

test("one_fast_enough_still_crosses_under_the_chute", () => {
  for (const dt of [8, 16, 50]) {
    expect(sink(pose(1600, 800), 1000, Infinity, dt).out).toBe("right");
    expect(sink(pose(300, 960), -2000, Infinity, dt).out).toBe("left");
  }
  // Without the chute nothing holds it back.
  expect(fly(pose(1860, 1000), flight(100, 0), screen, { left: true, right: true }, 16).pose.x).toBeCloseTo(1861.6);
});

test("its_head_stays_inside_the_top", () => {
  const next = fly(pose(500, 130), flight(0, -3000), screen, closed, 50);
  expect(next.pose.y).toBe(screen.top + next.pose.size);
  expect(next.flight.velocity.y).toBe(0);
});

test("a_big_one_shrinks_while_flying", () => {
  const next = fly(pose(500, 600, 256), flight(), screen, closed, 50);
  expect(next.pose.size).toBe(226);
  expect(whole(pose(500, 400, 256), { x: 0, y: 0 }).at(-1)!.pose.size).toBe(SMALL);
});

test("a_stalled_frame_does_not_jump", () => {
  const stalled = fly(pose(500, 300), flight(1000, 0), screen, closed, 5000);
  expect(stalled).toEqual(fly(pose(500, 300), flight(1000, 0), screen, closed, 50));
  expect(stalled.pose.x).toBe(550);
});

test("a_throw_goes_on_until_it_hides_or_an_alert_takes_it_to_the_centre", () => {
  for (const stage of ["calm", "bubble"] as const) {
    expect(fliesOn(stage, true, false)).toBe(true);
    expect(fliesOn(stage, false, false)).toBe(false);
  }
  for (const stage of ["center", "impatient", "flushed", "pause", "sulk"] as const) {
    expect(fliesOn(stage, true, false)).toBe(false);
    expect(fliesOn(stage, true, true)).toBe(true); // thrown during that alert
    expect(fliesOn(stage, false, true)).toBe(false);
  }
});
