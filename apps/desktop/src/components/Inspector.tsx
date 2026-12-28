import { Check as CheckIcon, Trash2, X } from "lucide-react";

import { formatArea, formatLength, formatNumber, fromDisplay, unitLabel } from "../lib/units";
import { selectedEntities, typicalThickness, useStore } from "../store";
import type { Entity, OpeningType, Point } from "../types";
import { REVIEW_CONFIDENCE, needsReview } from "../viewport/renderer";
import { LAYER_NAMES } from "./LayersPanel";
import { NumberField } from "./ui";

export const KIND_NAMES: Record<Entity["kind"], string> = {
  line: "Line",
  polyline: "Polyline",
  arc: "Arc",
  circle: "Circle",
  wall: "Wall",
  opening: "Opening",
  door: "Door",
  window: "Window",
  column: "Column",
  room: "Room",
  stair: "Stair",
  text: "Text",
  dimension: "Dimension",
  unknown: "Unclassified shape",
};

function center(entities: Entity[]): Point {
  const boxes = entities.flatMap((e) => (e.bbox ? [e.bbox] : []));
  return {
    x: (Math.min(...boxes.map((b) => b.min.x)) + Math.max(...boxes.map((b) => b.max.x))) / 2,
    y: (Math.min(...boxes.map((b) => b.min.y)) + Math.max(...boxes.map((b) => b.max.y))) / 2,
  };
}

export function rotateSelection(entities: Entity[], degrees: number) {
  if (!entities.length) return;
  void useStore.getState().run({ type: "rotate", ids: entities.map((e) => e.id), center: center(entities), degrees });
}

function Summary() {
  const doc = useStore((s) => s.doc)!;
  const run = useStore((s) => s.run);
  const count = (kind: Entity["kind"]) => doc.entities.filter((e) => e.kind === kind).length;
  const pending = doc.entities.filter(needsReview);
  const areas = doc.entities.flatMap((e) => (e.kind === "room" && e.area ? [e.area] : []));
  const rows: [string, string | number][] = [
    ["Walls", count("wall")],
    ["Doors", count("door")],
    ["Windows", count("window")],
    ["Columns", count("column")],
    ["Rooms", count("room")],
    ["Stair flights", count("stair")],
    ["Floor area", areas.length ? formatArea(areas.reduce((a, b) => a + b, 0), doc.mm_per_unit, doc.display_unit) : "—"],
  ];
  return (
    <section>
      <h2>Drawing</h2>
      <dl>
        {rows.map(([k, v]) => (
          <div key={k}>
            <dt>{k}</dt>
            <dd className="num">{v}</dd>
          </div>
        ))}
      </dl>
      <label className="field">
        <span>Display unit</span>
        <select
          value={doc.display_unit}
          disabled={doc.mm_per_unit == null}
          onChange={(e) => run({ type: "set_display_unit", unit: e.target.value as typeof doc.display_unit })}
        >
          {["mm", "cm", "m", "in", "ft"].map((u) => (
            <option key={u}>{u}</option>
          ))}
        </select>
      </label>
      {pending.length > 0 && (
        <button type="button" className="review-link" onClick={() => useStore.getState().select(pending.map((e) => e.id))}>
          {pending.length} {pending.length === 1 ? "object needs" : "objects need"} review
        </button>
      )}
    </section>
  );
}

