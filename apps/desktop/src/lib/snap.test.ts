import { describe, expect, it } from "vitest";

import { toSource } from "../components/PreparePanel";
import type { Entity } from "../types";
import { fit, toPlan, toScreen, zoomAt } from "../viewport/camera";
import { actionFor, chord, DEFAULT_SHORTCUTS } from "./shortcuts";
import { constrainAngle, doorPath, pick, pickBox, ringArea, snap, type SnapSettings } from "./snap";
import { formatArea, formatLength, fromDisplay, niceScale, toDisplay } from "./units";

function entity(id: number, data: Entity["data"], shapes: Entity["shapes"], box: [number, number, number, number]): Entity {
  return {
    id,
    kind: data.kind,
    layer: "0",
    confidence: null,
    review: "unreviewed",
    user_modified: false,
    method: "classical",
    bbox: { min: { x: box[0], y: box[1] }, max: { x: box[2], y: box[3] } },
    shapes,
    data,
    length: null,
    width: null,
    area: null,
  };
}

const line = (id: number, ax: number, ay: number, bx: number, by: number) =>
  entity(
    id,
    { kind: "line", a: { x: ax, y: ay }, b: { x: bx, y: by } },
    [{ t: "line", a: { x: ax, y: ay }, b: { x: bx, y: by } }],
    [Math.min(ax, bx), Math.min(ay, by), Math.max(ax, bx), Math.max(ay, by)],
  );

const all: SnapSettings = { endpoint: true, midpoint: true, intersection: true, nearest: true, grid: false, gridSize: 10 };
const cross = [line(1, 0, 0, 100, 0), line(2, 30, -50, 30, 50)];

describe("object snap", () => {
  it("prefers end points over intersections, midpoints and nearest points", () => {
    expect(snap({ x: 98, y: 1 }, cross, 5, all)).toEqual({ point: { x: 100, y: 0 }, kind: "endpoint" });
    expect(snap({ x: 31, y: 2 }, cross, 5, all)).toEqual({ point: { x: 30, y: 0 }, kind: "intersection" });
    expect(snap({ x: 51, y: 1 }, cross, 5, all)).toEqual({ point: { x: 50, y: 0 }, kind: "midpoint" });
    expect(snap({ x: 70, y: 3 }, cross, 5, all)).toEqual({ point: { x: 70, y: 0 }, kind: "nearest" });
  });

  it("leaves the point alone out of reach, or snaps it to the grid", () => {
    expect(snap({ x: 70, y: 30 }, cross, 5, all).kind).toBe("none");
    expect(snap({ x: 72, y: 33 }, cross, 1, { ...all, grid: true })).toEqual({ point: { x: 70, y: 30 }, kind: "grid" });
  });

  it("constrains to 45 degree directions", () => {
    const p = constrainAngle({ x: 0, y: 0 }, { x: 10, y: 0.5 });
    expect(p.y).toBeCloseTo(0);
    expect(p.x).toBeCloseTo(10);
  });
});

describe("picking", () => {
  it("picks the nearest entity within tolerance", () => {
    expect(pick({ x: 80, y: 2 }, cross, 4)?.id).toBe(1);
    expect(pick({ x: 80, y: 20 }, cross, 4)).toBeNull();
  });

  it("distinguishes window and crossing box selection", () => {
    expect(pickBox({ x: -5, y: -5 }, { x: 40, y: 60 }, cross, false)).toEqual([]);
    expect(pickBox({ x: -5, y: -55 }, { x: 40, y: 60 }, cross, false)).toEqual([2]);
    expect(pickBox({ x: 40, y: 60 }, { x: -5, y: -5 }, cross, true)).toEqual([1, 2]);
  });
});

describe("display geometry", () => {
  it("draws a door swing from the closed to the open leaf", () => {
    const door = { t: "door" as const, hinge: { x: 0, y: 0 }, width: 10, angle: 0, mirrored: false, open_deg: 90 };
    const { leaf, swing } = doorPath(door);
    expect(leaf[1].y).toBeCloseTo(10);
    expect(swing[0].x).toBeCloseTo(10);
    expect(doorPath({ ...door, mirrored: true }).leaf[1].y).toBeCloseTo(-10);
  });

  it("measures a polygon", () => {
    expect(ringArea([{ x: 0, y: 0 }, { x: 4, y: 0 }, { x: 4, y: 3 }, { x: 0, y: 3 }])).toBe(12);
  });
});

describe("units", () => {
  it("converts both ways and formats in pixels when uncalibrated", () => {
    expect(toDisplay(100, 10, "m")).toBeCloseTo(1);
    expect(fromDisplay(1, 10, "m")).toBeCloseTo(100);
    expect(formatLength(12.34, null, "m")).toBe("12.3 px");
    expect(formatArea(10_000, 10, "mm")).toBe("1.00 m²");
  });

  it("chooses round scale bar lengths", () => {
    expect(niceScale(160, 0.1)).toEqual({ units: 1000, px: 100 });
    expect(niceScale(160, 1.3).units).toBe(100);
  });
});

describe("camera", () => {
  const camera = { zoom: 2, x: 10, y: 20 };

  it("round trips between plan and screen", () => {
    const p = { x: 37, y: 91 };
    expect(toPlan(camera, toScreen(camera, p, 500), 500)).toEqual(p);
  });

  it("keeps the point under the cursor fixed while zooming", () => {
    const at = { x: 300, y: 200 };
    const before = toPlan(camera, at, 500);
    const after = toPlan(zoomAt(camera, at, 1.7), at, 500);
    expect(after.x).toBeCloseTo(before.x);
    expect(after.y).toBeCloseTo(before.y);
  });

  it("fits and centres a sheet", () => {
    const c = fit(1000, 600, [2000, 1000], 0);
    expect(c.zoom).toBe(0.5);
    expect(c.y).toBe(50);
  });
});

describe("input", () => {
  it("maps key chords to actions", () => {
    const event = { key: "Z", ctrlKey: true, metaKey: false, shiftKey: true, altKey: false };
    expect(actionFor(chord(event)!, DEFAULT_SHORTCUTS)).toBe("redo");
    expect(chord({ ...event, key: "Shift" })).toBeNull();
  });

  it("has no two actions on one default chord", () => {
    const chords = Object.values(DEFAULT_SHORTCUTS);
    expect(new Set(chords).size).toBe(chords.length);
  });

  it("maps corners picked on a rotated preview back to the source", () => {
    // A 100 × 60 source turned once clockwise: (x, y) appears at (60 − y, x).
    expect(toSource({ x: 50, y: 30 }, 1, 60, 100)).toEqual({ x: 30, y: 10 });
    // Turned three times: (x, y) appears at (y, 100 − x).
    expect(toSource({ x: 10, y: 70 }, 3, 60, 100)).toEqual({ x: 30, y: 10 });
    expect(toSource({ x: 70, y: 50 }, 2, 100, 60)).toEqual({ x: 30, y: 10 });
  });
});
