/** The link to Claude Code as the settings window shows it. It knows nothing of the page. */
import type { Api, Health, Hooks } from "./ayarlar-api";

export const HOOKS: Record<Hooks, [string, string]> = {
  installed: ["Kurulu", "Kaldır"],
  missing: ["Kurulu değil", "Kur"],
  partial: ["Eksik ya da eski", "Yeniden kur"],
};
const BLOCKERS: Record<NonNullable<Health["blocker"]>, string> = {
  disabled: "Claude ayarındaki disableAllHooks bütün hook'ları kapatıyor",
  urls: "Claude ayarındaki allowedHttpHookUrls listesi hook'ları engelliyor olabilir",
};

/** `action`: what the button says; left out if that is not known. `last`: whether the last event is of
 *  interest. */
export type Shown = { text: string; error: boolean; action?: string; last: boolean };

export class HookLink {
  private hooks: Hooks | undefined;
  private turn: Promise<void> = Promise.resolve();
  private changes = 0; // asked for and not done yet
  /** Why the last change failed; stays until the next one. */
  private failed = "";

  constructor(private api: Pick<Api, "hookStatus" | "setHooks">, private show: (shown: Shown) => void) {}

  /** Whether the button has to wait. */
  get busy(): boolean {
    return this.changes > 0;
  }

  /** Shows how things are now. Never rejects. */
  refresh(): Promise<void> {
    return this.queue();
  }

  /** Does what the button says. Never rejects. */
  press(): Promise<void> {
    this.changes++;
    return this.queue(this.hooks !== "installed");
  }

  /** One at a time, so what is shown is the newest. */
  private queue(add?: boolean): Promise<void> {
    return (this.turn = this.turn.then(async () => {
      if (add !== undefined) {
        this.failed = "";
        await this.api.setHooks(add).catch((error) => (this.failed = String(error)));
        this.changes--;
      }
      this.show(await this.api.hookStatus().then((health) => this.known(health), (error) => this.unknown(error)));
    }));
  }

  private known({ hooks, blocker }: Health): Shown {
    this.hooks = hooks;
    const [state, action] = HOOKS[hooks];
    const more = this.failed || (blocker && BLOCKERS[blocker]);
    // `urls` is only a guess, and an event that came anyway is what tells.
    const last = !this.failed && blocker !== "disabled" && hooks !== "missing";
    return { text: more ? `${state}. ${more}` : state, error: !!more, action, last };
  }

  private unknown(error: unknown): Shown {
    return { text: this.failed || String(error), error: true, last: false };
  }
}
