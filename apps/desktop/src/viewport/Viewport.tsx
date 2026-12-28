import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";

import { formatArea, formatLength, fromDisplay, niceScale } from "../lib/units";
import {
  add,
  constrainAngle,
  distance,
  pick,
  pickBox,
  projectOnSegment,
  ringArea,
  snap,
  sub,
  type SnapResult,
} from "../lib/snap";
import { selectedEntities, typicalThickness, useStore } from "../store";
import type { Entity, OpeningType, Point } from "../types";
import { fit, toPlan, zoomAt } from "./camera";
import { EMPTY_OVERLAY, Renderer, readPalette, type Overlay, type Palette } from "./renderer";
import { useCamera } from "./useCamera";

type Drag =
  | { type: "pan"; start: Point; x: number; y: number }
  | { type: "box"; from: Point; to: Point; additive: boolean }
  | { type: "move"; from: Point; to: Point; moved: boolean }
  | { type: "end"; id: number; end: "a" | "b"; to: Point };

const PICK_PX = 7;
const SNAP_PX = 10;

/** End points that can be dragged: only a single straight wall or line has them. */
function endpoints(e: Entity | undefined): [Point, Point] | null {
  if (!e) return null;
  if (e.data.kind === "line") return [e.data.a, e.data.b];
  if (e.data.kind === "wall" && e.data.axis.type === "line") return [e.data.axis.a, e.data.axis.b];
  return null;
}

/** Sensible opening widths: real sizes when calibrated, else relative to the walls. */
export function openingWidth(kind: OpeningType, mmPerUnit: number | null, thickness: number): number {
  const mm = kind === "window" ? 1200 : 900;
  return mmPerUnit ? mm / mmPerUnit : thickness * (kind === "window" ? 6 : 4.5);
}

