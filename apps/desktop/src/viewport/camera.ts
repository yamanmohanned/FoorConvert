// The camera maps sheet coordinates (working image pixels, y down) to screen
// pixels. Plan coordinates used by the core are y up.

import type { Point } from "../types";

export interface Camera {
  zoom: number;
  x: number;
  y: number;
}

export const MIN_ZOOM = 0.02;
export const MAX_ZOOM = 64;

export function toScreen(c: Camera, plan: Point, sheetHeight: number): Point {
  return { x: plan.x * c.zoom + c.x, y: (sheetHeight - plan.y) * c.zoom + c.y };
}

export function toPlan(c: Camera, screen: Point, sheetHeight: number): Point {
  return { x: (screen.x - c.x) / c.zoom, y: sheetHeight - (screen.y - c.y) / c.zoom };
}

export function zoomAt(c: Camera, screen: Point, factor: number): Camera {
  const zoom = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, c.zoom * factor));
  const k = zoom / c.zoom;
  return { zoom, x: screen.x - (screen.x - c.x) * k, y: screen.y - (screen.y - c.y) * k };
}

export function fit(width: number, height: number, sheet: [number, number], margin = 32): Camera {
  const [w, h] = sheet;
  if (!w || !h) return { zoom: 1, x: 0, y: 0 };
  const zoom = Math.min((width - margin * 2) / w, (height - margin * 2) / h);
  const z = Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, zoom));
  return { zoom: z, x: (width - w * z) / 2, y: (height - h * z) / 2 };
}
