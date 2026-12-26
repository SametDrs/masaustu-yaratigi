import type { Home } from "./motion";

export type Place = { home: Home | null; screen: string | null };

const keyOf = ({ home, screen }: Place) => JSON.stringify([home?.x, home?.y, screen]);

/** Has the homes saved one after the other, so the last one stays. A throw saves two, perhaps within
 *  a frame, and the app echoes each. */
export class Homes {
  private awaited: string[] = []; // saved, not echoed yet
  private queue: Promise<unknown> = Promise.resolve();

  constructor(private send: (place: Place) => Promise<unknown>) {}

  save(place: Place) {
    const key = keyOf(place);
    this.awaited.push(key);
    this.queue = this.queue.then(() => this.send(place)).catch((error) => {
      const at = this.awaited.lastIndexOf(key);
      if (at >= 0) this.awaited.splice(at, 1); // there will be no echo
      console.error(error);
    });
  }

  /** Whether this is the echo of a home that a later one has replaced. To be asked once for each echo. */
  outdated(place: Place): boolean {
    const at = this.awaited.indexOf(keyOf(place));
    if (at < 0) return false; // chosen elsewhere
    this.awaited.splice(0, at + 1);
    return this.awaited.length > 0;
  }
}
