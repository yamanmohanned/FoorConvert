import {
  Download,
  FilePlus2,
  FolderOpen,
  KeyRound,
  Keyboard,
  Layers2,
  Maximize,
  Moon,
  PanelLeft,
  PanelRight,
  Redo2,
  Ruler,
  Save,
  SlidersHorizontal,
  Spline,
  Columns2,
  Sun,
  Undo2,
} from "lucide-react";

import { formatChord } from "../lib/shortcuts";
import { useStore, type ViewMode } from "../store";
import { IconButton, Tip } from "./ui";

export function Wordmark() {
  return (
    <div className="wordmark">
      {/* A wall corner with a door swing: the two marks every floor plan has. */}
      <svg width="22" height="22" viewBox="0 0 22 22" aria-hidden>
        <path d="M3 19V3h16" fill="none" stroke="currentColor" strokeWidth="3" />
        <path d="M8 19A11 11 0 0 1 19 8v11z" fill="none" stroke="var(--geometry)" strokeWidth="1.25" />
      </svg>
      <span>
        <strong>FloorConvert</strong>
        <small>VELQOR</small>
      </span>
    </div>
  );
}

const VIEWS: [ViewMode, string, typeof Layers2][] = [
  ["overlay", "Overlay source and geometry", Layers2],
  ["split", "Show source and geometry side by side", Columns2],
  ["vector", "Show geometry only", Spline],
];

export function TopBar() {
  const { doc, license, prefs, shortcuts, preparing } = useStore();
  const s = useStore.getState();
  const editing = !!doc && !preparing;
  const keys = (id: keyof typeof shortcuts) => formatChord(shortcuts[id]);

  return (
    <header className="topbar">
      <Wordmark />
      <nav aria-label="File">
        <IconButton label="Import floor plan" keys={keys("import")} onClick={() => s.importFile()}>
          <FilePlus2 size={17} />
        </IconButton>
        <IconButton label="Open project" keys={keys("open")} onClick={() => s.openProject()}>
          <FolderOpen size={17} />
        </IconButton>
        <IconButton label="Save project" keys={keys("save")} disabled={!doc} onClick={() => s.saveProject(false)}>
          <Save size={17} />
        </IconButton>
      </nav>
      <nav aria-label="History">
        <IconButton
          label={doc?.undo_label ? `Undo: ${doc.undo_label}` : "Undo"}
          keys={keys("undo")}
          disabled={!editing || !doc?.undo_label}
          onClick={() => s.undo()}
        >
          <Undo2 size={17} />
        </IconButton>
        <IconButton
          label={doc?.redo_label ? `Redo: ${doc.redo_label}` : "Redo"}
          keys={keys("redo")}
          disabled={!editing || !doc?.redo_label}
          onClick={() => s.redo()}
        >
          <Redo2 size={17} />
        </IconButton>
      </nav>

      <div className="title">
        {doc && (
          <>
            <span>{doc.name}</span>
            {doc.dirty && <small>Unsaved</small>}
          </>
        )}
      </div>

      {editing && (
        <>
          <div className="segmented" role="group" aria-label="View">
            {VIEWS.map(([mode, label, Icon]) => (
              <IconButton key={mode} label={label} pressed={prefs.viewMode === mode} onClick={() => s.setPrefs({ viewMode: mode })}>
                <Icon size={16} />
              </IconButton>
            ))}
          </div>
          {prefs.viewMode === "overlay" && (
            <Tip label="Source image opacity">
              <input
                className="opacity"
                type="range"
                min="0"
                max="1"
                step="0.05"
                aria-label="Source image opacity"
                value={prefs.sourceOpacity}
                onChange={(e) => s.setPrefs({ sourceOpacity: Number(e.target.value) })}
              />
            </Tip>
          )}
          <nav aria-label="Document">
            <IconButton label="Zoom to fit" keys={keys("fit")} onClick={() => s.focusOn(null)}>
              <Maximize size={16} />
            </IconButton>
            <IconButton label="Set scale" keys={keys("tool.calibrate")} onClick={() => s.setTool("calibrate")}>
              <Ruler size={16} />
            </IconButton>
            <IconButton label="Change preprocessing and convert again" onClick={() => s.set({ preparing: true })}>
              <SlidersHorizontal size={16} />
            </IconButton>
          </nav>
        </>
      )}

      <nav aria-label="Workspace">
        <IconButton label="Layers panel" pressed={prefs.layersOpen} onClick={() => s.setPrefs({ layersOpen: !prefs.layersOpen })}>
          <PanelLeft size={16} />
        </IconButton>
        <IconButton label="Inspector panel" pressed={prefs.inspectorOpen} onClick={() => s.setPrefs({ inspectorOpen: !prefs.inspectorOpen })}>
          <PanelRight size={16} />
        </IconButton>
        <IconButton label="Keyboard shortcuts" onClick={() => s.setDialog("shortcuts")}>
          <Keyboard size={16} />
        </IconButton>
        <IconButton
          label={prefs.theme === "dark" ? "Use light theme" : "Use dark theme"}
          onClick={() => s.setPrefs({ theme: prefs.theme === "dark" ? "light" : "dark" })}
        >
          {prefs.theme === "dark" ? <Sun size={16} /> : <Moon size={16} />}
        </IconButton>
        <IconButton label="License" onClick={() => s.setDialog("activate")}>
          <KeyRound size={16} />
        </IconButton>
      </nav>

      <button type="button" className="primary" disabled={!editing || license?.entitlements.export === false} onClick={() => s.setDialog("export")}>
        <Download size={15} /> Export
      </button>
    </header>
  );
}
