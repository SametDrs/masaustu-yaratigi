/** `x` is the horizontal middle, `y` the feet line, both in CSS pixels. */
export type Pose = { x: number; y: number; size: number; tilt: number };
export type Gait = "walk" | "float";
export type Stage = "calm" | "bubble" | "center" | "impatient" | "flushed" | "pause" | "sulk";
/** The way it paces: left or right. */
export type Side = -1 | 1;
/** Window size and the work area inside it, in CSS pixels. Without `width` the work area ends it. */
export type Screen = { height: number; width?: number; left: number; top: number; right: number; bottom: number };
/** Where the feet are. */
export type Spot = { x: number; y: number };
/** The same as a share of the work area, so it fits any resolution. */
export type Home = Spot;
/** Where on the width of the work area it may stroll, in percent. */
export type Range = { start: number; end: number };

export const SMALL = 96;
export const BIG = 256;
const MARGIN = 48;
const LEAN = 8;
const ARC = 0.6; // radians a floating mascot steers above the straight line
const PACE = 240; // how far it paces to each side of the centre
const PACE_SPEED = 300; // pixels per second
const HOP = 36; // two hops from the centre to either end
const STROLL_SLOWDOWN = 4;
const STROLL_SPEED = 120; // pixels per second, at most
const FLEE_SPEED = 500; // pixels per second
const FLEE_HOP = 24;
const FLEE_STRIDE = 90; // one hop
const CHUTE_FROM = 140; // pixels above the taskbar; from lower down it just drops
export const CHUTE_SPEED = 220; // pixels per second
export const SWAY = 16; // pixels to either side, under the chute
const SWAY_TIME = 2400; // milliseconds, there and back
const SWAY_LEAN = 7;
const GRAVITY = 3000; // pixels per second, each second
export const GROW = 600; // pixels per second, when it changes size without going anywhere

/** From the centre stage on it is big and away from home. */
export const away = (stage: Stage) => stage !== "calm" && stage !== "bubble";

export const between = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value));

/** The nearest spot where a creature of `size` is wholly inside the work area. */
export function clampSpot({ x, y }: Spot, size: number, screen: Screen): Spot {
  return {
    x: between(x, screen.left + size / 2, screen.right - size / 2),
    y: between(y, screen.top + size, screen.bottom),
  };
}

/** The home that a drop at `spot` makes: on the taskbar, right below. */
export function homeAt(spot: Spot, screen: Screen): Home {
  const { x } = clampSpot(spot, SMALL, screen);
  const width = screen.right - screen.left;
  // Short enough to come back from the settings file as the same number.
  return { x: width > 0 ? between(Math.round(((x - screen.left) / width) * 1e5) / 1e5, 0, 1) : 0, y: 1 };
}

/** Where that home is on this screen; `null` is the corner it starts in. Older versions have saved
 *  some that were up in the air. */
export function homeSpot(home: Home | null, screen: Screen): Spot {
  if (!home) return { x: screen.right - MARGIN - SMALL / 2, y: screen.bottom };
  return clampSpot({ x: screen.left + home.x * (screen.right - screen.left), y: screen.bottom }, SMALL, screen);
}

/** Where a stroll along the taskbar goes, for a `random` from 0 to 1: near its home, or anywhere
 *  inside the `range`. */
export function strollX(home: Home | null, screen: Screen, random: number, range: Range | null = null): number {
  const { x, y } = homeSpot(home, screen);
  if (range) {
    const at = (percent: number) =>
      clampSpot({ x: screen.left + (percent / 100) * (screen.right - screen.left), y }, SMALL, screen).x;
    return at(range.start) + random * (at(range.end) - at(range.start));
  }
  if (!home) return x - random * 360;
  return clampSpot({ x: x + (random * 2 - 1) * 180, y }, SMALL, screen).x;
}

/** Whether nothing of it shows. */
export const offScreen = ({ x, y, size }: Pose, screen: Screen) =>
  x + size / 2 <= 0 || x - size / 2 >= (screen.width ?? screen.right) || y <= 0 || y - size >= screen.height;

/** `anchor`: where it was dropped during this alert, instead of the centre. */
export function targetPose(
  stage: Stage,
  visible: boolean,
  screen: Screen,
  homeX?: number,
  home: Home | null = null,
  anchor?: Spot,
): Pose {
  const spot = homeSpot(home, screen);
  if (homeX !== undefined) spot.x = homeX;
  if (!visible) return { x: spot.x, y: screen.height + SMALL + 8, size: SMALL, tilt: 0 };
  if (away(stage)) {
    const centre = { x: (screen.left + screen.right) / 2, y: (screen.top + screen.bottom + BIG) / 2 };
    return { ...(anchor ? clampSpot(anchor, BIG, screen) : centre), size: BIG, tilt: 0 };
  }
  return { ...spot, size: SMALL, tilt: 0 };
}

/** One frame of a stroll: the same walk in slow motion, however far it goes. */
export function stroll(from: Pose, target: Pose, gait: Gait, dtMs: number): Pose {
  return step(from, target, gait, dtMs / STROLL_SLOWDOWN, STROLL_SPEED * STROLL_SLOWDOWN);
}

