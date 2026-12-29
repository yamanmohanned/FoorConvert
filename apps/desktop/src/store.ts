// Interface state. The document itself always comes from the core: every edit
// is a command, and the reply replaces what is shown.

import { create } from "zustand";

import { backend } from "./backend";
import { DEFAULT_SHORTCUTS, type ActionId, type ToolId } from "./lib/shortcuts";
import type { SnapSettings } from "./lib/snap";
import type {
  AppState,
  Command,
  ConvertOptions,
  DocumentView,
  Entity,
  ExportFormat,
  ExportOptions,
  License,
  Point,
  RecentProject,
  Recovery,
  SourceSummary,
} from "./types";

export type ViewMode = "overlay" | "split" | "vector";
export type Theme = "dark" | "light";
export type DialogId = "calibrate" | "export" | "activate" | "recovery" | "shortcuts" | null;

export interface Toast {
  id: number;
  tone: "info" | "error";
  text: string;
}

export const DEFAULT_CONVERT: ConvertOptions = {
  page: 0,
  dpi: 200,
  preprocess: {
    quarter_turns: 0,
    perspective: null,
    rotation_deg: 0,
    auto_deskew: true,
    crop: null,
    normalize_background: true,
    enhance_contrast: false,
    denoise: false,
    threshold: { method: "auto" },
    min_component_px: 6,
    close_gaps_px: 0,
    remove_light_background: null,
    correct_photo: true,
    fill_hatching: true,
  },
  detect_rooms: true,
  orthogonalize: true,
  keep_unclassified: true,
  use_vectors: true,
  read_text: true,
};

function stored<T>(key: string, fallback: T): T {
  try {
    const text = localStorage.getItem(`floorconvert.${key}`);
    return text ? { ...(typeof fallback === "object" ? fallback : {}), ...JSON.parse(text) } : fallback;
  } catch {
    return fallback;
  }
}

function remember(key: string, value: unknown) {
  try {
    localStorage.setItem(`floorconvert.${key}`, JSON.stringify(value));
  } catch {
    // Storage may be unavailable; preferences then last for this run only.
  }
}

interface Preferences {
  theme: Theme;
  viewMode: ViewMode;
  sourceOpacity: number;
  snap: SnapSettings;
  wallThickness: number | null;
  doorWidth: number | null;
  windowWidth: number | null;
  layersOpen: boolean;
  inspectorOpen: boolean;
  layersWidth: number;
  inspectorWidth: number;
}

const DEFAULT_PREFERENCES: Preferences = {
  theme: "dark",
  viewMode: "overlay",
  sourceOpacity: 0.55,
  snap: { endpoint: true, midpoint: true, intersection: true, nearest: true, grid: false, gridSize: 25 },
  wallThickness: null,
  doorWidth: null,
  windowWidth: null,
  layersOpen: true,
  inspectorOpen: true,
  layersWidth: 200,
  inspectorWidth: 280,
};

export interface Store {
  ready: boolean;
  source: SourceSummary | null;
  doc: DocumentView | null;
  license: License | null;
  recent: RecentProject[];
  version: string;
  imageUrl: string | null;
  /** Set when the user returns to preparation with a document open. */
  preparing: boolean;
  options: ConvertOptions;
  progress: { stage: string; fraction: number } | null;
  busy: string | null;

  selection: number[];
  hover: number | null;
  tool: ToolId;
  prefs: Preferences;
  shortcuts: Record<ActionId, string>;
  dialog: DialogId;
  toasts: Toast[];
  recoveries: Recovery[];
  cursor: Point | null;
  snapLabel: string;
  zoom: number;
  /** Points picked by the current tool, shared with dialogs. */
  picks: Point[];
  /** Increment to ask the viewport to show a region. */
  focus: { n: number; point: Point | null };

