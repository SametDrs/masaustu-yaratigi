import type { Mascot } from "./mascot";
import type { Home } from "./motion";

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
};

export const DEFAULTS: Settings = {
  mascot: "pitir",
  sound: true,
  volume: 50,
  pause: true,
  patience: "normal",
  home: null,
};
