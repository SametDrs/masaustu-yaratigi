import type { Mascot } from "./mascot";
import type { Home, Range } from "./motion";

export type Patience = "calm" | "normal" | "hasty";
/** As the app sends them, with the mascot that is really shown. */
export type Settings = {
  mascot: Mascot;
  sound: boolean;
  /** 0 to 100. */
  volume: number;
  pause: boolean;
  patience: Patience;
  home: Home | null;
  range: Range | null;
};

export const DEFAULTS: Settings = {
  mascot: "pitir",
  sound: true,
  volume: 50,
  pause: true,
  patience: "normal",
  home: null,
  range: null,
};

/** The range with its ends at least 10 points apart: the one just `moved` gives way. */
export function apart({ start, end }: Range, moved: "start" | "end"): Range {
  if (end - start >= 10) return { start, end };
  return moved === "start" ? { start: end - 10, end } : { start, end: start + 10 };
}