  init(): Promise<void>;
  adopt(state: AppState): Promise<void>;
  importFile(name?: string, data?: Uint8Array): Promise<void>;
  openProject(): Promise<void>;
  openRecent(path: string): Promise<void>;
  saveProject(saveAs: boolean): Promise<void>;
  exportFile(format: ExportFormat, options: ExportOptions): Promise<boolean>;
  convert(): Promise<void>;
  cancel(): Promise<void>;
  run(command: Command): Promise<number[] | null>;
  undo(): Promise<void>;
  redo(): Promise<void>;
  select(ids: number[], additive?: boolean): void;
  setTool(tool: ToolId): void;
  setPrefs(change: Partial<Preferences>): void;
  setShortcuts(shortcuts: Record<ActionId, string>): void;
  setDialog(dialog: DialogId): void;
  toast(tone: Toast["tone"], text: string): void;
  dismissToast(id: number): void;
  set(change: Partial<Store>): void;
  focusOn(point: Point | null): void;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
let toastId = 0;

export const useStore = create<Store>()((set, get) => {
  /** Run an action, showing its failure instead of losing it. */
  async function attempt<T>(label: string | null, work: () => Promise<T>): Promise<T | null> {
    if (label) set({ busy: label });
    try {
      return await work();
    } catch (e) {
      get().toast("error", message(e));
      return null;
    } finally {
      if (label) set({ busy: null });
    }
  }

  async function loadImage(hasDocument: boolean) {
    const previous = get().imageUrl;
    let imageUrl: string | null = null;
    if (hasDocument) {
      const bytes = await backend.bytes("working_image");
      imageUrl = URL.createObjectURL(new Blob([bytes as BlobPart], { type: "image/png" }));
    }
    set({ imageUrl });
    if (previous) URL.revokeObjectURL(previous);
  }

  /** Selection never refers to entities that no longer exist. */
  function withDocument(doc: DocumentView | null): Partial<Store> {
    const ids = new Set(doc?.entities.map((e) => e.id));
    return { doc, selection: get().selection.filter((id) => ids.has(id)), hover: null };
  }

  const showProject = async (state: AppState) => {
    await get().adopt(state);
    set({ preparing: false, tool: "select" });
    get().focusOn(null);
    if (state.recovered_from_backup) {
      get().toast("info", `The file was damaged. The backup copy was opened: ${state.recovered_from_backup}`);
    }
  };

  return {
    ready: false,
    source: null,
    doc: null,
    license: null,
    recent: [],
    version: "",
    imageUrl: null,
    preparing: false,
    options: DEFAULT_CONVERT,
    progress: null,
    busy: null,
    selection: [],
    hover: null,
    tool: "select",
    prefs: stored("preferences", DEFAULT_PREFERENCES),
    shortcuts: stored("shortcuts", DEFAULT_SHORTCUTS),
    dialog: null,
    toasts: [],
    recoveries: [],
    cursor: null,
    snapLabel: "",
    zoom: 1,
    picks: [],
    focus: { n: 0, point: null },

    async init() {
      await attempt(null, async () => {
        await get().adopt(await backend.call<AppState>("state"));
        const recoveries = await backend.call<Recovery[]>("recoveries");
        set({ recoveries, dialog: recoveries.length ? "recovery" : null });
      });
      set({ ready: true });
    },

    async adopt(state) {
      const newSource = state.source?.file_name !== get().source?.file_name || !state.document;
      set({
        source: state.source,
        license: state.license,
        recent: state.recent,
        version: state.version,
        ...withDocument(state.document),
        ...(newSource ? { selection: [], picks: [], preparing: false } : {}),
      });
      await loadImage(!!state.document);
    },

    async importFile(name, data) {
      await attempt("Reading file", async () => {
        const state = name && data ? await backend.importBytes(name, data) : await backend.pickAndImport();
        if (!state) return;
        const source = state.source;
        const vector = source?.pages.findIndex((p) => p.kind === "vector" || p.kind === "mixed") ?? -1;
        set({ options: { ...DEFAULT_CONVERT, page: Math.max(0, vector) }, tool: "select" });
        await get().adopt(state);
      });
    },

    async openProject() {
      await attempt("Opening project", async () => {
        const state = await backend.openProject();
        if (state) await showProject(state);
      });
    },

    async openRecent(path) {
      await attempt("Opening project", async () => showProject(await backend.openRecent(path)));
    },

    async saveProject(saveAs) {
      const doc = get().doc;
      if (!doc) return;
      await attempt("Saving", async () => {
        const state = await backend.saveProject(saveAs, doc.name);
        if (!state) return;
        set({ license: state.license, recent: state.recent, ...withDocument(state.document) });
        get().toast("info", "Project saved");
      });
    },

    async exportFile(format, options) {
      const name = get().doc?.name ?? "floor-plan";
      const done = await attempt("Exporting", () => backend.exportFile(format, options, name));
      if (done) get().toast("info", `Exported ${done}`);
      return done != null;
    },

    async convert() {
      set({ progress: { stage: "Starting", fraction: 0 }, selection: [] });
      const timer = setInterval(async () => {
        const p = await backend.call<{ running: boolean; stage: string; fraction: number }>("progress");
        if (p.running && get().progress) set({ progress: p });
      }, 250);
      try {
        const state = await backend.call<AppState>("convert", { options: get().options });
        await get().adopt(state);
        set({ preparing: false, tool: "select" });
        get().focusOn(null);
      } catch (e) {
        get().toast("error", message(e));
      } finally {
        clearInterval(timer);
        set({ progress: null });
      }
    },

    async cancel() {
      await attempt(null, () => backend.call("cancel"));
    },

    async run(command) {
      return attempt(null, async () => {
        const reply = await backend.call<{ outcome: { created: number[] }; document: DocumentView }>("execute", {
          command,
        });
        set(withDocument(reply.document));
        return reply.outcome.created;
      });
    },

    async undo() {
      await attempt(null, async () => set(withDocument((await backend.call<AppState>("undo")).document)));
    },

    async redo() {
      await attempt(null, async () => set(withDocument((await backend.call<AppState>("redo")).document)));
    },

    select(ids, additive = false) {
      if (!additive) return set({ selection: ids });
      const next = new Set(get().selection);
      for (const id of ids) next.has(id) ? next.delete(id) : next.add(id);
      set({ selection: [...next] });
    },

    setTool(tool) {
      set({ tool, picks: [] });
    },

    setPrefs(change) {
      const prefs = { ...get().prefs, ...change };
      remember("preferences", prefs);
      set({ prefs });
    },

    setShortcuts(shortcuts) {
      remember("shortcuts", shortcuts);
      set({ shortcuts });
    },

    setDialog(dialog) {
      set({ dialog });
    },

    toast(tone, text) {
      const id = ++toastId;
      set({ toasts: [...get().toasts.slice(-2), { id, tone, text }] });
      setTimeout(() => get().dismissToast(id), tone === "error" ? 8000 : 3500);
    },

    dismissToast(id) {
      set({ toasts: get().toasts.filter((t) => t.id !== id) });
    },

    set(change) {
      set(change);
    },

    focusOn(point) {
      set({ focus: { n: get().focus.n + 1, point } });
    },
  };
});

export function selectedEntities(doc: DocumentView | null, selection: number[]): Entity[] {
  const ids = new Set(selection);
  return doc?.entities.filter((e) => ids.has(e.id)) ?? [];
}

/** The most common wall thickness, the default for new walls. */
export function typicalThickness(doc: DocumentView | null): number {
  const values = (doc?.entities ?? []).flatMap((e) => (e.data.kind === "wall" ? [e.data.thickness] : []));
  values.sort((a, b) => a - b);
  return values[values.length >> 1] ?? 10;
}