export function Viewport() {
  const host = useRef<HTMLDivElement>(null);
  const root = useRef<HTMLDivElement>(null);
  const renderer = useRef<Renderer | null>(null);
  const [palette, setPalette] = useState<Palette | null>(null);
  const [ready, setReady] = useState(false);
  const drag = useRef<Drag | null>(null);
  const space = useRef(false);
  const [dragging, setDragging] = useState<Drag | null>(null);
  const [pointer, setPointer] = useState<{ raw: Point; snapped: SnapResult; shift: boolean } | null>(null);

  const doc = useStore((s) => s.doc)!;
  const imageUrl = useStore((s) => s.imageUrl);
  const selection = useStore((s) => s.selection);
  const hover = useStore((s) => s.hover);
  const tool = useStore((s) => s.tool);
  const picks = useStore((s) => s.picks);
  const prefs = useStore((s) => s.prefs);
  const focus = useStore((s) => s.focus);
  const { camera, setCamera } = useCamera();
  const sheetHeight = doc.working_size[1];
  const split = prefs.viewMode === "split";

  const visible = useMemo(() => {
    const layers = new Set(doc.layers.filter((l) => l.visible).map((l) => l.name));
    return doc.entities.filter((e) => layers.has(e.layer) && e.review !== "rejected");
  }, [doc]);
  const selectable = useMemo(() => {
    const locked = new Set(doc.layers.filter((l) => l.locked).map((l) => l.name));
    return visible.filter((e) => !locked.has(e.layer));
  }, [visible, doc]);

  useEffect(() => {
    const r = new Renderer();
    renderer.current = r;
    void r.mount(host.current!).then(() => setReady(true));
    const observer = new ResizeObserver(() => r.resize());
    observer.observe(host.current!);
    return () => {
      observer.disconnect();
      r.destroy();
      renderer.current = null;
    };
  }, []);

  useEffect(() => setPalette(readPalette(root.current!)), [prefs.theme]);

  useEffect(() => {
    if (ready && palette) renderer.current?.setDocument(doc, palette);
  }, [doc, palette, ready]);

  useEffect(() => {
    const url = prefs.viewMode === "overlay" ? imageUrl : null;
    if (ready) void renderer.current?.setSource(url, prefs.sourceOpacity, prefs.theme === "dark");
  }, [imageUrl, prefs.viewMode, prefs.sourceOpacity, prefs.theme, ready]);

  useEffect(() => {
    if (ready) renderer.current?.setCamera(camera);
  }, [camera, ready, doc]);

  // Fit on load, or centre on a requested location.
  useEffect(() => {
    const { clientWidth: w, clientHeight: h } = host.current!;
    if (focus.point) {
      const zoom = Math.max(useCamera.getState().camera.zoom, fit(w, h, doc.working_size).zoom * 2.5);
      setCamera({ zoom, x: w / 2 - focus.point.x * zoom, y: h / 2 - (sheetHeight - focus.point.y) * zoom });
    } else {
      setCamera(fit(w, h, doc.working_size));
    }
  }, [focus, doc.working_size[0], doc.working_size[1], split]);

  useEffect(() => useStore.getState().set({ zoom: camera.zoom }), [camera.zoom]);

  const thickness = prefs.wallThickness ?? typicalThickness(doc);
  const tolerance = PICK_PX / camera.zoom;

  const planAt = (e: { clientX: number; clientY: number }): Point => {
    const box = host.current!.getBoundingClientRect();
    return toPlan(camera, { x: e.clientX - box.left, y: e.clientY - box.top }, sheetHeight);
  };

  const snapAt = (raw: Point, shift: boolean, ignore?: number): SnapResult => {
    const candidates = ignore == null ? visible : visible.filter((e) => e.id !== ignore);
    const result = snap(raw, candidates, SNAP_PX / camera.zoom, prefs.snap);
    const origin = picks[picks.length - 1];
    if (shift && origin) return { point: constrainAngle(origin, result.point), kind: "none" };
    return result;
  };

  const byId = (id: number | null) => doc.entities.find((e) => e.id === id) ?? null;
  const single = selection.length === 1 ? (byId(selection[0]) ?? undefined) : undefined;

  /** The straight wall under the pointer and the opening it would receive. */
  const openingAt = (p: Point) => {
    const walls = selectable.filter((e) => e.data.kind === "wall" && e.data.axis.type === "line");
    const wall = pick(p, walls, tolerance);
    if (!wall || wall.data.kind !== "wall" || wall.data.axis.type !== "line") return null;
    const { a, b } = wall.data.axis;
    const kind = tool as OpeningType;
    const preferred = kind === "window" ? prefs.windowWidth : prefs.doorWidth;
    const length = distance(a, b);
    const width = Math.min(preferred ?? openingWidth(kind, doc.mm_per_unit, wall.data.thickness), length);
    const dir = { x: (b.x - a.x) / length, y: (b.y - a.y) / length };
    const along = Math.min(length - width / 2, Math.max(width / 2, distance(a, projectOnSegment(p, a, b))));
    const at = (u: number) => ({ x: a.x + dir.x * u, y: a.y + dir.y * u });
    return { wall, width, at: at(along), from: at(along - width / 2), to: at(along + width / 2) };
  };

  const onPointerDown = async (event: ReactPointerEvent) => {
    const store = useStore.getState();
    host.current!.setPointerCapture(event.pointerId);
    const screen = { x: event.clientX, y: event.clientY };
    if (event.button === 1 || tool === "pan" || space.current) {
      drag.current = { type: "pan", start: screen, x: camera.x, y: camera.y };
      return;
    }
    if (event.button === 2) {
      store.set({ picks: [] });
      return;
    }
    const raw = planAt(event);
    const point = snapAt(raw, event.shiftKey).point;
    const hit = pick(raw, selectable, tolerance);

    switch (tool) {
      case "select": {
        const ends = endpoints(single);
        const index = ends?.findIndex((p) => distance(p, raw) <= tolerance * 1.4) ?? -1;
        if (ends && index >= 0) {
          drag.current = { type: "end", id: single!.id, end: index === 0 ? "a" : "b", to: ends[index] };
        } else if (hit) {
          if (event.shiftKey || event.ctrlKey) store.select([hit.id], true);
          else if (!selection.includes(hit.id)) store.select([hit.id]);
          if (hit.data.kind !== "room") drag.current = { type: "move", from: point, to: point, moved: false };
        } else {
          drag.current = { type: "box", from: raw, to: raw, additive: event.shiftKey };
        }
        break;
      }
      case "wall":
      case "line": {
        const from = picks[0];
        if (!from) return store.set({ picks: [point] });
        if (distance(from, point) < 1) return;
        const created = await store.run(
          tool === "wall"
            ? { type: "add_wall", a: from, b: point, thickness }
            : { type: "add_line", a: from, b: point },
        );
        if (created) store.set({ picks: [point] });
        break;
      }
      case "column":
        await store.run({ type: "add_column", center: point, radius: thickness });
        break;
      case "door":
      case "window":
      case "opening": {
        const target = openingAt(raw);
        if (!target) return store.toast("info", "Click on a straight wall to place the opening.");
        const created = await store.run({
          type: "insert_opening",
          wall: target.wall.id,
          at: target.at,
          width: target.width,
          kind: tool,
        });
        if (created) store.select(created);
        break;
      }
      case "split":
        if (hit && endpoints(hit)) await store.run({ type: "split", id: hit.id, at: point });
        else store.toast("info", "Click a straight wall or line where it should be cut.");
        break;
      case "trim":
      case "extend":
      case "join": {
        if (!hit || !endpoints(hit)) return store.toast("info", "Click a straight wall or line.");
        const first = selection[0];
        if (first == null || first === hit.id) return store.select([hit.id]);
        const done = await store.run(
          tool === "trim"
            ? { type: "trim", id: hit.id, cutter: first, pick: raw }
            : tool === "extend"
              ? { type: "extend", id: hit.id, target: first }
              : { type: "join", a: first, b: hit.id },
        );
        if (done) store.select(tool === "join" ? [first] : []);
        break;
      }
      case "measure":
        store.set({ picks: picks.length >= 2 ? [point] : [...picks, point] });
        break;
      case "area": {
        if (!picks.length && hit?.data.kind === "room") return store.select([hit.id]);
        const closing = picks.length >= 3 && distance(point, picks[0]) <= tolerance * 1.5;
        store.set({ picks: closing ? [...picks, picks[0]] : isClosed(picks) ? [point] : [...picks, point] });
        break;
      }
      case "calibrate": {
        const next = picks.length >= 2 ? [point] : [...picks, point];
        store.set({ picks: next });
        if (next.length === 2) store.setDialog("calibrate");
        break;
      }
    }
  };

  const onPointerMove = (event: ReactPointerEvent) => {
    const store = useStore.getState();
    const active = drag.current;
    if (active?.type === "pan") {
      setCamera({ ...camera, x: active.x + event.clientX - active.start.x, y: active.y + event.clientY - active.start.y });
      return;
    }
    const raw = planAt(event);
    const snapped = snapAt(raw, event.shiftKey, active?.type === "end" ? active.id : undefined);
    setPointer({ raw, snapped, shift: event.shiftKey });
    store.set({ cursor: snapped.point, snapLabel: snapped.kind === "none" ? "" : snapped.kind });
    if (active) {
      if (active.type === "box") active.to = raw;
      if (active.type === "end") active.to = snapped.point;
      if (active.type === "move") {
        active.to = snapped.point;
        active.moved ||= distance(active.from, active.to) * camera.zoom > 3;
      }
      setDragging({ ...active });
      return;
    }
    const hoverable = tool === "select" || ["split", "trim", "extend", "join"].includes(tool);
    const next = hoverable ? (pick(raw, selectable, tolerance)?.id ?? null) : null;
    if (next !== store.hover) store.set({ hover: next });
  };

  const onPointerUp = async () => {
    const active = drag.current;
    drag.current = null;
    setDragging(null);
    const store = useStore.getState();
    if (!active) return;
    if (active.type === "box") {
      const crossing = active.to.x < active.from.x;
      if (distance(active.from, active.to) * camera.zoom < 4) {
        if (!active.additive) store.select([]);
      } else {
        store.select(pickBox(active.from, active.to, selectable, crossing), active.additive);
      }
    }
    if (active.type === "move" && active.moved) {
      const d = sub(active.to, active.from);
      if (selection.length) await store.run({ type: "move", ids: selection, dx: d.x, dy: d.y });
    }
    if (active.type === "end") {
      await store.run({ type: "set_endpoint", id: active.id, end: active.end, point: active.to, keep_joined: true });
    }
  };

  useEffect(() => {
    const element = host.current!;
    const wheel = (e: WheelEvent) => {
      e.preventDefault();
      const box = element.getBoundingClientRect();
      const at = { x: e.clientX - box.left, y: e.clientY - box.top };
      setCamera(zoomAt(useCamera.getState().camera, at, Math.exp(-e.deltaY * 0.0015)));
    };
    element.addEventListener("wheel", wheel, { passive: false });
    const key = (e: KeyboardEvent) => {
      if (e.code === "Space" && !(e.target instanceof HTMLInputElement)) {
        space.current = e.type === "keydown";
        if (e.type === "keydown") e.preventDefault();
      }
    };
    window.addEventListener("keydown", key);
    window.addEventListener("keyup", key);
    return () => {
      element.removeEventListener("wheel", wheel);
      window.removeEventListener("keydown", key);
      window.removeEventListener("keyup", key);
    };
  }, []);

  // Tool feedback.
  useEffect(() => {
    if (!ready || !palette) return;
    const overlay: Overlay = { ...EMPTY_OVERLAY, lines: [], handles: [] };
    const cursor = pointer?.snapped.point;
    const selected = selectedEntities(doc, selection);
    if (tool === "select") {
      overlay.handles = endpoints(single) ?? [];
      if (dragging?.type === "box") overlay.box = { a: dragging.from, b: dragging.to, crossing: dragging.to.x < dragging.from.x };
      if (dragging?.type === "move" && dragging.moved) {
        const d = sub(dragging.to, dragging.from);
        overlay.lines = selected.flatMap((e) =>
          e.shapes.flatMap((s) =>
            s.t === "line" ? [[add(s.a, d), add(s.b, d)]] : s.t === "polyline" ? [s.points.map((p) => add(p, d))] : [],
          ),
        );
        overlay.label = { at: dragging.to, text: formatLength(Math.hypot(d.x, d.y), doc.mm_per_unit, doc.display_unit) };
        overlay.marker = { point: dragging.to, kind: pointer?.snapped.kind ?? "none" };
      }
      if (dragging?.type === "end") {
        const ends = endpoints(single);
        const other = ends?.[dragging.end === "a" ? 1 : 0];
        if (other) {
          overlay.lines = [[other, dragging.to]];
          overlay.label = { at: dragging.to, text: formatLength(distance(other, dragging.to), doc.mm_per_unit, doc.display_unit) };
        }
        overlay.marker = { point: dragging.to, kind: pointer?.snapped.kind ?? "none" };
      }
    } else if (cursor) {
      if (["wall", "line", "measure", "calibrate", "area", "column", "split"].includes(tool)) {
        overlay.marker = { point: cursor, kind: pointer!.snapped.kind };
      }
      if ((tool === "wall" || tool === "line") && picks[0]) {
        overlay.lines = [[picks[0], cursor]];
        overlay.label = { at: cursor, text: formatLength(distance(picks[0], cursor), doc.mm_per_unit, doc.display_unit) };
      }
      if (tool === "door" || tool === "window" || tool === "opening") {
        const target = openingAt(pointer!.raw);
        if (target) {
          overlay.lines = [[target.from, target.to]];
          overlay.label = { at: target.to, text: formatLength(target.width, doc.mm_per_unit, doc.display_unit) };
        }
      }
    }
    if ((tool === "measure" || tool === "calibrate") && picks.length) {
      const end = picks[1] ?? cursor;
      if (end) {
        overlay.lines = [[picks[0], end]];
        overlay.label = { at: end, text: formatLength(distance(picks[0], end), doc.mm_per_unit, doc.display_unit) };
      }
    }
    if (tool === "area" && picks.length) {
      const closed = isClosed(picks);
      const points = closed || !cursor ? picks : [...picks, cursor];
      overlay.lines = [points];
      if (points.length >= 3) {
        overlay.label = { at: points[points.length - 1], text: formatArea(ringArea(points), doc.mm_per_unit, doc.display_unit) };
      }
    }
    renderer.current?.drawOverlay(camera, selected, byId(hover), overlay, palette);
  }, [camera, doc, selection, hover, tool, picks, pointer, dragging, palette, ready, prefs]);

  const scaleBar = doc.mm_per_unit
    ? (() => {
        // Round lengths are chosen in the display unit, not in plan units.
        const unitsPerDisplay = fromDisplay(1, doc.mm_per_unit, doc.display_unit);
        const bar = niceScale(160, camera.zoom * unitsPerDisplay);
        return { px: bar.px, label: `${Number(bar.units.toPrecision(3))} ${doc.display_unit}` };
      })()
    : null;

  return (
    <div ref={root} className="viewports" data-split={split}>
      {split && (
        <figure className="viewport viewport-source" aria-label="Source plan">
          {imageUrl && (
            <img
              src={imageUrl}
              alt="Imported floor plan"
              draggable={false}
              style={{ transform: `translate(${camera.x}px, ${camera.y}px) scale(${camera.zoom})` }}
              onPointerDown={(e) => {
                e.currentTarget.setPointerCapture(e.pointerId);
                drag.current = { type: "pan", start: { x: e.clientX, y: e.clientY }, x: camera.x, y: camera.y };
              }}
              onPointerMove={(e) => drag.current?.type === "pan" && onPointerMove(e)}
              onPointerUp={() => (drag.current = null)}
              onWheel={(e) => {
                const box = e.currentTarget.parentElement!.getBoundingClientRect();
                setCamera(zoomAt(camera, { x: e.clientX - box.left, y: e.clientY - box.top }, Math.exp(-e.deltaY * 0.0015)));
              }}
            />
          )}
          <figcaption>Source</figcaption>
        </figure>
      )}
      <figure className="viewport" aria-label="Reconstructed geometry">
        <div
          ref={host}
          className="canvas"
          data-tool={tool}
          data-testid="canvas"
          data-camera={`${camera.zoom},${camera.x},${camera.y}`}
          data-sheet-height={sheetHeight}
          onPointerDown={onPointerDown}
          onPointerMove={onPointerMove}
          onPointerUp={onPointerUp}
          onPointerLeave={() => useStore.getState().set({ cursor: null, hover: null })}
          onContextMenu={(e) => e.preventDefault()}
          onDoubleClick={() => {
            if (tool === "area" && picks.length >= 3 && !isClosed(picks)) useStore.getState().set({ picks: [...picks, picks[0]] });
          }}
        />
        {split && <figcaption>Geometry</figcaption>}
        <div className="scale" data-calibrated={!!scaleBar}>
          {scaleBar ? (
            <>
              <div className="scale-bar" style={{ width: scaleBar.px }} aria-hidden>
                <i />
                <i />
                <i />
                <i />
              </div>
              <span className="num">{scaleBar.label}</span>
            </>
          ) : (
            <button type="button" className="scale-missing" onClick={() => useStore.getState().setTool("calibrate")}>
              No scale yet. Lengths are in pixels. <strong>Set scale</strong>
            </button>
          )}
        </div>
      </figure>
    </div>
  );
}

function isClosed(points: Point[]): boolean {
  return points.length > 3 && distance(points[0], points[points.length - 1]) < 1e-9;
}
