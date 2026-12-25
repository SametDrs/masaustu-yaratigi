/** Draws the little ones; helpers.ts decides how many and where. Frames run only until all of them
 *  stand where they belong. */
import { lag, more, row, shown, toward, Trail } from "./helpers";
import { emptyBelow, mascotUrl, type Mascot } from "./mascot";
import type { Pose, Screen, Side, Spot } from "./motion";

type State = {
  leader: Pose;
  follows: boolean; // the leader is the creature itself, not the place it waits for
  screen: Screen;
  visible: boolean;
  count: number;
  limit: number;
  mascot: Mascot;
  still: boolean; // reduced motion
  huddled: boolean; // the big one is hurt
};
type Little = { element: HTMLElement; image: HTMLImageElement; at?: Spot };

const LEAVE = 400; // milliseconds; style.css says the same
const HOP = 450; // the same

export class Train {
  private state: State | undefined;
  private live: Little[] = [];
  private leaving = new Set<HTMLElement>();
  private trail = new Trail();
  private heading: Side = -1;
  private frame: number | undefined;
  private last = 0;
  private more = 0;
  private kind: Mascot | undefined;
  private url = "";
  private feet = 0;

  constructor(private box: HTMLElement, private label: HTMLElement) {}

  update(state: State) {
    const before = this.state;
    this.state = state;
    this.picture(state.mascot);
    this.box.hidden = !state.visible;
    this.count(state);
    if (!state.visible) {
      this.trail.clear();
      for (const little of this.live) little.at = undefined;
      return this.stop();
    }
    const dx = before?.follows && state.follows ? state.leader.x - before.leader.x : 0;
    if (Math.abs(dx) > 0.5) this.heading = dx > 0 ? 1 : -1;
    const now = performance.now();
    this.trail.add(now, state.leader);
    if (this.render(now, 0)) this.stop();
    else if (this.frame === undefined) this.run();
  }

  /** All of them at once. */
  hop() {
    if (!this.state?.visible || this.state.still) return;
    for (const { element } of this.live) {
      element.classList.remove("pop", "hop"); // `pop` would play again after the hop
      void element.offsetWidth; // so the animation starts again
      element.classList.add("hop");
      setTimeout(() => element.classList.remove("hop"), HOP);
    }
  }

  /** Forgets where they stood, and those still leaving: the next update puts them straight in their
   *  places. */
  reset() {
    this.stop();
    this.trail.clear();
    this.state = undefined;
    this.clearLeaving();
    for (const little of this.live) little.at = undefined;
  }

  private count({ count, limit, visible, still }: State) {
    const next = shown(count, limit);
    this.more = next.more;
    this.label.textContent = more(next.more);
    if (next.shown > this.live.length) this.clearLeaving();
    while (this.live.length < next.shown) {
      const element = document.createElement("div");
      const image = document.createElement("img");
      element.className = visible && !still ? "little pop" : "little";
      image.alt = "";
      if (this.url) image.src = this.url;
      element.append(image);
      this.box.append(element);
      this.live.push({ element, image });
    }
    while (this.live.length > next.shown) {
      const { element } = this.live.pop()!;
      if (!visible || still) {
        element.remove();
        continue;
      }
      element.classList.remove("pop", "hop");
      element.classList.add("leave");
      this.leaving.add(element);
      setTimeout(() => {
        element.remove();
        this.leaving.delete(element);
      }, LEAVE);
    }
  }

  private clearLeaving() {
    for (const element of this.leaving) element.remove();
    this.leaving.clear();
  }

  /** The current mascot's working picture. */
  private picture(mascot: Mascot) {
    if (mascot === this.kind) return;
    this.kind = mascot;
    void (async () => {
      const image = new Image();
      image.src = await mascotUrl(mascot, "work");
      await image.decode();
      if (mascot !== this.kind) return;
      this.url = image.src;
      this.feet = emptyBelow(image);
      for (const little of this.live) little.image.src = this.url;
      if (this.state) this.update(this.state);
    })().catch(console.error);
  }

  /** Says whether all of them have arrived. */
  private render(now: number, dt: number): boolean {
    const { leader, screen, still, huddled } = this.state!;
    const count = this.live.length;
    const { side, size, spots } = row(count, leader, this.heading, screen, this.more > 0, huddled);
    const clamp = (x: number) => Math.max(screen.left + size / 2, Math.min(screen.right - size / 2, x));
    let done = true;
    this.live.forEach((little, i) => {
      const was = still ? leader : this.trail.at(now - lag(i, count));
      const goal = {
        x: clamp(was.x + spots[i].x - leader.x),
        y: Math.min(screen.bottom, was.y + spots[i].y - leader.y),
      };
      little.at = still || !little.at ? goal : toward(little.at, goal, dt);
      done &&= little.at.x === goal.x && little.at.y === goal.y;
      const { style } = little.element;
      style.width = style.height = `${size}px`;
      style.transform = `translate(${little.at.x - size / 2}px, ${little.at.y - size * (1 - this.feet)}px)`;
    });
    const end = this.live[count - 1]?.at;
    this.label.hidden = !this.more || !end;
    if (end) {
      const half = this.label.offsetWidth / 2;
      const x = Math.max(screen.left + half, Math.min(screen.right - half, end.x + side * (size / 2 + half)));
      this.label.style.transform = `translate(${x - half}px, ${end.y - this.label.offsetHeight}px)`;
    }
    return still || !count || (done && now - this.trail.moved >= lag(count - 1, count));
  }

  private run() {
    this.last = performance.now();
    const tick = (now: number) => {
      const dt = Math.max(0, now - this.last);
      this.last = now;
      this.frame = this.render(now, dt) ? undefined : requestAnimationFrame(tick);
    };
    this.frame = requestAnimationFrame(tick);
  }

  private stop() {
    if (this.frame !== undefined) cancelAnimationFrame(this.frame);
    this.frame = undefined;
  }
}
