import type { Api, Panel, Slot } from "./ayarlar-api";
import { DEFAULTS, type Settings } from "./settings";

/** Stands in for the app when the page is opened in a browser under `npm run dev`. */
export function mock(): Api {
  let panel: Panel = {
    settings: { ...DEFAULTS, home: { x: 0.4, y: 0.5 }, range: { start: 20, end: 80 } },
    own: true,
    shortcut_free: false,
    version: "0.0.0",
    added: [{ id: "m-0000000000000001", name: "Uzun adlı bir maskot" }],
  };
  let hooks = false;
  const agy = { hooks: false, approvals: false };
  let listener = (_: Settings) => {};
  const draft = new Map<Slot, string>();
  const change = async (to: Partial<Settings>) => {
    panel = { ...panel, settings: { ...panel.settings, ...to } };
    listener(panel.settings);
  };
  return {
    panel: async () => panel,
    change,
    resetHome: () => change({ home: null }),
    onSettings: async (next) => (listener = next),
    hookStatus: async () => (hooks ? { hooks: "installed", blocker: "urls" } : { hooks: "partial", blocker: null }),
    setHooks: async (add) => {
      if (!add) throw "settings.json değiştirilmedi. Dosya geçerli bir JSON değil.";
      hooks = add;
      return { hooks: "installed", blocker: "urls" };
    },
    lastEvents: async () => ({ claude: Math.floor(performance.now() / 1000), agy: null }),
    agyStatus: async (approvals) => ((approvals ? agy.approvals : agy.hooks) ? "installed" : "missing"),
    setAgy: async (approvals, add) => {
      agy.approvals = approvals && add;
      if (!approvals) agy.hooks = add;
    },
    demo: async () => {},
    openReleases: async () => {
      throw "Sürümler sayfası tarayıcıda açılamadı.";
    },
    pick: async (slot) => {
      if (slot === "sulk") throw "Dosyanın içeriği PNG değil.";
      draft.set(slot, `/havai/${slot === "main" ? "work" : slot}.svg`);
      return "ornek";
    },
    draftUrl: async (slot) => draft.get(slot) ?? null,
    clearDraft: async (slot) => (slot ? void draft.delete(slot) : draft.clear()),
    add: async (name) => {
      const id = `m-${String(panel.added.length + 1).padStart(16, "0")}`;
      panel = { ...panel, added: [...panel.added, { id, name }] };
      await change({ mascot: id });
    },
    remove: async (id) => {
      panel = { ...panel, added: panel.added.filter((mascot) => mascot.id !== id) };
      await change(panel.settings.mascot === id ? { mascot: "benim" } : {});
    },
  };
}
