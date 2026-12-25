import "./card.css";
import { ago, label, Press, type Row } from "./sessions";

function cell(name: string, text: string) {
  const span = document.createElement("span");
  span.className = name;
  span.textContent = text;
  return span;
}

/** The list of sessions above the creature. Its element reaches down to the creature, so the pointer
 *  can go from one to the other. */
export class Card {
  readonly element = document.createElement("div");
  private list = document.createElement("div");
  private drawn = "";
  private press = new Press<Row[]>((rows) => this.draw(rows));

  /** `late`: the card changed by itself, so its place may have to. */
  constructor(private picked: (session: string) => void, late: () => void) {
    this.element.id = "card";
    this.element.hidden = true;
    this.list.className = "sessions";
    this.element.append(this.list);
    document.body.append(this.element);
    this.list.addEventListener("pointerdown", (event) => {
      if ((event.target as Element).closest("button")) this.press.down();
    });
    // The click comes right after these, and still needs its row.
    for (const ending of ["pointerup", "pointercancel"]) {
      addEventListener(ending, () => setTimeout(() => this.press.up() && late()));
    }
  }

  show(rows: Row[]) {
    this.element.hidden = false;
    this.press.show(rows);
  }

  private draw(rows: Row[]) {
    const texts = rows.map((row) => ({ ...row, seconds: row.seconds === null ? "" : ago(row.seconds) }));
    // Rebuilt only for a change: a hovered row must not blink every second.
    const next = JSON.stringify(texts);
    if (next === this.drawn) return;
    this.drawn = next;
    if (!texts.length) return this.list.replaceChildren(cell("empty", "Açık oturum yok"));
    const { scrollTop } = this.list;
    this.list.replaceChildren(...texts.map((row) => {
      const line = document.createElement(row.window ? "button" : "div");
      line.className = "row";
      if (line instanceof HTMLButtonElement) {
        line.type = "button";
        line.addEventListener("click", () => this.picked(row.session));
      } else {
        line.title = "Penceresi bulunamadı";
      }
      const dot = cell(`dot ${row.status}`, "");
      line.append(dot, cell("project", row.project), cell("status", label(row)), cell("time", row.seconds));
      return line;
    }));
    this.list.scrollTop = scrollTop;
  }

  hide() {
    this.element.hidden = true;
    this.press.forget();
    this.drawn = "";
    this.list.replaceChildren();
  }
}
