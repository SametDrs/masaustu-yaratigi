import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { fileUrl, unpack, type Picture } from "./mascot";
import type { Settings } from "./settings";

export type Hooks = "installed" | "missing" | "partial";
/** `main` serves every mood without a picture of its own. */
export type Slot = Picture | "main";
/** `own`: the user has a mascot folder of their own. `shortcut_free`: false if the shortcut is on but
 *  another program has it. */
export type Panel = { settings: Settings; own: boolean; added: { id: string; name: string }[]; shortcut_free: boolean };

/** What the page asks of the app. Everything that can fail rejects with a text for the user. */
export type Api = {
  panel(): Promise<Panel>;
  change(to: Partial<Omit<Settings, "home">>): Promise<void>;
  resetHome(): Promise<void>;
  onSettings(listener: (settings: Settings) => void): Promise<unknown>;
  hookStatus(): Promise<Hooks>;
  setHooks(add: boolean): Promise<Hooks>;
  demo(): Promise<void>;
  /** The name of the picked file, or null if the dialog was cancelled. */
  pick(slot: Slot): Promise<string | null>;
  draftUrl(slot: Slot): Promise<string | null>;
  clearDraft(slot?: Slot): Promise<void>;
  add(name: string): Promise<void>;
  remove(id: string): Promise<void>;
};

export const app: Api = {
  panel: () => invoke("panel"),
  change: (to) => invoke("change_settings", { to }),
  resetHome: () => invoke("reset_home"),
  onSettings: (listener) => listen<Settings>("settings", (event) => listener(event.payload)),
  hookStatus: () => invoke("hook_status"),
  setHooks: (add) => invoke("set_hooks", { add }),
  demo: () => invoke("demo"),
  pick: (slot) => invoke("pick_picture", { slot }),
  draftUrl: async (slot) => {
    const file = unpack(await invoke<ArrayBuffer>("draft_picture", { slot }));
    return file && fileUrl(file);
  },
  clearDraft: (slot) => invoke("clear_draft", { slot: slot ?? null }),
  add: (name) => invoke("add_mascot", { name }),
  remove: (id) => invoke("remove_mascot", { id }),
};
