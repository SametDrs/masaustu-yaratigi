/** The little ones that stand for running subagents: how many, and where. It knows nothing of the
 *  page. */
import type { Pose, Screen, Side, Spot } from "./motion";

export const UNLIMITED = 255; // as the app sends it
export const CAP = 200; // elements, at most
const SIZE = 40;
const SMALLEST = 14;
const GAP = 8; // from the creature
const SPACE = 4; // between two
const HUDDLE = 0.6; // of its width from one to the next, when they huddle
export const LABEL = 36; // room for the `+N`
const LAG = 90; // milliseconds behind the one before
const LONGEST_LAG = 900;
const SPEED = 300; // pixels per second, at least

const between = (value: number, low: number, high: number) => Math.max(low, Math.min(high, value));

export function shown(count: number, limit: number): { shown: number; more: number } {
  const most = limit === UNLIMITED ? CAP : limit;
  const here = Math.min(count, most);
  return { shown: here, more: most ? count - here : 0 };
}

export const more = (count: number) => (count ? `+${count}` : "");

/** `x` of each is its middle, `y` its feet line. They stand behind a creature heading `heading`,
 *  or before it when only that side has room. A row too long for both shrinks, then overlaps.
 *  `huddled`, they lean into each other, on the same side. */
export function row(count: number, pose: Pose, heading: Side, screen: Screen, labelled: boolean, huddled = false) {
  const label = labelled ? LABEL : 0;
  const room = (side: Side) =>
    side === 1 ? screen.right - pose.x - pose.size / 2 : pose.x - pose.size / 2 - screen.left;
  const full = GAP + count * (SIZE + SPACE) - SPACE + label;
  const back: Side = heading === 1 ? -1 : 1;
  const side: Side = room(back) >= full || (room(heading) < full && room(back) >= room(heading)) ? back : heading;
  const free = room(side) - GAP - label;
  const size = between((free + SPACE) / Math.max(1, count) - SPACE, SMALLEST, SIZE);
  const widest = huddled ? size * HUDDLE : size + SPACE;
  const apart = count > 1 ? between((free - size) / (count - 1), 0, widest) : 0;
  const clamp = (x: number, width: number) => between(x, screen.left + width / 2, screen.right - width / 2);
  const y = between(pose.y, screen.top + size, screen.bottom);
  const spots: Spot[] = Array.from({ length: count }, (_, i) => ({
    x: clamp(pose.x + side * (pose.size / 2 + GAP + size / 2 + i * apart), size),
    y,
  }));
  const last = spots[count - 1];
  return {
    side,
    size,
    spots,
    label: labelled && last ? { x: clamp(last.x + (side * (size + LABEL)) / 2, LABEL), y } : undefined,
  };
}

/** How far behind the creature the one at `index` is. */
export const lag = (index: number, count: number) => (index + 1) * Math.min(LAG, LONGEST_LAG / count);

/** Where the creature has been lately. */
export class Trail {
  private path: { time: number; spot: Spot }[] = [];

  add(time: number, { x, y }: Spot) {
    const last = this.path[this.path.length - 1];
    if (last && last.spot.x === x && last.spot.y === y) return;
    this.path.push({ time, spot: { x, y } });
    while (this.path.length > 1 && this.path[1].time < time - 2 * LONGEST_LAG) this.path.shift();
  }

  /** When it last moved. */
  get moved(): number {
    return this.path[this.path.length - 1]?.time ?? 0;
  }

  at(time: number): Spot {
    let i = this.path.length - 1;
    while (i > 0 && this.path[i].time > time) i--;
    return this.path[i].spot;
  }

  clear() {
    this.path = [];
  }
}

/** One frame of a little one catching up. */
export function toward(from: Spot, to: Spot, dtMs: number): Spot {
  const distance = Math.hypot(to.x - from.x, to.y - from.y);
  const move = (Math.max(SPEED, distance * 5) * Math.min(dtMs, 50)) / 1000;
  if (distance <= move) return to;
  const share = move / distance;
  return { x: from.x + (to.x - from.x) * share, y: from.y + (to.y - from.y) * share };
}
