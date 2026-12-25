/** What the session card shows, without the page. */
export type Status = "approval" | "question" | "done" | "failed" | "working" | "idle";
export type Row = {
  session: string;
  project: string;
  status: Status;
  seconds: number | null; // only while waiting or working
  window: boolean; // clicking it can bring a window forward
};

export const STILL = 500; // ms the hand has to rest
export const TREMBLE = 3; // pixels; more is moving

const WORDS: Record<Status, string> = {
  approval: "onay bekliyor",
  question: "soru sordu",
  done: "bitti",
  failed: "hata verdi",
  working: "çalışıyor",
  idle: "boşta",
};

export const label = (row: Pick<Row, "status">) => WORDS[row.status];

export function ago(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  if (minutes < 1) return "<1 dk";
  if (minutes < 60) return `${minutes} dk`;
  return `${Math.floor(minutes / 60)} sa ${minutes % 60} dk`;
}

/** Stands in for the app in a browser. */
export const SAMPLE: Row[] = [
  { session: "a", project: "portfolyo", status: "approval", seconds: 70, window: true },
  { session: "b", project: "adisyon", status: "done", seconds: null, window: true },
  { session: "c", project: "sbypass", status: "working", seconds: 260, window: true },
  { session: "d", project: "cok-uzun-adli-bir-proje-klasoru-ornegi", status: "working", seconds: 3900, window: false },
  { session: "e", project: "deneme", status: "idle", seconds: null, window: false },
];

/** Tells once the hand has rested in one place for a while. */
export class Still {
  private at: { x: number; y: number } | undefined;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(private rested: () => void) {}

  move(x: number, y: number) {
    if (this.at && Math.hypot(x - this.at.x, y - this.at.y) <= TREMBLE) return;
    this.spent(x, y);
    this.timer = setTimeout(this.rested, STILL);
  }

  /** A rest here counts no more: it has to move first. */
  spent(x: number, y: number) {
    clearTimeout(this.timer);
    this.at = { x, y };
  }

  leave() {
    clearTimeout(this.timer);
    this.at = undefined;
  }
}
