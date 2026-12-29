// Mirrors of the serialized types of the Rust core (crates/application-core).
// The core is authoritative: the interface never derives geometry it stores.

export interface Point {
  x: number;
  y: number;
}

export interface Segment {
  a: Point;
  b: Point;
}

export interface Polygon {
  outer: Point[];
  holes: Point[][];
}

export interface BBox {
  min: Point;
  max: Point;
}

export type Unit = "mm" | "cm" | "m" | "in" | "ft";
export type ReviewState = "unreviewed" | "confirmed" | "rejected";
export type Hinge = "a" | "b";
export type OpeningType = "door" | "window" | "opening";

export interface HostedSpan extends Segment {
  thickness: number;
  host?: number;
}

export interface Door extends HostedSpan {
  hinge: Hinge;
  swing: number;
  leaves: number;
  open_angle_deg: number;
}

export interface Arc {
  center: Point;
  radius: number;
  start: number;
  sweep: number;
}

export type WallAxis = ({ type: "line" } & Segment) | ({ type: "arc" } & Arc);

export type EntityData =
  | { kind: "line"; a: Point; b: Point }
  | { kind: "polyline" | "unknown"; points: Point[]; closed: boolean }
  | { kind: "arc"; arc: Arc }
  | { kind: "circle"; center: Point; radius: number }
  | { kind: "wall"; axis: WallAxis; thickness: number }
  | { kind: "opening" | "window"; span: HostedSpan }
  | { kind: "door"; door: Door }
  | {
      kind: "column";
      column: { shape: "polygon"; points: Point[] } | { shape: "round"; center: Point; radius: number };
    }
  | { kind: "room"; outline: Polygon; label: string }
  | { kind: "stair"; treads: Segment[] }
  | { kind: "text"; anchor: Point; height: number; rotation_deg: number; content: string }
  | { kind: "dimension"; p1: Point; p2: Point; offset: number; stated_mm: number | null; label: string };

export type Shape =
  | ({ t: "line" } & Segment)
  | { t: "polyline"; points: Point[]; closed: boolean }
  | ({ t: "arc" } & Arc)
  | { t: "circle"; center: Point; radius: number }
  | { t: "text"; anchor: Point; height: number; rotation: number; content: string; centered: boolean }
  | { t: "door"; hinge: Point; width: number; angle: number; mirrored: boolean; open_deg: number }
  | { t: "dimension"; p1: Point; p2: Point; offset: number; label: string; text_height: number };

export interface Entity {
  id: number;
  kind: EntityData["kind"];
  layer: string;
  confidence: number | null;
  review: ReviewState;
  user_modified: boolean;
  method: string;
  bbox: BBox | null;
  shapes: Shape[];
  data: EntityData;
  length: number | null;
  width: number | null;
  area: number | null;
}

export interface Layer {
  name: string;
  aci: number;
  visible: boolean;
  locked: boolean;
}

export type Severity = "error" | "warning" | "info";

export interface Issue {
  key: string;
  rule: string;
  severity: Severity;
  message: string;
  entities: number[];
  location: Point | null;
  decision: "confirmed" | "dismissed" | null;
}

export interface Reference {
  p1: Point;
  p2: Point;
  distance_mm: number;
  kind: "distance" | "drawing_scale" | "confirmed_dimension";
}

export interface DocumentView {
  version: number;
  name: string;
  source: { file_name: string; format: string; page: number; dpi: number | null } | null;
  working_size: [number, number];
  mm_per_unit: number | null;
  calibration_status: "uncalibrated" | "single_reference" | "consistent" | "inconsistent";
  references: Reference[];
  residuals_mm: number[];
  display_unit: Unit;
  layers: Layer[];
  entities: Entity[];
  wall_bodies: Polygon[];
  issues: Issue[];
  summary: { errors: number; warnings: number; infos: number };
  undo_label: string | null;
  redo_label: string | null;
  notes: string[];
  dirty: boolean;
}

export interface PageInfo {
  index: number;
  width_pt: number;
  height_pt: number;
  paths: number;
  images: number;
  glyphs: number;
  kind: "vector" | "raster" | "mixed" | "empty";
}

