import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Stage } from "./motion";

export type Agent = "claude" | "agy";
export type Mood = "sleep" | "work" | "wait" | "done";
export type Picture = Mood | "angry" | "sulk";
type File = { mime: string; bytes: number[] };

/** From the impatient stage on every alert looks the same, whatever it is about. */
export function pictureFor(mood: Mood, stage: Stage): Picture {
  if (stage === "impatient" || stage === "flushed") return "wait";
  if (stage === "pause") return "angry";
  return stage === "sulk" ? "sulk" : mood;
}

const same = (a: File, b: File | null) =>
  a.mime === b?.mime && a.bytes.length === b.bytes.length && a.bytes.every((byte, i) => byte === b.bytes[i]);

/** The user's own image, or null. `read` answers a missing picture with the `work` one, but an
 *  angry or sulking mascot is better replaced by the waiting one. */
export async function customFile(
  picture: Picture,
  read: (picture: Picture) => Promise<File | null>,
): Promise<File | null> {
  const file = await read(picture);
  if (picture !== "angry" && picture !== "sulk") return file;
  return file && !same(file, await read("work")) ? file : read("wait");
}

const BUILT_IN: Record<Agent, string> = { claude: "pitir", agy: "havai" };
const urls = new Map<string, Promise<string>>();

async function load(agent: Agent, picture: Picture): Promise<string> {
  if (isTauri()) {
    const file = await customFile(picture, (mood) => invoke<File | null>("custom_mascot", { agent, mood }));
    if (file) return URL.createObjectURL(new Blob([new Uint8Array(file.bytes)], { type: file.mime }));
  }
  return `/${BUILT_IN[agent]}/${picture}.svg`;
}

/** The user's own image if there is one, otherwise the built-in mascot. */
export function mascotUrl(agent: Agent, picture: Picture): Promise<string> {
  const key = `${agent}/${picture}`;
  let url = urls.get(key);
  if (!url) urls.set(key, (url = load(agent, picture)));
  return url;
}

/** Empty share of a square box below the lowest opaque pixel, with the image resting on its bottom. */
export function emptyBelow(image: HTMLImageElement): number {
  const side = 128;
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = side;
  const context = canvas.getContext("2d", { willReadFrequently: true });
  if (!context || !image.naturalWidth || !image.naturalHeight) return 0;
  const scale = side / Math.max(image.naturalWidth, image.naturalHeight);
  const width = image.naturalWidth * scale;
  const height = image.naturalHeight * scale;
  context.drawImage(image, (side - width) / 2, side - height, width, height);
  const { data } = context.getImageData(0, 0, side, side);
  for (let row = side - 1; row >= 0; row--) {
    for (let column = 0; column < side; column++) {
      // Soft shadows do not count as feet.
      if (data[(row * side + column) * 4 + 3] > 128) return (side - 1 - row) / side;
    }
  }
  return 0;
}
