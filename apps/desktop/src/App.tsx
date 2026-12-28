import { X } from "lucide-react";
import { Tooltip } from "radix-ui";
import { type CSSProperties, useEffect, useLayoutEffect, useState } from "react";

import { backend } from "./backend";
import { Dialogs } from "./components/Dialogs";
import { Inspector, rotateSelection } from "./components/Inspector";
import { IssuesPanel } from "./components/IssuesPanel";
import { LayersPanel } from "./components/LayersPanel";
import { PreparePanel } from "./components/PreparePanel";
import { Splitter } from "./components/Splitter";
import { StatusBar } from "./components/StatusBar";
import { ToolOptions, ToolRail } from "./components/ToolRail";
import { TopBar } from "./components/TopBar";
import { Welcome } from "./components/Welcome";
import { actionFor, chord, type ActionId, type ToolId } from "./lib/shortcuts";
import { selectedEntities, useStore } from "./store";
import { Viewport } from "./viewport/Viewport";

const AUTOSAVE_MS = 30_000;

function perform(action: ActionId) {
  const s = useStore.getState();
  const editing = !!s.doc && !s.preparing && !s.progress;
  if (action === "open") return void s.openProject();
  if (action === "import") return void s.importFile();
  if (!editing) return;
  if (action.startsWith("tool.")) return s.setTool(action.slice(5) as ToolId);
  const selected = selectedEntities(s.doc, s.selection);
  switch (action) {
    case "undo":
      return void s.undo();
    case "redo":
      return void s.redo();
    case "save":
      return void s.saveProject(false);
    case "export":
      return s.setDialog("export");
    case "delete":
      return void (s.selection.length && s.run({ type: "delete", ids: s.selection }));
    case "fit":
      return s.focusOn(null);
    case "selectAll": {
      const hidden = new Set(s.doc!.layers.filter((l) => !l.visible || l.locked).map((l) => l.name));
      return s.select(s.doc!.entities.filter((e) => !hidden.has(e.layer)).map((e) => e.id));
    }
    case "rotate90":
      return rotateSelection(selected, 90);
    case "confirm":
      return void (s.selection.length && s.run({ type: "set_review", ids: s.selection, state: "confirmed" }));
  }
}

function useGlobalInput(setDropping: (v: boolean) => void) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest("input, textarea, select, [role=dialog]")) return;
      const s = useStore.getState();
      if (e.key === "Escape") {
        if (s.picks.length) return s.set({ picks: [] });
        if (s.tool !== "select") return s.setTool("select");
        return s.select([]);
      }
      const c = chord(e);
      if (!c) return;
      // Ctrl+Y is the other conventional redo.
      const action = c === "ctrl+y" ? "redo" : actionFor(c, s.shortcuts);
      // Enter on a focused button must keep activating that button.
      if (!action || (c === "enter" && target.closest("button"))) return;
      e.preventDefault();
      perform(action);
    };
    const onPaste = async (e: ClipboardEvent) => {
      const file = [...(e.clipboardData?.files ?? [])][0];
      if (!file) return;
      const name = file.name && file.name !== "image.png" ? file.name : "pasted-plan.png";
      await useStore.getState().importFile(name, new Uint8Array(await file.arrayBuffer()));
    };
    const onDragOver = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      setDropping(true);
    };
    const onDragLeave = (e: DragEvent) => !e.relatedTarget && setDropping(false);
    const onDrop = async (e: DragEvent) => {
      e.preventDefault();
      setDropping(false);
      const file = e.dataTransfer?.files[0];
      if (file) await useStore.getState().importFile(file.name, new Uint8Array(await file.arrayBuffer()));
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("paste", onPaste);
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("paste", onPaste);
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("drop", onDrop);
    };
  }, [setDropping]);
}

export function App() {
  const { ready, source, doc, preparing, prefs, toasts, busy } = useStore();
  const [dropping, setDropping] = useState(false);
  useGlobalInput(setDropping);

  useEffect(() => {
    void useStore.getState().init();
    const timer = setInterval(() => void backend.call("autosave").catch(() => {}), AUTOSAVE_MS);
    return () => clearInterval(timer);
  }, []);
  // A layout effect, so that the canvas reads the new colours in its own effect.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = prefs.theme;
  }, [prefs.theme]);

  const editing = !!doc && !preparing;

  return (
    <Tooltip.Provider delayDuration={400}>
      <div className="app" data-ready={ready}>
        <TopBar />
        {editing ? (
          <div className="workspace" style={{ "--layers-width": `${prefs.layersWidth}px`, "--inspector-width": `${prefs.inspectorWidth}px` } as CSSProperties}>
            <ToolRail />
            {prefs.layersOpen && (
              <>
                <LayersPanel />
                <Splitter label="Resize layers panel" pref="layersWidth" panel="left" min={160} max={360} />
              </>
            )}
            <main className="stage">
              <ToolOptions />
              <Viewport />
            </main>
            {prefs.inspectorOpen && (
              <>
                <Splitter label="Resize properties panel" pref="inspectorWidth" panel="right" min={240} max={520} />
                <aside className="panel inspector" aria-label="Properties and findings">
                  <Inspector />
                  <IssuesPanel />
                </aside>
              </>
            )}
          </div>
        ) : source ? (
          <PreparePanel key={source.file_name} />
        ) : (
          <Welcome />
        )}
        <StatusBar />
        <Dialogs />
        {dropping && <div className="dropzone">Drop to import</div>}
        {busy && (
          <div className="busy" role="status">
            {busy}
          </div>
        )}
        <div className="toasts" aria-live="polite">
          {toasts.map((t) => (
            <div key={t.id} className="toast" data-tone={t.tone}>
              <span>{t.text}</span>
              <button type="button" className="icon-button" aria-label="Dismiss" onClick={() => useStore.getState().dismissToast(t.id)}>
                <X size={14} />
              </button>
            </div>
          ))}
        </div>
      </div>
    </Tooltip.Provider>
  );
}
