// Picking and object snapping in plan coordinates (y up). Pure functions.

import type { Entity, Point, Polygon, Shape } from "../types";

export const sub = (a: Point, b: Point): Point => ({ x: a.x - b.x, y: a.y - b.y });
export const add = (a: Point, b: Point): Point => ({ x: a.x + b.x, y: a.y + b.y });
export const scale = (a: Point, k: number): Point => ({ x: a.x * k, y: a.y * k });
export const distance = (a: Point, b: Point): number => Math.hypot(a.x - b.x, a.y - b.y);

export function projectOnSegment(p: Point, a: Point, b: Point): Point {
  const d = sub(b, a);
  const len2 = d.x * d.x + d.y * d.y;
  if (len2 === 0) return a;
  const t = Math.min(1, Math.max(0, ((p.x - a.x) * d.x + (p.y - a.y) * d.y) / len2));
  return add(a, scale(d, t));
}

export function segmentIntersection(a: Point, b: Point, c: Point, d: Point): Point | null {
  const r = sub(b, a);
  const s = sub(d, c);
  const den = r.x * s.y - r.y * s.x;
  if (Math.abs(den) < 1e-9) return null;
  const t = ((c.x - a.x) * s.y - (c.y - a.y) * s.x) / den;
  const u = ((c.x - a.x) * r.y - (c.y - a.y) * r.x) / den;
  const eps = 1e-6;
  return t >= -eps && t <= 1 + eps && u >= -eps && u <= 1 + eps ? add(a, scale(r, t)) : null;
}

export function arcPoints(center: Point, radius: number, start: number, sweep: number): Point[] {
  const n = Math.max(2, Math.ceil(Math.abs(sweep) / (Math.PI / 24)));
  return Array.from({ length: n + 1 }, (_, i) => {
    const a = start + (sweep * i) / n;
    return { x: center.x + radius * Math.cos(a), y: center.y + radius * Math.sin(a) };
  });
}

/** Leaf and swing of a door block, mirroring the exporter's block definition. */
export function doorPath(s: Extract<Shape, { t: "door" }>): { leaf: [Point, Point]; swing: Point[] } {
  const open = (s.open_deg * Math.PI) / 180;
  const tipAngle = s.mirrored ? s.angle - open : s.angle + open;
  const tip = add(s.hinge, { x: s.width * Math.cos(tipAngle), y: s.width * Math.sin(tipAngle) });
  const swing = arcPoints(s.hinge, s.width, s.mirrored ? tipAngle : s.angle, open);
  return { leaf: [s.hinge, tip], swing };
}

export function dimensionPath(s: Extract<Shape, { t: "dimension" }>) {
  const d = sub(s.p2, s.p1);
  const len = Math.hypot(d.x, d.y) || 1;
  const n = { x: (-d.y / len) * s.offset, y: (d.x / len) * s.offset };
  return { a: add(s.p1, n), b: add(s.p2, n) };
}

/** Polylines that draw a shape, used for both rendering and picking. */
export function strokes(shape: Shape): Point[][] {
  switch (shape.t) {
    case "line":
      return [[shape.a, shape.b]];
    case "polyline":
      return [shape.closed ? [...shape.points, shape.points[0]] : shape.points];
    case "arc":
      return [arcPoints(shape.center, shape.radius, shape.start, shape.sweep)];
    case "circle":
      return [arcPoints(shape.center, shape.radius, 0, Math.PI * 2)];
    case "door": {
      const { leaf, swing } = doorPath(shape);
      return [leaf, swing];
    }
    case "dimension": {
      const { a, b } = dimensionPath(shape);
      return [[a, b], [shape.p1, a], [shape.p2, b]];
    }
    case "text":
      return [];
  }
}

export function pointInRing(p: Point, ring: Point[]): boolean {
  let inside = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const a = ring[i];
    const b = ring[j];
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}

export const inPolygon = (p: Point, poly: Polygon) =>
  pointInRing(p, poly.outer) && !poly.holes.some((h) => pointInRing(p, h));

function distanceToStrokes(p: Point, lines: Point[][]): number {
  let best = Infinity;
  for (const line of lines) {
    for (let i = 0; i + 1 < line.length; i++) {
      best = Math.min(best, distance(p, projectOnSegment(p, line[i], line[i + 1])));
    }
  }
  return best;
}

/** Distance from a point to an entity; walls and openings count their body. */
export function distanceToEntity(p: Point, e: Entity): number {
  const d = e.data;
  if (d.kind === "opening" || d.kind === "window" || d.kind === "door") {
    const span = d.kind === "door" ? d.door : d.span;
    const onSpan = distance(p, projectOnSegment(p, span.a, span.b)) - span.thickness / 2;
    return Math.max(0, Math.min(onSpan, distanceToStrokes(p, e.shapes.flatMap(strokes))));
  }
  const line = distanceToStrokes(p, e.shapes.flatMap(strokes));
  if (d.kind === "wall") return Math.max(0, line - d.thickness / 2);
  if (d.kind === "text") return distance(p, d.anchor) - d.height;
  return line;
}

// Smaller objects win over the larger ones they sit on.
const PICK_ORDER: Partial<Record<Entity["kind"], number>> = {
  door: 0,
  window: 0,
  opening: 0,
  text: 1,
  column: 1,
  wall: 3,
  room: 5,
};

