/** What is around the creature: its monitor and whether it may be heard. It knows nothing of the
 *  page. */
import { latest } from "./latest";
import { clampSpot, type Pose, type Screen, type Spot } from "./motion";

type Area = { position: { x: number; y: number }; size: { width: number; height: number } };
/** In physical pixels of the desktop. The app knows it by its `name`. */
export type Monitor = Area & { name?: string | null; scaleFactor: number; workArea: Area };
type Payload = { view: object; visible: boolean; helpers?: number; quiet?: boolean; muted?: boolean; hint?: string | null };

/** Whether both cover the same part of the desktop, whatever their taskbar and scale. */
export const sameMonitor = (a: Area, b: Area) =>
  a.position.x === b.position.x && a.position.y === b.position.y &&
  a.size.width === b.size.width && a.size.height === b.size.height;

/** The monitor as a page that covers it sees it. */
export function screenOf({ position, size, workArea, scaleFactor }: Monitor): Screen {
  const left = (workArea.position.x - position.x) / scaleFactor;
  const top = (workArea.position.y - position.y) / scaleFactor;
  return {
    height: size.height / scaleFactor,
    width: size.width / scaleFactor,
    left,
    top,
    right: left + workArea.size.width / scaleFactor,
    bottom: top + workArea.size.height / scaleFactor,
  };
}

/** A spot of the page on that monitor, in physical pixels of the desktop. */
export const toDesktop = ({ x, y }: Spot, { position, scaleFactor }: Monitor): Spot => ({
  x: position.x + x * scaleFactor,
  y: position.y + y * scaleFactor,
});

/** And back. */
export const fromDesktop = ({ x, y }: Spot, { position, scaleFactor }: Monitor): Spot => ({
  x: (x - position.x) / scaleFactor,
  y: (y - position.y) / scaleFactor,
});

const covers = ({ position, size }: Area, { x, y }: Spot) =>
  x >= position.x && x < position.x + size.width && y >= position.y && y < position.y + size.height;

/** The monitor next to `from` on that side, at the height `y` of the desktop. */
export const neighbour = (monitors: Monitor[], from: Area, side: "left" | "right", y: number): Monitor | undefined =>
  monitorAt(monitors, { x: side === "left" ? from.position.x - 1 : from.position.x + from.size.width, y });

/** The monitor under a spot of the desktop. */
export const monitorAt = (monitors: Monitor[], spot: Spot): Monitor | undefined =>
  monitors.find((monitor) => covers(monitor, spot));

/** How far the hand has to reach into another monitor, so that it does not tremble to and fro. */
const DEPTH = 24; // CSS pixels

/** The other monitor that the pointer has gone into, coming from `from`. */
export function entered(monitors: Monitor[], from: Area, spot: Spot): Monitor | undefined {
  const { position, size } = from;
  const beyond = (at: number, start: number, length: number) => Math.max(start - at, at - start - length + 1);
  const depth = Math.max(beyond(spot.x, position.x, size.width), beyond(spot.y, position.y, size.height));
  const monitor = depth > 0 ? monitorAt(monitors, spot) : undefined;
  return monitor && depth >= DEPTH * monitor.scaleFactor ? monitor : undefined;
}

/** Where on the desktop the pointer is, given its place in the window. While the window may be on one
 *  of several monitors, it is on the one that takes the pointer the least far from its `last` spot. */
export function onDesktop(inWindow: Spot, monitors: Area[], last: Spot): Spot {
  const spots = monitors.map(({ position }) => ({ x: position.x + inWindow.x, y: position.y + inWindow.y }));
  const far = ({ x, y }: Spot) => Math.hypot(x - last.x, y - last.y);
  return spots.reduce((best, spot) => (far(spot) < far(best) ? spot : best));
}

/** The nearest pose that is wholly inside the work area. */
export const inside = (pose: Pose, screen: Screen): Pose => ({ ...pose, ...clampSpot(pose, pose.size, screen) });

/** The window's own pixels under a part of the page. Outwards: what touches on the page touches
 *  there too, whatever the scale. */
export function pixels(x: number, y: number, width: number, height: number, ratio: number) {
  const left = Math.floor(x * ratio);
  const top = Math.floor(y * ratio);
  return {
    x: left,
    y: top,
    width: Math.ceil((x + width) * ratio) - left,
    height: Math.ceil((y + height) * ratio) - top,
  };
}

/** Windows moves the taskbar, and resizes the window on another monitor, a little late. */
export const SETTLED = 1500;

/** Hands each measured monitor on in one step: the newest wins, and none that is `held` back. */
export class Lookout<M extends object> {
  private found: M | undefined; // measured, not handed on yet
  private timer: ReturnType<typeof setTimeout> | undefined;
  private ask: () => Promise<void>;

  constructor(measure: () => Promise<M>, private held: (monitor: M) => boolean, private follow: (monitor: M) => void) {
    this.ask = latest(measure, (monitor) => {
      this.found = monitor;
      this.settle();
    });
  }

  /** Never rejects; without an answer everything stays as it is. */
  measure(): Promise<void> {
    return this.ask().catch(console.error);
  }

  /** The monitor may have changed: measures now and once more when Windows is done. */
  changed(): Promise<void> {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.measure(), SETTLED);
    return this.measure();
  }

  /** Hands on what was held back. To be called when that ends. */
  settle() {
    const monitor = this.found;
    if (!monitor || this.held(monitor)) return;
    this.found = undefined;
    this.follow(monitor);
  }
}

/** How loud it knocks, from 0 (not at all). `quiet`: the microphone is in use or the screen locked. */
export const loudness = (sound: boolean, volume: number, quiet = false) =>
  sound && !quiet ? (0.8 * volume) / 100 : 0;

/** Whether only the little ones, the quiet, the mute or the hint changed, which restarts no movement. */
export const onlyAside = (before: Payload, after: Payload) =>
  before.visible === after.visible && JSON.stringify(before.view) === JSON.stringify(after.view) &&
  ((before.helpers ?? 0) !== (after.helpers ?? 0) || !!before.quiet !== !!after.quiet ||
    !!before.muted !== !!after.muted || (before.hint ?? null) !== (after.hint ?? null));
