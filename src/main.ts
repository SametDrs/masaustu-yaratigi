import { invoke } from "@tauri-apps/api/core";
import { primaryMonitor } from "@tauri-apps/api/window";

const creature = document.getElementById("creature") as HTMLImageElement;

// The window covers the whole monitor; lift the creature above the taskbar.
async function place() {
  const monitor = await primaryMonitor();
  if (!monitor) return;
  const { position, size, workArea, scaleFactor } = monitor;
  const below = position.y + size.height - (workArea.position.y + workArea.size.height);
  const right = position.x + size.width - (workArea.position.x + workArea.size.width);
  creature.style.bottom = `${below / scaleFactor}px`;
  creature.style.right = `${right / scaleFactor + 48}px`;
}

// Prefer the user's local mascot; index.html already shows the fallback.
async function loadMascot() {
  const svg = await invoke<string | null>("custom_mascot");
  if (svg) creature.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

void place();
void loadMascot();
