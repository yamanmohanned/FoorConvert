import { Combine, MousePointer2, Hand, Minus, Ruler, Scissors, SplitSquareHorizontal, ArrowRightToLine, Square } from "lucide-react";
import type { ReactNode } from "react";

import { formatChord, type ToolId } from "../lib/shortcuts";
import { formatNumber, fromDisplay, unitLabel } from "../lib/units";
import { typicalThickness, useStore } from "../store";
import { openingWidth } from "../viewport/Viewport";
import { IconButton, NumberField } from "./ui";

// Architectural symbols for the drawing tools.
const glyph = (path: ReactNode) => (
  <svg width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden>
    {path}
  </svg>
);
const WALL = glyph(<path d="M1.5 6.5h15M1.5 11.5h15M3 11.5l3-5M7.5 11.5l3-5M12 11.5l3-5" />);
const DOOR = glyph(<path d="M3 16V3a13 13 0 0 1 13 13M1 16h2M16 16h1" />);
const WINDOW = glyph(<path d="M1 6h16M1 9h16M1 12h16M1 4v10M17 4v10" />);
const OPENING = glyph(<path d="M1 6h4v6H1M17 6h-4v6h4M5 9h8" strokeDasharray="none" />);
const COLUMN = glyph(<path d="M4 4h10v10H4zM4 4l10 10M14 4L4 14" />);

export const TOOLS: { id: ToolId; label: string; icon: ReactNode; hint: string }[][] = [
  [
    { id: "select", label: "Select", icon: <MousePointer2 size={17} />, hint: "Click to select, drag to move. Drag over empty space to select a region." },
    { id: "pan", label: "Pan", icon: <Hand size={17} />, hint: "Drag to pan. Space or the middle button also pan in every tool." },
  ],
  [
    { id: "wall", label: "Draw wall", icon: WALL, hint: "Click the start, then each corner. Shift locks to 45°. Esc ends the chain." },
    { id: "line", label: "Draw line", icon: <Minus size={17} />, hint: "Click the start, then the end. Shift locks to 45°." },
    { id: "column", label: "Add column", icon: COLUMN, hint: "Click the column centre." },
    { id: "door", label: "Insert door", icon: DOOR, hint: "Point at a wall and click." },
    { id: "window", label: "Insert window", icon: WINDOW, hint: "Point at a wall and click." },
    { id: "opening", label: "Insert opening", icon: OPENING, hint: "Point at a wall and click." },
  ],
  [
    { id: "split", label: "Split", icon: <SplitSquareHorizontal size={17} />, hint: "Click a wall or line at the cut point." },
    { id: "trim", label: "Trim", icon: <Scissors size={17} />, hint: "Click the cutting object, then the part to remove." },
    { id: "extend", label: "Extend", icon: <ArrowRightToLine size={17} />, hint: "Click the target, then the object to lengthen." },
    { id: "join", label: "Join", icon: <Combine size={17} />, hint: "Click two walls or lines that lie on one line." },
  ],
  [
    { id: "measure", label: "Measure distance", icon: <Ruler size={17} />, hint: "Click two points." },
    { id: "area", label: "Measure area", icon: <Square size={17} />, hint: "Click a room, or outline an area and double-click to close it." },
    { id: "calibrate", label: "Set scale", icon: glyph(<path d="M2 5v8M16 5v8M2 9h14M5 7l-3 2 3 2M13 7l3 2-3 2" />), hint: "Click both ends of a length you know." },
  ],
];

export function ToolRail() {
  const tool = useStore((s) => s.tool);
  const shortcuts = useStore((s) => s.shortcuts);
  const setTool = useStore((s) => s.setTool);
  return (
    <nav className="toolrail" aria-label="Drawing tools">
      {TOOLS.map((group, i) => (
        <div key={i}>
          {group.map((t) => (
            <IconButton
              key={t.id}
              label={t.label}
              keys={formatChord(shortcuts[`tool.${t.id}`])}
              side="right"
              pressed={tool === t.id}
              data-testid={`tool-${t.id}`}
              onClick={() => setTool(t.id)}
            >
              {t.icon}
            </IconButton>
          ))}
        </div>
      ))}
    </nav>
  );
}

/** Instructions and settings of the active tool. */
export function ToolOptions() {
  const tool = useStore((s) => s.tool);
  const prefs = useStore((s) => s.prefs);
  const doc = useStore((s) => s.doc)!;
  const setPrefs = useStore((s) => s.setPrefs);
  const info = TOOLS.flat().find((t) => t.id === tool)!;
  const mm = doc.mm_per_unit;
  const unit = doc.display_unit;
  const thickness = prefs.wallThickness ?? typicalThickness(doc);
  const lengthField = (label: string, value: number, set: (v: number) => void) => (
    <NumberField
      label={label}
      value={formatNumber(value, mm, unit)}
      suffix={unitLabel(mm, unit)}
      onCommit={(v) => v > 0 && set(fromDisplay(v, mm, unit))}
    />
  );

  return (
    <div className="tool-options">
      <strong>{info.label}</strong>
      <span>{info.hint}</span>
      {tool === "wall" && lengthField("Thickness", thickness, (v) => setPrefs({ wallThickness: v }))}
      {(tool === "door" || tool === "opening") &&
        lengthField("Width", prefs.doorWidth ?? openingWidth("door", mm, thickness), (v) => setPrefs({ doorWidth: v }))}
      {tool === "window" &&
        lengthField("Width", prefs.windowWidth ?? openingWidth("window", mm, thickness), (v) => setPrefs({ windowWidth: v }))}
    </div>
  );
}
