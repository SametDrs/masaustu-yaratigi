/** Which short movement a change of view calls for, and the numbers behind them. It knows nothing
 *  of the page. */
import type { Mood } from "./mascot";
import type { Pose, Screen, Stage } from "./motion";

export type Move = "turn" | "hop" | "stretch" | "lie" | "strike" | "drop";
type Seen = { visible: boolean; view: { agent: string; mood: Mood; stage: Stage; alert: number } };

/** How long each plays, in milliseconds; style.css says the same. */
export const LENGTH: Record<Move, number> = { turn: 250, hop: 450, stretch: 700, lie: 500, strike: 600, drop: 350 };
export const PEEK_WAIT = 700;
const HEAD = 0.45; // the share of it that peeks
export const SWING_MAX = 18; // degrees
const SWING_PER_SPEED = 0.018; // degrees for each pixel per second
const SWING_EASE = 100; // milliseconds

/** Whether the newer view cuts off what is playing. */
export const differs = (from: Seen, to: Seen) =>
  from.visible !== to.visible || from.view.agent !== to.view.agent || from.view.mood !== to.view.mood ||
  from.view.stage !== to.view.stage || from.view.alert !== to.view.alert;

/** What plays, one after the other, as `from` turns into `to`. Only what is seen on both sides. */
export function movesFor(from: Seen, to: Seen): Move[] {
  if (!from.visible || !to.visible || to.view.stage !== "calm") return [];
  if (from.view.stage !== "calm") return from.view.stage === "sulk" ? ["turn", "hop"] : ["hop"];
  if (from.view.mood === "sleep" && to.view.mood === "work") return ["stretch"];
  if (from.view.mood !== "sleep" && to.view.mood === "sleep") return ["lie"];
  return [];
}

/** Whether it stays with only its head showing. From the centre stage on it walks. */
export const stillPeeks = ({ visible, view }: Seen) => visible && view.stage === "bubble";

/** Whether an alert brings it out of hiding, head first. */
export const peeks = (from: Seen, to: Seen) => !from.visible && stillPeeks(to);

/** From `out`, its place off the screen, to where only the head shows past that edge. */
export function peekPose(out: Pose, screen: Screen, feet: number): Pose | undefined {
  const height = out.size * (1 - feet);
  if (out.y > screen.height) return { ...out, y: screen.height + height * (1 - HEAD) };
  if (out.y < 0) return undefined; // from the top its feet would show, not its head
  const in_ = out.size * (HEAD - 0.5);
  return { ...out, x: out.x < 0 ? in_ : (screen.width ?? screen.right) - in_ };
}

/** How it meets the glass. */
export const knockMove = (mood: Mood, stage: Stage, pause: boolean) =>
  pause && mood === "wait" && stage === "pause" ? "strike" : "knock";

/** The next angle of the held creature, for a hand going `speed` pixels per second to the right. It
 *  hangs from the top, so it trails behind. */
export function swing(angle: number, speed: number, dtMs: number): number {
  const goal = Math.max(-SWING_MAX, Math.min(SWING_MAX, speed * SWING_PER_SPEED));
  const next = angle + (goal - angle) * Math.min(1, dtMs / SWING_EASE);
  return !goal && Math.abs(next) < 0.1 ? 0 : next;
}
