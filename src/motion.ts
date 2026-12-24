/** `x` is the horizontal middle, `y` the feet line, both in CSS pixels. */
export type Pose = { x: number; y: number; size: number; tilt: number };
export type Gait = "walk" | "float";
export type Stage = "calm" | "bubble" | "center" | "pause";
/** Window height and the work area inside it, in CSS pixels. */
export type Screen = { height: number; left: number; top: number; right: number; bottom: number };

const SMALL = 96;
const BIG = 256;
const MARGIN = 48;
const LEAN = 8;
const ARC = 0.6; // radians a floating mascot steers above the straight line

export function targetPose(stage: Stage, visible: boolean, screen: Screen, homeX?: number): Pose {
  const x = homeX ?? screen.right - MARGIN - SMALL / 2;
  if (!visible) return { x, y: screen.height + SMALL + 8, size: SMALL, tilt: 0 };
  if (stage === "center" || stage === "pause") {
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
  let tilt = from.tilt + (lean - from.tilt) * Math.min(1, dt / 150);
  if (Math.abs(lean - tilt) < 0.1) tilt = lean;
  return { x, y, size, tilt };
}
