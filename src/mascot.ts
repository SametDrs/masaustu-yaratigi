import { invoke, isTauri } from "@tauri-apps/api/core";
import type { Stage } from "./motion";

/** "benim" is the user's own Claude mascot, "agy" theirs for agy; the ones they added have an id. */
export type Mascot = "benim" | "agy" | "pitir" | "havai" | (string & {});
export type Mood = "sleep" | "work" | "wait" | "done" | "failed";
export type Picture = Mood | "angry" | "sulk";
type File = { mime: string; bytes: number[] | Uint8Array };

/** From the impatient stage on every alert looks the same, whatever it is about. */
export function pictureFor(mood: Mood, stage: Stage): Picture {
  if (stage === "impatient" || stage === "flushed") return "wait";
  if (stage === "pause") return "angry";
  return stage === "sulk" ? "sulk" : mood;
}

const same = (a: File, b: File | null) =>
  a.mime === b?.mime && a.bytes.length === b.bytes.length && a.bytes.every((byte, i) => byte === b.bytes[i]);

/** The user's own image, or null. `read` answers a missing picture with the `work` one, but an
 *  angry or sulking mascot is better replaced by the waiting one. There is no upload slot for
 *  `failed`, so that is never asked for. */
export async function customFile(
  picture: Picture,
  read: (picture: Picture) => Promise<File | null>,
): Promise<File | null> {
  if (picture === "failed") return read("wait");
  const file = await read(picture);
  if (picture !== "angry" && picture !== "sulk") return file;
  return file && !same(file, await read("work")) ? file : read("wait");
}

/** The app sends one byte for the type and then the file, or nothing. */
export function unpack(packed: ArrayBuffer): File | null {
  const bytes = new Uint8Array(packed);
  const mime = ["image/svg+xml", "image/png", "image/webp"][bytes[0]];
  return mime ? { mime, bytes: bytes.subarray(1) } : null;
}

/** For an `<img>` only: there a script inside an SVG never runs. */
export const fileUrl = (file: File) =>
  URL.createObjectURL(new Blob([new Uint8Array(file.bytes)], { type: file.mime }));

/** Havai and the agy mascot float, all others walk. */
export const floats = (mascot: Mascot) => mascot === "havai" || mascot === "agy";
const urls = new Map<string, Promise<string>>();

async function load(mascot: Mascot, picture: Picture): Promise<string> {
  if (isTauri() && mascot !== "pitir" && mascot !== "havai") {
    const read = async (mood: Picture) => unpack(await invoke<ArrayBuffer>("custom_mascot", { mascot, mood }));
    const file = await customFile(picture, read);
    if (file) return fileUrl(file);
  }
  return `/${floats(mascot) ? "havai" : "pitir"}/${picture}.svg`;
}

/** The mascot's own image if there is one, otherwise the built-in one. */
export function mascotUrl(mascot: Mascot, picture: Picture): Promise<string> {
  const key = `${mascot}/${picture}`;
  let url = urls.get(key);
  if (!url) urls.set(key, (url = load(mascot, picture)));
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
