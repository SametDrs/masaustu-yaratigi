import type { Spot } from "./motion";

/** A press that moves farther than this many pixels is a drag. */
const SLOP = 12;
/** The same during a series of pokes, where the hand slips more. */
export const POKE_SLOP = 32;

/** Tells a drag from a click. It knows nothing of the page. */
export class Drag {
  private slop = SLOP;
  private from: Spot | undefined;
  private grip: Spot = { x: 0, y: 0 };
  private dragged = false;
  private cancelled = false;

  press(pointer: Spot, creature: Spot, slop = SLOP) {
    this.slop = slop;
    this.from = pointer;
    this.grip = { x: creature.x - pointer.x, y: creature.y - pointer.y };
    this.dragged = false;
    this.cancelled = false;
  }

  /** The page measures from elsewhere now: `to` says where the old spots are. The hand holds the creature
   *  where it did. */
  rebase(to: (spot: Spot) => Spot) {
    if (this.from) this.from = to(this.from);
  }

  /** The press will not count as a click either. */
  cancel() {
    this.cancelled = true;
  }

  /** Where the creature belongs now, held where it was pressed. Nothing while it may be a click. */
  move(pointer: Spot): Spot | undefined {
    if (!this.from) return undefined;
    this.dragged ||= Math.hypot(pointer.x - this.from.x, pointer.y - this.from.y) > this.slop;
    return this.dragged ? { x: pointer.x + this.grip.x, y: pointer.y + this.grip.y } : undefined;
  }

  /** The press is over. Whether it had become a drag; false when asked again. */
  end(): boolean {
    const active = this.active;
    this.from = undefined;
    return active;
  }

  get active(): boolean {
    return this.from !== undefined && this.dragged;
  }

  /** Whether the click that follows the last press counts. */
  get clicks(): boolean {
    return !this.dragged && !this.cancelled;
  }
}
