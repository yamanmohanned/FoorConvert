import { Eye, EyeOff, Lock, LockOpen } from "lucide-react";

import { useStore } from "../store";

export const LAYER_NAMES: Record<string, string> = {
  "A-WALL": "Walls",
  "A-WALL-CENTER": "Wall centre lines",
  "A-DOOR": "Doors",
  "A-WINDOW": "Windows",
  "A-COLUMN": "Columns",
  "A-STAIR": "Stairs",
  "A-ROOM": "Rooms",
  "A-DIMS": "Dimensions",
  "A-TEXT": "Text",
  "A-FURNITURE": "Furniture",
  "A-UNCLASSIFIED": "Unclassified",
};

export function LayersPanel() {
  const doc = useStore((s) => s.doc)!;
  const run = useStore((s) => s.run);
  const select = useStore((s) => s.select);
  const counts = new Map<string, number>();
  for (const e of doc.entities) counts.set(e.layer, (counts.get(e.layer) ?? 0) + 1);

  return (
    <aside className="panel layers" aria-label="Layers">
      <h2>Layers</h2>
      <ul>
        {doc.layers.map((layer) => {
          const name = LAYER_NAMES[layer.name] ?? layer.name;
          const update = (visible: boolean, locked: boolean) =>
            run({ type: "set_layer_state", layer: layer.name, visible, locked });
          return (
            <li key={layer.name} data-off={!layer.visible}>
              <button
                type="button"
                className="icon-button"
                aria-label={`${layer.visible ? "Hide" : "Show"} ${name}`}
                onClick={() => update(!layer.visible, layer.locked)}
              >
                {layer.visible ? <Eye size={14} /> : <EyeOff size={14} />}
              </button>
              <button
                type="button"
                className="layer-name"
                title={`${layer.name}: select all on this layer`}
                onClick={() => select(doc.entities.filter((e) => e.layer === layer.name).map((e) => e.id))}
              >
                {name}
              </button>
              <span className="num">{counts.get(layer.name) ?? 0}</span>
              <button
                type="button"
                className="icon-button"
                aria-label={`${layer.locked ? "Unlock" : "Lock"} ${name}`}
                aria-pressed={layer.locked}
                onClick={() => update(layer.visible, !layer.locked)}
              >
                {layer.locked ? <Lock size={13} /> : <LockOpen size={13} />}
              </button>
            </li>
          );
        })}
      </ul>
      {doc.notes.length > 0 && (
        <details className="notes">
          <summary>Recognition notes ({doc.notes.length})</summary>
          {doc.notes.map((n) => (
            <p key={n}>{n}</p>
          ))}
        </details>
      )}
    </aside>
  );
}
