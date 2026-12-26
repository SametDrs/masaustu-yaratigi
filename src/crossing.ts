/** The way to another monitor. The app is asked to take the window there and does not say whether it
 *  will: only the monitor the window is on tells. It knows nothing of the page. */

/** How long the creature waits for the window. Then it makes do with the monitor it is on. */
export const PATIENCE = 500; // milliseconds
/** How long after that an answer still counts. By then the app has taken the window home itself. */
export const LATE = 3000; // milliseconds

/** `keep`: it is to live there. */
type Wish = { to: string; keep: boolean };
/** The window is where it was asked to go: in time, too late, or only on its way to the last one. */
export type Arrival = { how: "there" | "late" | "through"; keep: boolean };

export class Crossing {
  private wishes: Wish[] = []; // where the window has not been since
  private pending = false; // the last of them
  private shut: string | undefined; // where it could not go

  /** Until it `reach`es the monitor asked for last, or gives up. */
  get waiting(): boolean {
    return this.pending;
  }

  /** Whether the window may still go where it was asked to. */
  get active(): boolean {
    return this.wishes.length > 0;
  }

  wants(name: string | null | undefined): boolean {
    return this.wishes.some(({ to }) => to === name);
  }

  /** Without `keep` it is called back, and lives in none of those asked for before. */
  ask(to: string, keep: boolean) {
    this.wishes = this.wishes.filter((wish) => wish.to !== to);
    if (!keep) for (const wish of this.wishes) wish.keep = false;
    this.wishes.push({ to, keep });
    this.pending = true;
  }

  /** It was not taken there in time. Says whether it was to live there. */
  giveUp(): boolean {
    const last = this.wishes[this.wishes.length - 1];
    this.pending = false;
    this.shut = last?.to;
    return !!last?.keep;
  }

  /** The hand has it now, or puts it down: only where it still waits to go may become its home. */
  disown() {
    const old = this.pending ? this.wishes.slice(0, -1) : this.wishes;
    for (const wish of old) wish.keep = false;
  }

  /** Whether it has given up on that monitor. */
  refuses(name: string): boolean {
    return this.shut === name;
  }

  /** It may try that monitor again. */
  pardon() {
    this.shut = undefined;
  }

  /** Whatever comes now was not asked for. */
  forget() {
    this.wishes = [];
    this.pending = false;
  }

  /** The window is on the monitor of that name; `moved`: it was on another one before. Nothing if
   *  that has nothing to do with a crossing. */
  reach(name: string | null | undefined, moved: boolean): Arrival | undefined {
    const at = this.wishes.findIndex(({ to }) => to === name);
    if (at < 0) return undefined;
    const last = at === this.wishes.length - 1;
    const [{ keep }] = this.wishes.splice(at, 1);
    if (this.pending && !last) return { how: "through", keep };
    if (!this.pending && !moved) return undefined;
    this.shut = undefined;
    const how = this.pending ? "there" : "late";
    this.pending = false;
    return { how, keep };
  }
}
