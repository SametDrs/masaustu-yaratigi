/** What clicking the calm creature again and again does to it. It knows nothing of the page, and
 *  the time is passed in, in milliseconds. */
import { SMALL } from "./motion";

export const CALM_AFTER = 4000; // without a touch
export const HOLD_FOR = 1500;
export const PHRASE_FOR = 2500;
const HURT_AT = 3;
const FLEE_AT = 6;
const CORNER = 120; // this close to an end of its run

export const PHRASES = [
  "Artık canımı yakma, lütfen dur",
  "Biraz yavaş olur musun?",
  "Başım döndü, ne olur dur",
  "Köşeye sıkıştım, bırak beni",
  "Beni nazikçe sevsen olmaz mı?",
];

/** `turn`: clicked while it flees. */
export type Reaction = "squash" | "hurt" | "flee" | "turn";

/** Whether a creature at `x` has its back to the edge of the work area. */
export const cornered = (x: number, { left, right }: { left: number; right: number }) =>
  Math.min(x - left, right - x) - SMALL / 2 < CORNER;

export class Poke {
  private count = 0;
  private touched = 0;
  private pressed: number | undefined;
  private told = false; // this press has had its phrase
  private last = -1; // the phrase said before

  constructor(private random = Math.random) {}

  get active(): boolean {
    return this.count > 0;
  }

  /** Whether the last press brought a phrase. */
  get spoke(): boolean {
    return this.told;
  }

  get hurt(): boolean {
    return this.count >= HURT_AT;
  }

  /** A click on the calm creature. */
  click(now: number, inCorner: boolean): { reaction: Reaction; first: boolean; phrase?: string } {
    this.count++;
    this.touched = now;
    const reaction: Reaction =
      this.count < HURT_AT ? "squash" : this.count < FLEE_AT ? "hurt" : this.count === FLEE_AT ? "flee" : "turn";
    const phrase = reaction === "turn" && inCorner ? this.phrase() : undefined;
    return { reaction, first: this.count === 1, phrase };
  }

  press(now: number) {
    this.pressed = now;
    this.told = false;
  }

  release(now: number) {
    this.pressed = undefined;
    this.touched = now;
  }

  /** The phrase for holding it long, once per press. */
  longHold(now: number): string | undefined {
    if (this.pressed === undefined || this.told || now - this.pressed < HOLD_FOR) return undefined;
    this.told = true;
    return this.phrase();
  }

  /** Whether the series is over by itself. */
  calm(now: number): boolean {
    return this.active && this.pressed === undefined && now - this.touched >= CALM_AFTER;
  }

  reset() {
    this.count = 0;
  }

  /** Never the same one twice in a row. */
  phrase(): string {
    const others = PHRASES.length - (this.last < 0 ? 0 : 1);
    let next = Math.floor(this.random() * others);
    if (this.last >= 0 && next >= this.last) next++;
    this.last = next;
    return PHRASES[next];
  }
}
