import {
  away, between, CHUTE_SPEED, GROW, leanTo, opensChute, type Pose, type Screen, SMALL, type Spot, type Stage,
} from "./motion";

/** A throw is the pace of the hand over this last bit of time. */
const WINDOW = 100; // milliseconds
const SHORTEST = 50; // milliseconds; a shorter span would make a jitter look fast
const TOP_SPEED = 3000; // pixels per second
/** Slower than this it is only put down. */
const THROW_SPEED = 600; // pixels per second
const GRAVITY = 1800; // pixels per second, each second; lighter than a plain drop
const CHUTE_AFTER = 300; // milliseconds in the air
const DRAG_TIME = 500; // milliseconds, the time constant of the sideways speed under the chute
const LEAN = 20; // degrees, at most
const LEAN_SPEED = 1500; // pixels per second, sideways, for the whole lean

/** Tells how fast the hand was when it let go. It knows nothing of the page. */
export class Throw {
  private samples: { spot: Spot; at: number }[] = [];

  press() {
    this.samples = [];
  }

  add(spot: Spot, now: number) {
    this.samples = this.samples.filter(({ at }) => now - at < WINDOW);
    this.samples.push({ spot, at: now });
  }

  /** The spots are measured from elsewhere now: `to` says where the old ones are. */
  rebase(to: (spot: Spot) => Spot) {
    this.samples = this.samples.map(({ spot, at }) => ({ spot: to(spot), at }));
  }

  /** The average over the last moment; nothing once the hand has stood still that long. */
  velocity(now: number): Spot {
    const recent = this.samples.filter(({ at }) => now - at < WINDOW);
    const first = recent[0];
    const last = recent[recent.length - 1];
    if (!first) return { x: 0, y: 0 };
    // Up to now, so a hand that has just stopped throws more weakly.
    const seconds = Math.max(SHORTEST, now - first.at) / 1000;
    const x = (last.spot.x - first.spot.x) / seconds;
    const y = (last.spot.y - first.spot.y) / seconds;
    const cap = Math.min(1, TOP_SPEED / Math.hypot(x, y));
    return { x: x * cap, y: y * cap };
  }
}

/** Whether letting go at this speed is a throw. */
export const thrown = ({ x, y }: Spot) => Math.hypot(x, y) >= THROW_SPEED;

/** `age` is in milliseconds since it was let go, `velocity` in CSS pixels per second. */
export type Flight = { velocity: Spot; age: number; chute: boolean };

/** The same throw on a monitor of another scale, as fast on the desktop as before. */
export function onward(flight: Flight, from: number, to: number): Flight {
  const { x, y } = flight.velocity;
  return { ...flight, velocity: { x: (x * from) / to, y: (y * from) / to } };
}

/** Whether a throw goes on under this view. An alert in the centre calls it there, unless it was
 *  thrown during that alert and so has its `anchored` place. */
export const fliesOn = (stage: Stage, visible: boolean, anchored: boolean) => visible && (anchored || !away(stage));

/** One frame of a throw. `open` tells which sides have a neighbouring screen: `out` names the one its
 *  middle has crossed into. */
export function fly(
  from: Pose,
  flight: Flight,
  screen: Screen,
  open: { left: boolean; right: boolean },
  dtMs: number,
): { pose: Pose; flight: Flight; landed: boolean; out?: "left" | "right" } {
  const dt = Math.min(dtMs, 50); // a stalled frame must not become a jump
  const seconds = dt / 1000;
  const age = flight.age + dt;
  const chute = flight.chute || (age >= CHUTE_AFTER && flight.velocity.y > 0 && opensChute(from, screen));
  let vx = chute ? flight.velocity.x * Math.exp(-dt / DRAG_TIME) : flight.velocity.x;
  let vy = chute ? CHUTE_SPEED : flight.velocity.y + GRAVITY * seconds;

  const grow = GROW * seconds;
  const size = from.size + between(SMALL - from.size, -grow, grow);
  let x = from.x + vx * seconds;
  let y = from.y + vy * seconds;

  let out: "left" | "right" | undefined;
  const low = screen.left + size / 2;
  const high = screen.right - size / 2;
  if (open.left && x < 0 && vx <= 0) out = "left";
  else if (open.right && x > (screen.width ?? screen.right) && vx >= 0) out = "right";
  else if ((!open.left && x < low) || (!open.right && x > high)) {
    const inward = x < low ? 1 : -1;
    x = x < low ? low : high;
    if (vx * inward < 0) vx = -vx / 2;
  }

  if (y < screen.top + size) {
    y = screen.top + size;
    vy = Math.max(0, vy);
  }
  const landed = !out && vy >= 0 && y >= screen.bottom;
  if (landed) y = screen.bottom;

  const lean = LEAN * between(vx / LEAN_SPEED, -1, 1);
  return {
    pose: { x, y, size, tilt: leanTo(from.tilt, lean, dt) },
    flight: { velocity: { x: vx, y: vy }, age, chute },
    landed,
    ...(out && { out }),
  };
}
