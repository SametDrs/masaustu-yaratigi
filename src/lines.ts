/** What it says by itself or when it is played with, and when. It knows nothing of the page; the time
 *  is in milliseconds. */
export type Occasion = "wake" | "hit" | "shake" | "throw" | "land";

export const LINES: Record<Occasion, string[]> = {
  wake: [
    "Rüyamda bütün testler geçiyordu",
    "Hâlâ burada mısın? İyi, ben de",
    "Bir şey mi oldu? Yok mu? Uyuyorum o zaman",
    "Su içtin mi bugün?",
    "Beş dakika daha...",
    "Biraz esne istersen, ben esnedim",
    "Seni izlemiyordum, gözüm açık uyuyorum",
  ],
  hit: [
    "Ah! O neydi şimdi?",
    "Ben sana ne yaptım?",
    "Tamam tamam, uyandım!",
    "Bunu Claude'a söyleyeceğim",
  ],
  shake: [
    "Midem bulanıyor!",
    "Ben kar küresi değilim!",
    "Dünya mı dönüyor, ben mi?",
    "Sallama, kahvem dökülecek",
  ],
  throw: [
    "Uçuyoruuum!",
    "Paraşütü kontrol etmiş miydik?",
    "Bunu hiç beklemiyordum!",
    "Hoşça kal zalim dünya!",
  ],
  land: [
    "Bir daha!",
    "Yer, seni özlemişim",
    "10 üzerinden kaç?",
    "İndim, bacaklarım titriyor",
  ],
};

export class Speaker {
  private last: Partial<Record<Occasion, number>> = {};

  constructor(private random = Math.random) {}

  /** Never the same one twice in a row on the same occasion. */
  line(occasion: Occasion): string {
    const lines = LINES[occasion];
    const last = this.last[occasion];
    let next = Math.floor(this.random() * (lines.length - (last === undefined ? 0 : 1)));
    if (last !== undefined && next >= last) next++;
    this.last[occasion] = next;
    return lines[next];
  }
}

const STROKE = 60; // pixels; a shorter way is no part of a shake
const TURNS = 4;
const WITHIN = 1000; // for those turns

/** Tells when the held creature is shaken from side to side. */
export class Shake {
  private low = Infinity; // how far it got to either side since the last turn
  private high = -Infinity;
  private heading = 0; // 0 until a first way is long enough
  private turns: number[] = [];
  private told = false; // this press has been one

  press() {
    this.low = Infinity;
    this.high = -Infinity;
    this.heading = 0;
    this.turns = [];
    this.told = false;
  }

  /** The hand is at `x` now. True once per press, when it has become a shake; not before it is `heard`. */
  add(x: number, now: number, heard = true): boolean {
    this.low = Math.min(this.low, x);
    this.high = Math.max(this.high, x);
    const right = this.heading <= 0 && x - this.low >= STROKE;
    const left = this.heading >= 0 && this.high - x >= STROKE;
    if (!right && !left) return false;
    const turned = this.heading !== 0;
    this.heading = right ? 1 : -1;
    this.low = this.high = x;
    if (!turned) return false;
    this.turns = [...this.turns.filter((time) => now - time <= WITHIN), now];
    if (!heard || this.told || this.turns.length < TURNS) return false;
    this.told = true;
    return true;
  }

  /** The page measures from elsewhere now: `to` says where the old places are. */
  rebase(to: (x: number) => number) {
    this.low = to(this.low);
    this.high = to(this.high);
  }
}

const MINUTE = 60_000;

/** How long it sleeps until it wakes for a moment, for a `random` from 0 to 1. */
export const wakeAfter = (random: number) => (8 + random * 7) * MINUTE;
/** And how long it is awake then. */
export const AWAKE_FOR = 4000;
