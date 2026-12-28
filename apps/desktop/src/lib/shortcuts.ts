export type ToolId =
  | "select"
  | "pan"
  | "wall"
  | "line"
  | "column"
  | "door"
  | "window"
  | "opening"
  | "split"
  | "trim"
  | "extend"
  | "join"
  | "measure"
  | "area"
  | "calibrate";

export type ActionId =
  | `tool.${ToolId}`
  | "undo"
  | "redo"
  | "save"
  | "open"
  | "import"
  | "export"
  | "delete"
  | "fit"
  | "selectAll"
  | "rotate90"
  | "confirm";

export const ACTION_LABELS: Record<ActionId, string> = {
  "tool.select": "Select",
  "tool.pan": "Pan",
  "tool.wall": "Draw wall",
  "tool.line": "Draw line",
  "tool.column": "Add column",
  "tool.door": "Insert door",
  "tool.window": "Insert window",
  "tool.opening": "Insert opening",
  "tool.split": "Split",
  "tool.trim": "Trim",
  "tool.extend": "Extend",
  "tool.join": "Join",
  "tool.measure": "Measure distance",
  "tool.area": "Measure area",
  "tool.calibrate": "Set scale",
  undo: "Undo",
  redo: "Redo",
  save: "Save project",
  open: "Open project",
  import: "Import floor plan",
  export: "Export",
  delete: "Delete selection",
  fit: "Zoom to fit",
  selectAll: "Select all",
  rotate90: "Rotate selection 90°",
  confirm: "Mark selection as reviewed",
};

export const DEFAULT_SHORTCUTS: Record<ActionId, string> = {
  "tool.select": "v",
  "tool.pan": "h",
  "tool.wall": "w",
  "tool.line": "l",
  "tool.column": "c",
  "tool.door": "d",
  "tool.window": "n",
  "tool.opening": "o",
  "tool.split": "s",
  "tool.trim": "t",
  "tool.extend": "e",
  "tool.join": "j",
  "tool.measure": "m",
  "tool.area": "a",
  "tool.calibrate": "k",
  undo: "ctrl+z",
  redo: "ctrl+shift+z",
  save: "ctrl+s",
  open: "ctrl+o",
  import: "ctrl+i",
  export: "ctrl+e",
  delete: "delete",
  fit: "f",
  selectAll: "ctrl+a",
  rotate90: "r",
  confirm: "enter",
};

export function chord(e: { key: string; ctrlKey: boolean; metaKey: boolean; shiftKey: boolean; altKey: boolean }) {
  const key = e.key === " " ? "space" : e.key.toLowerCase();
  if (["control", "shift", "alt", "meta"].includes(key)) return null;
  const parts = [];
  if (e.ctrlKey || e.metaKey) parts.push("ctrl");
  if (e.altKey) parts.push("alt");
  if (e.shiftKey) parts.push("shift");
  parts.push(key === "backspace" ? "delete" : key);
  return parts.join("+");
}

export function actionFor(c: string, shortcuts: Record<ActionId, string>): ActionId | null {
  return (Object.keys(shortcuts) as ActionId[]).find((a) => shortcuts[a] === c) ?? null;
}

export function formatChord(c: string): string {
  return c
    .split("+")
    .map((p) => (p.length === 1 ? p.toUpperCase() : p[0].toUpperCase() + p.slice(1)))
    .join("+");
}