export interface SourceSummary {
  file_name: string;
  format: "png" | "jpeg" | "tiff" | "bmp" | "pdf";
  size: number;
  pages: PageInfo[];
}

export interface License {
  edition: "trial" | "professional" | "studio";
  licensee: string | null;
  trial_days_left: number | null;
  entitlements: { export: boolean; batch: boolean; seats: number };
  problem: string | null;
}

export interface RecentProject {
  path: string;
  name: string;
  opened: number;
}

export interface AppState {
  source: SourceSummary | null;
  document: DocumentView | null;
  license: License;
  recent: RecentProject[];
  version: string;
  recovered_from_backup?: string | null;
}

export type Threshold =
  | { method: "auto" }
  | { method: "otsu" }
  | { method: "sauvola"; window: number; k: number }
  | { method: "fixed"; level: number };

export interface CropRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PreprocessParams {
  quarter_turns: number;
  perspective: [Point, Point, Point, Point] | null;
  rotation_deg: number;
  auto_deskew: boolean;
  crop: CropRect | null;
  normalize_background: boolean;
  enhance_contrast: boolean;
  denoise: boolean;
  threshold: Threshold;
  min_component_px: number;
  close_gaps_px: number;
  remove_light_background: number | null;
  fill_hatching: boolean;
  correct_photo: boolean;
}

export interface ConvertOptions {
  page: number;
  dpi: number;
  preprocess: PreprocessParams;
  detect_rooms: boolean;
  orthogonalize: boolean;
  keep_unclassified: boolean;
  use_vectors: boolean;
  read_text: boolean;
}

export type ExportFormat = "dxf" | "svg" | "pdf" | "png" | "json" | "csv";

export interface ExportOptions {
  unit: Unit | null;
  include_rooms: boolean;
  include_wall_centerlines: boolean;
  include_dimensions: boolean;
  include_unclassified: boolean;
  include_unreviewed: boolean;
  visible_layers_only: boolean;
}

export interface ExportReport {
  entities_exported: number;
  entities_skipped: number;
  warnings: string[];
  unit: string;
}

export interface Recovery {
  id: string;
  name: string;
  modified: number;
}

export type Command =
  | { type: "add_wall"; a: Point; b: Point; thickness: number }
  | { type: "add_line"; a: Point; b: Point }
  | { type: "add_column"; center: Point; radius: number }
  | { type: "insert_opening"; wall: number; at: Point; width: number; kind: OpeningType }
  | { type: "move"; ids: number[]; dx: number; dy: number }
  | { type: "rotate"; ids: number[]; center: Point; degrees: number }
  | { type: "delete"; ids: number[] }
  | { type: "split"; id: number; at: Point }
  | { type: "join"; a: number; b: number }
  | { type: "trim"; id: number; cutter: number; pick: Point }
  | { type: "extend"; id: number; target: number }
  | { type: "set_endpoint"; id: number; end: "a" | "b"; point: Point; keep_joined: boolean }
  | { type: "set_thickness"; ids: number[]; thickness: number }
  | { type: "set_door"; id: number; hinge: Hinge; swing: number; leaves: number; open_angle_deg: number }
  | { type: "set_opening_width"; id: number; width: number }
  | { type: "set_opening_type"; id: number; kind: OpeningType }
  | { type: "set_label"; id: number; text: string }
  | { type: "lines_to_walls"; ids: number[]; thickness: number }
  | { type: "set_layer"; ids: number[]; layer: string }
  | { type: "set_review"; ids: number[]; state: ReviewState }
  | { type: "set_layer_state"; layer: string; visible: boolean; locked: boolean }
  | {
      type: "calibrate";
      p1: Point;
      p2: Point;
      distance: number;
      unit: Unit;
      replace: boolean;
      kind: Reference["kind"];
    }
  | { type: "clear_calibration" }
  | { type: "set_display_unit"; unit: Unit }
  | { type: "decide_issue"; key: string; decision: "confirmed" | "dismissed" | null };