export function Inspector() {
  const doc = useStore((s) => s.doc)!;
  const selection = useStore((s) => s.selection);
  const prefs = useStore((s) => s.prefs);
  const run = useStore((s) => s.run);
  const selected = selectedEntities(doc, selection);
  if (!selected.length) return <Summary />;

  const mm = doc.mm_per_unit;
  const unit = doc.display_unit;
  const ids = selected.map((e) => e.id);
  const single = selected.length === 1 ? selected[0] : null;
  const data = single?.data;
  const lengthField = (label: string, value: number, set: (v: number) => void) => (
    <NumberField label={label} value={formatNumber(value, mm, unit)} suffix={unitLabel(mm, unit)} onCommit={(v) => set(fromDisplay(v, mm, unit))} />
  );
  const walls = selected.filter((e) => e.data.kind === "wall");
  const lines = selected.filter((e) => e.data.kind === "line");
  const commonLayer = selected.every((e) => e.layer === selected[0].layer) ? selected[0].layer : "";

  const pointFields = (end: "a" | "b", p: Point) => (
    <>
      {lengthField(`${end === "a" ? "Start" : "End"} X`, p.x, (x) => run({ type: "set_endpoint", id: single!.id, end, point: { x, y: p.y }, keep_joined: true }))}
      {lengthField(`${end === "a" ? "Start" : "End"} Y`, p.y, (y) => run({ type: "set_endpoint", id: single!.id, end, point: { x: p.x, y }, keep_joined: true }))}
    </>
  );
  const straight = data?.kind === "line" ? data : data?.kind === "wall" && data.axis.type === "line" ? data.axis : null;

  return (
    <section data-testid="properties">
      <h2>{single ? KIND_NAMES[single.kind] : `${selected.length} objects`}</h2>

      {single && (
        <dl>
          <div>
            <dt>ID</dt>
            <dd className="num">{single.id}</dd>
          </div>
          {single.length != null && (
            <div>
              <dt>Length</dt>
              <dd className="num">{formatLength(single.length, mm, unit)}</dd>
            </div>
          )}
          {single.area != null && (
            <div>
              <dt>Area</dt>
              <dd className="num">{formatArea(single.area, mm, unit)}</dd>
            </div>
          )}
          <div>
            <dt>Origin</dt>
            <dd>{single.user_modified ? "Edited by you" : single.method.replace(/_/g, " ")}</dd>
          </div>
          {single.confidence != null && !single.user_modified && (
            <div title="How strongly the drawing supports this reading. It is not a probability of correctness.">
              <dt>Confidence</dt>
              <dd className="num" data-low={single.confidence < REVIEW_CONFIDENCE}>
                {single.confidence.toFixed(2)}
              </dd>
            </div>
          )}
          <div>
            <dt>Review</dt>
            <dd>{single.review}</dd>
          </div>
        </dl>
      )}

      {straight && (
        <div className="grid">
          {pointFields("a", straight.a)}
          {pointFields("b", straight.b)}
        </div>
      )}

      {walls.length === selected.length &&
        lengthField("Thickness", single?.width ?? typicalThickness(doc), (thickness) => run({ type: "set_thickness", ids, thickness }))}

      {lines.length === selected.length && (
        <button type="button" onClick={() => run({ type: "lines_to_walls", ids, thickness: prefs.wallThickness ?? typicalThickness(doc) })}>
          Convert to walls
        </button>
      )}

      {single && (data?.kind === "door" || data?.kind === "window" || data?.kind === "opening") && (
        <>
          <label className="field">
            <span>Type</span>
            <select value={single.kind} onChange={(e) => run({ type: "set_opening_type", id: single.id, kind: e.target.value as OpeningType })}>
              <option value="door">Door</option>
              <option value="window">Window</option>
              <option value="opening">Opening</option>
            </select>
          </label>
          {lengthField("Width", single.width!, (width) => run({ type: "set_opening_width", id: single.id, width }))}
        </>
      )}

      {single && data?.kind === "door" && (
        <div className="row">
          {(
            [
              ["Flip hinge", { hinge: data.door.hinge === "a" ? "b" : "a" }],
              ["Flip swing", { swing: -data.door.swing }],
              [data.door.leaves === 1 ? "Make double" : "Make single", { leaves: data.door.leaves === 1 ? 2 : 1 }],
            ] as const
          ).map(([label, change]) => (
            <button
              key={label}
              type="button"
              onClick={() =>
                run({
                  type: "set_door",
                  id: single.id,
                  hinge: data.door.hinge,
                  swing: data.door.swing,
                  leaves: data.door.leaves,
                  open_angle_deg: data.door.open_angle_deg,
                  ...change,
                })
              }
            >
              {label}
            </button>
          ))}
        </div>
      )}

      {single && (data?.kind === "room" || data?.kind === "text" || data?.kind === "dimension") && (
        <label className="field">
          <span>{data.kind === "room" ? "Room name" : "Text"}</span>
          <input
            key={single.id + (data.kind === "text" ? data.content : data.label)}
            defaultValue={data.kind === "text" ? data.content : data.label}
            onBlur={(e) => {
              if (e.target.value !== (data.kind === "text" ? data.content : data.label)) run({ type: "set_label", id: single.id, text: e.target.value });
            }}
            onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
        </label>
      )}

      <label className="field">
        <span>Layer</span>
        <select value={commonLayer} onChange={(e) => run({ type: "set_layer", ids, layer: e.target.value })}>
          {commonLayer === "" && <option value="">Mixed</option>}
          {doc.layers.map((l) => (
            <option key={l.name} value={l.name}>
              {LAYER_NAMES[l.name] ?? l.name}
            </option>
          ))}
        </select>
      </label>

      <NumberField label="Rotate by" value="0" suffix="°" onCommit={(v) => v && rotateSelection(selected, v)} />

      <div className="row actions">
        <button type="button" onClick={() => run({ type: "set_review", ids, state: "confirmed" })}>
          <CheckIcon size={14} /> Confirm
        </button>
        <button type="button" onClick={() => run({ type: "set_review", ids, state: "rejected" })} title="Keep for reference but do not draw or export">
          <X size={14} /> Reject
        </button>
        <button type="button" className="danger" onClick={() => run({ type: "delete", ids })}>
          <Trash2 size={14} /> Delete
        </button>
      </div>
    </section>
  );
}