export function pick(p: Point, entities: Entity[], tolerance: number): Entity | null {
  let best: Entity | null = null;
  let bestScore = Infinity;
  for (const e of entities) {
    const b = e.bbox;
    const margin = tolerance + (e.data.kind === "wall" ? e.data.thickness : (e.width ?? 0));
    if (b && (p.x < b.min.x - margin || p.x > b.max.x + margin || p.y < b.min.y - margin || p.y > b.max.y + margin))
      continue;
    let d = distanceToEntity(p, e);
    // A click inside a room selects it when nothing closer is hit.
    if (e.data.kind === "room" && d > tolerance && inPolygon(p, e.data.outline)) d = tolerance;
    if (d > tolerance) continue;
    const score = (PICK_ORDER[e.kind] ?? 2) * 1e6 + d;
    if (score < bestScore) {
      best = e;
      bestScore = score;
    }
  }
  return best;
}

/** Entities wholly inside the box, or merely touching it when `crossing`. */
export function pickBox(a: Point, b: Point, entities: Entity[], crossing: boolean): number[] {
  const min = { x: Math.min(a.x, b.x), y: Math.min(a.y, b.y) };
  const max = { x: Math.max(a.x, b.x), y: Math.max(a.y, b.y) };
  return entities
    .filter((e) => {
      const box = e.bbox;
      if (!box) return false;
      const inside = box.min.x >= min.x && box.min.y >= min.y && box.max.x <= max.x && box.max.y <= max.y;
      if (inside || !crossing) return inside;
      return box.min.x <= max.x && box.max.x >= min.x && box.min.y <= max.y && box.max.y >= min.y;
    })
    .map((e) => e.id);
}

export interface SnapSettings {
  endpoint: boolean;
  midpoint: boolean;
  intersection: boolean;
  nearest: boolean;
  grid: boolean;
  /** Grid spacing in plan units. */
  gridSize: number;
}

export type SnapKind = "endpoint" | "midpoint" | "intersection" | "nearest" | "grid" | "none";

export interface SnapResult {
  point: Point;
  kind: SnapKind;
}

/** Straight reference segments of an entity: wall axes, lines and spans. */
export function snapSegments(e: Entity): [Point, Point][] {
  const d = e.data;
  switch (d.kind) {
    case "wall":
      return d.axis.type === "line" ? [[d.axis.a, d.axis.b]] : [];
    case "line":
      return [[d.a, d.b]];
    case "door":
      return [[d.door.a, d.door.b]];
    case "window":
    case "opening":
      return [[d.span.a, d.span.b]];
    case "polyline":
    case "unknown":
    case "column":
    case "room":
    case "stair":
      return e.shapes.flatMap(strokes).flatMap((l) => l.slice(1).map((p, i): [Point, Point] => [l[i], p]));
    default:
      return [];
  }
}

export function snap(p: Point, entities: Entity[], tolerance: number, settings: SnapSettings): SnapResult {
  const near: [Point, Point][] = [];
  for (const e of entities) {
    const b = e.bbox;
    if (
      b &&
      (p.x < b.min.x - tolerance || p.x > b.max.x + tolerance || p.y < b.min.y - tolerance || p.y > b.max.y + tolerance)
    )
      continue;
    for (const s of snapSegments(e)) {
      if (distance(p, projectOnSegment(p, s[0], s[1])) <= tolerance) near.push(s);
    }
  }
  let best: SnapResult | null = null;
  let bestDistance = tolerance;
  const consider = (point: Point, kind: SnapKind) => {
    const d = distance(p, point);
    // A later, weaker snap type only wins when it is strictly closer.
    if (best ? d < bestDistance : d <= bestDistance) {
      best = { point, kind };
      bestDistance = d;
    }
  };
  // Stronger snap types are tried first and keep priority over weaker ones.
  if (settings.endpoint) near.forEach(([a, b]) => (consider(a, "endpoint"), consider(b, "endpoint")));
  if (best) return best;
  if (settings.intersection) {
    for (let i = 0; i < near.length; i++)
      for (let j = i + 1; j < near.length; j++) {
        const x = segmentIntersection(near[i][0], near[i][1], near[j][0], near[j][1]);
        if (x) consider(x, "intersection");
      }
  }
  if (settings.midpoint) near.forEach(([a, b]) => consider({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }, "midpoint"));
  if (best) return best;
  if (settings.nearest) near.forEach(([a, b]) => consider(projectOnSegment(p, a, b), "nearest"));
  if (best) return best;
  if (settings.grid && settings.gridSize > 0) {
    const g = settings.gridSize;
    return { point: { x: Math.round(p.x / g) * g, y: Math.round(p.y / g) * g }, kind: "grid" };
  }
  return { point: p, kind: "none" };
}

/** Constrain `p` to the nearest 45° direction from `origin`. */
export function constrainAngle(origin: Point, p: Point): Point {
  const d = sub(p, origin);
  const step = Math.PI / 4;
  const angle = Math.round(Math.atan2(d.y, d.x) / step) * step;
  const len = d.x * Math.cos(angle) + d.y * Math.sin(angle);
  return add(origin, { x: len * Math.cos(angle), y: len * Math.sin(angle) });
}

export function ringArea(ring: Point[]): number {
  let sum = 0;
  for (let i = 0; i < ring.length; i++) {
    const a = ring[i];
    const b = ring[(i + 1) % ring.length];
    sum += a.x * b.y - b.x * a.y;
  }
  return Math.abs(sum / 2);
}