/** One frame toward `target`. Stateless, so the target may change at any moment. */
export function step(from: Pose, target: Pose, gait: Gait, dtMs: number, limit = Infinity): Pose {
  const dt = Math.min(dtMs, 50); // a stalled frame must not become a jump
  const dx = target.x - from.x;
  const dy = target.y - from.y;
  const distance = Math.hypot(dx, dy);
  // Fast while far, never crawling when near: a trip across the screen takes about 2 s.
  const move = (Math.min(limit, 1500, Math.max(300, distance * 1.2)) * dt) / 1000;

  let { x, y } = target;
  const grow = (GROW * dt) / 1000;
  let size = from.size + between(target.size - from.size, -grow, grow);
  let lean = target.tilt;
  if (distance > move) {
    const angle = Math.atan2(dy, dx) - (gait === "float" ? ARC * Math.sign(dx) : 0);
    x = from.x + Math.cos(angle) * move;
    y = from.y + Math.sin(angle) * move;
    const progress = 1 - Math.hypot(target.x - x, target.y - y) / distance;
    size = from.size + (target.size - from.size) * progress;
    lean += (LEAN * dx) / distance;
  }
  return { x, y, size, tilt: leanTo(from.tilt, lean, dt) };
}

/** Whether it is let go high enough for the parachute. */
export const opensChute = ({ y }: Pose, screen: Screen) => screen.bottom - y >= CHUTE_FROM;

/** One frame of the way down to `target`, right below, `age` milliseconds after it was let go. */
export function fall(from: Pose, target: Pose, age: number, chute: boolean, dtMs: number): Pose {
  const dt = Math.min(dtMs, 50);
  const speed = chute ? CHUTE_SPEED : Math.min(1500, (GRAVITY * age) / 1000);
  const y = Math.min(target.y, from.y + (speed * dt) / 1000);
  const grow = (GROW * dt) / 1000;
  const size = from.size + between(target.size - from.size, -grow, grow);
  // It starts to sway little by little, and hangs still when it lands.
  const calm = chute ? Math.min(1, age / 800, (target.y - y) / 100) : 0;
  const turn = (2 * Math.PI * age) / SWAY_TIME;
  return {
    x: target.x + calm * SWAY * Math.sin(turn),
    y,
    size,
    tilt: leanTo(from.tilt, target.tilt - calm * SWAY_LEAN * Math.cos(turn), dt),
  };
}

export function leanTo(from: number, lean: number, dt: number): number {
  const tilt = from + (lean - from) * Math.min(1, dt / 150);
  return Math.abs(lean - tilt) < 0.1 ? lean : tilt;
}

/** How far it can go to one side of `x`. Without room for a few steps it stays on the other. */
function reachOf(x: number, side: Side, screen: Screen): number {
  const room = side === 1 ? screen.right - BIG / 2 - x : x - screen.left - BIG / 2;
  return room < 60 ? 0 : Math.min(PACE, room);
}

/** One frame of angry pacing around the centre or `anchor`, starting there. The hop is part of the
 *  pose, so whatever follows the pose follows the hop, and `step` can take over in mid-air. */
export function pace(
  from: Pose,
  side: Side,
  screen: Screen,
  dtMs: number,
  anchor?: Spot,
): { pose: Pose; side: Side } {
  const dt = Math.min(dtMs, 50);
  const middle = targetPose("flushed", true, screen, undefined, null, anchor);
  const end = middle.x + side * reachOf(middle.x, side, screen);
  const move = (PACE_SPEED * dt) / 1000;
  const turn = Math.abs(end - from.x) <= move;
  const x = turn ? end : from.x + Math.sign(end - from.x) * move;
  const reach = reachOf(middle.x, x < middle.x ? -1 : 1, screen);
  const hops = reach < PACE / 2 ? 1 : 2;
  const height = Math.min(HOP, Math.max(0, middle.y - BIG - screen.top)); // not over the top edge
  const y = middle.y - (reach ? height * Math.abs(Math.sin((hops * Math.PI * (x - middle.x)) / reach)) : 0);
  const next: Side = side === 1 ? -1 : 1;
  return { pose: { x, y, size: BIG, tilt: leanTo(from.tilt, side * LEAN, dt) }, side: turn ? next : side };
}

/** One frame of running away along the taskbar, turning at the edges of the work area. From higher
 *  up it drops to the line first. */
export function flee(
  from: Pose,
  side: Side,
  screen: Screen,
  dtMs: number,
  start = screen.left, // where the hops count from
): { pose: Pose; side: Side } {
  const dt = Math.min(dtMs, 50);
  const move = (FLEE_SPEED * dt) / 1000;
  const grow = (GROW * dt) / 1000;
  const size = from.size + between(SMALL - from.size, -grow, grow);
  const low = screen.left + SMALL / 2;
  const high = screen.right - SMALL / 2;
  const x = between(from.x + side * move, low, high);
  const y = screen.bottom - FLEE_HOP * Math.abs(Math.sin((Math.PI * (x - start)) / FLEE_STRIDE));
  if (y - from.y > move) {
    return { pose: { x: from.x, y: from.y + move, size, tilt: leanTo(from.tilt, 0, dt) }, side };
  }
  const next: Side = x >= high ? -1 : x <= low ? 1 : side;
  return { pose: { x, y, size, tilt: leanTo(from.tilt, side * LEAN, dt) }, side: next };
}
