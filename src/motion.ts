/** `x` is the horizontal middle, `y` the feet line, both in CSS pixels. */
export type Pose = { x: number; y: number; size: number; tilt: number };
export type Gait = "walk" | "float";
export type Stage = "calm" | "bubble" | "center" | "impatient" | "flushed" | "pause" | "sulk";
/** The way it paces: left or right. */
export type Side = -1 | 1;
/** Window height and the work area inside it, in CSS pixels. */
export type Screen = { height: number; left: number; top: number; right: number; bottom: number };

const SMALL = 96;
const BIG = 256;
const MARGIN = 48;
const LEAN = 8;
const ARC = 0.6; // radians a floating mascot steers above the straight line
const PACE = 240; // how far it paces to each side of the centre
const PACE_SPEED = 300; // pixels per second
const HOP = 36; // two hops from the centre to either end

export function targetPose(stage: Stage, visible: boolean, screen: Screen, homeX?: number): Pose {
  const x = homeX ?? screen.right - MARGIN - SMALL / 2;
  if (!visible) return { x, y: screen.height + SMALL + 8, size: SMALL, tilt: 0 };
  if (stage !== "calm" && stage !== "bubble") {
    return { x: (screen.left + screen.right) / 2, y: (screen.top + screen.bottom + BIG) / 2, size: BIG, tilt: 0 };
  }
  return { x, y: screen.bottom, size: SMALL, tilt: 0 };
}

/** One frame toward `target`. Stateless, so the target may change at any moment. */
export function step(from: Pose, target: Pose, gait: Gait, dtMs: number): Pose {
  const dt = Math.min(dtMs, 50); // a stalled frame must not become a jump
  const dx = target.x - from.x;
  const dy = target.y - from.y;
  const distance = Math.hypot(dx, dy);
  // Fast while far, never crawling when near: a trip across the screen takes about 2 s.
  const move = (Math.min(1500, Math.max(300, distance * 1.2)) * dt) / 1000;

  let { x, y, size } = target;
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

function leanTo(from: number, lean: number, dt: number): number {
  const tilt = from + (lean - from) * Math.min(1, dt / 150);
  return Math.abs(lean - tilt) < 0.1 ? lean : tilt;
}

/** One frame of angry pacing around the centre, starting there. The hop is part of the pose, so
 *  whatever follows the pose follows the hop, and `step` can take over in mid-air. */
export function pace(from: Pose, side: Side, screen: Screen, dtMs: number): { pose: Pose; side: Side } {
  const dt = Math.min(dtMs, 50);
  const middle = targetPose("flushed", true, screen);
  const reach = Math.max(1, Math.min(PACE, (screen.right - screen.left - BIG) / 2));
  const end = middle.x + side * reach;
  const move = (PACE_SPEED * dt) / 1000;
  const turn = Math.abs(end - from.x) <= move;
  const x = turn ? end : from.x + Math.sign(end - from.x) * move;
  const y = middle.y - HOP * Math.abs(Math.sin((2 * Math.PI * (x - middle.x)) / reach));
  const next: Side = side === 1 ? -1 : 1;
  return { pose: { x, y, size: BIG, tilt: leanTo(from.tilt, side * LEAN, dt) }, side: turn ? next : side };
}
