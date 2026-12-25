/** Whether the hand over the creature is petting it. It knows nothing of the page; the pointer's `x`
 *  and the time, in milliseconds, are passed in. */
export const STROKE = 15; // pixels; less is a shaking hand
export const TURNS = 3; // changes of direction that start it
export const WITHIN = 2000; // for those turns
export const LINGER = 1500; // after the last stroke

export class Pet {
  private at: number | undefined; // the farthest the current stroke got
  private heading = 0; // 0 until a first stroke is long enough
  private turns: number[] = [];
  private until = 0;

  active(now: number): boolean {
    return now < this.until;
  }

  /** Whether this move is a stroke of petting: it starts it or keeps it going. */
  move(x: number, now: number): boolean {
    if (this.at === undefined) {
      this.at = x;
      return false;
    }
    const gone = x - this.at;
    if (gone * this.heading > 0) {
      this.at = x;
      return false;
    }
    if (Math.abs(gone) < STROKE) return false;
    const turned = this.heading !== 0;
    this.heading = Math.sign(gone);
    this.at = x;
    if (!turned) return false;
    this.turns = [...this.turns.filter((time) => now - time <= WITHIN), now];
    if (this.turns.length < TURNS && !this.active(now)) return false;
    this.until = now + LINGER;
    return true;
  }

  /** The hand is off it: strokes are counted anew. */
  leave() {
    this.at = undefined;
    this.heading = 0;
    this.turns = [];
  }

  reset() {
    this.leave();
    this.until = 0;
  }
}
