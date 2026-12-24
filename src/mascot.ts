import { invoke, isTauri } from "@tauri-apps/api/core";

export type Agent = "claude" | "agy";
export type Mood = "sleep" | "work" | "wait" | "done";

const BUILT_IN: Record<Agent, string> = { claude: "pitir", agy: "havai" };
const urls = new Map<string, Promise<string>>();

async function load(agent: Agent, mood: Mood): Promise<string> {
  if (isTauri()) {
    const file = await invoke<{ mime: string; bytes: number[] } | null>("custom_mascot", { agent, mood });
    if (file) return URL.createObjectURL(new Blob([new Uint8Array(file.bytes)], { type: file.mime }));
  }
  return `/${BUILT_IN[agent]}/${mood}.svg`;
}

/** The user's own image if there is one, otherwise the built-in mascot. */
export function mascotUrl(agent: Agent, mood: Mood): Promise<string> {
  const key = `${agent}/${mood}`;
  let url = urls.get(key);
  if (!url) urls.set(key, (url = load(agent, mood)));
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
