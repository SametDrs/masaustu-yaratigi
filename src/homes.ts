import { type Home, homeAt, type Screen, type Spot } from "./motion";

export type Place = { home: Home | null; screen: string | null };

/** How long the next home waits for one that is still being saved. The app takes the creature back
 *  after three seconds without its new home. */
export const SAVE_WAIT = 1000;

const keyOf = ({ home, screen }: Place) => JSON.stringify([home?.x, home?.y, screen]);

/** The home right below `spot`, on the monitor of that name. The primary one is not named. */
export const homeOn = (spot: Spot, screen: Screen, name?: string | null, primary?: string | null): Place => ({
  home: homeAt(spot, screen),
  screen: name && name !== primary ? name : null,
});

/** `over`: it failed or took too long. Its echo may still come, but nothing waits for that. */
type Save = { key: string; over: boolean };

/** Has the homes saved one after the other, so the last one stays. A throw saves several, perhaps
 *  within a frame, and the app echoes each before it writes it down, even if that then fails. */
export class Homes {
  private awaited: Save[] = []; // not echoed yet
  private queue: Promise<unknown> = Promise.resolve();

  constructor(private send: (place: Place) => Promise<unknown>) {}

  save(place: Place) {
    const save = { key: keyOf(place), over: false };
    this.awaited.push(save);
    this.queue = this.queue.then(() => this.sent(place)).catch((error) => {
      save.over = true;
      console.error(error);
    });
  }

  /** Whether this is the echo of a home that a later one has replaced. To be asked once for each echo. */
  outdated(place: Place): boolean {
    const key = keyOf(place);
    const at = this.awaited.findIndex((save) => save.key === key);
    if (at < 0) return false; // chosen elsewhere
    this.awaited.splice(0, at + 1); // the echoes come in order
    return this.awaited.some(({ over }) => !over);
  }

  /** Ends with the saving, or without it if that takes too long. */
  private sent(place: Place): Promise<unknown> {
    let timer: ReturnType<typeof setTimeout> | undefined;
    const late = new Promise((_, reject) => {
      timer = setTimeout(() => reject(new Error("the home is still not saved")), SAVE_WAIT);
    });
    return Promise.race([this.send(place), late]).finally(() => clearTimeout(timer));
  }
}
