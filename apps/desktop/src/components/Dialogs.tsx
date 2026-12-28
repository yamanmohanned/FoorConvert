import { useEffect, useState } from "react";

import { backend } from "../backend";
import { ACTION_LABELS, DEFAULT_SHORTCUTS, chord, formatChord, type ActionId } from "../lib/shortcuts";
import { MM_PER, formatLength, scalesAgree } from "../lib/units";
import { useStore } from "../store";
import type { AppState, ExportFormat, ExportOptions, ExportReport, Unit } from "../types";
import { Check, Modal } from "./ui";

const UNITS: Unit[] = ["mm", "cm", "m", "in", "ft"];
const close = () => useStore.getState().setDialog(null);

function Calibrate() {
  const doc = useStore((s) => s.doc)!;
  const picks = useStore((s) => s.picks);
  const run = useStore((s) => s.run);
  const [distance, setDistance] = useState("");
  const [unit, setUnit] = useState<Unit>(doc.mm_per_unit ? doc.display_unit : "mm");
  const [replace, setReplace] = useState(true);
  const [ratio, setRatio] = useState("100");
  const value = Number(distance.replace(",", "."));
  const source = doc.source;

  const done = () => {
    useStore.getState().setTool("select");
    close();
  };
  const apply = async () => {
    const ok = await run({ type: "calibrate", p1: picks[0], p2: picks[1], distance: value, unit, replace, kind: "distance" });
    if (ok) done();
  };
  const applyScale = async () => {
    // At a print scale of 1:N one rendered pixel is N × 25.4 / dpi millimetres.
    const mm = (1000 * Number(ratio) * 25.4) / source!.dpi!;
    const ok = await run({ type: "calibrate", p1: { x: 0, y: 0 }, p2: { x: 1000, y: 0 }, distance: mm, unit: "mm", replace: true, kind: "drawing_scale" });
    if (ok) done();
  };
  const suggestions = doc.entities.flatMap((e) => (e.data.kind === "dimension" && e.data.stated_mm ? [e.data] : [])).slice(0, 6);

  return (
    <Modal title="Set scale" description="Real lengths come only from a distance you confirm." onClose={done}>
      {picks.length === 2 && (
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (value > 0) void apply();
          }}
        >
          <label className="field">
            <span>Length between the two points</span>
            <span className="input-unit">
              <input className="num" autoFocus inputMode="decimal" data-testid="calibrate-distance" value={distance} onChange={(e) => setDistance(e.target.value)} />
              <select aria-label="Unit" value={unit} onChange={(e) => setUnit(e.target.value as Unit)}>
                {UNITS.map((u) => (
                  <option key={u}>{u}</option>
                ))}
              </select>
            </span>
          </label>
          {doc.references.length > 0 && (
            <Check label="Replace existing references" hint="Turn off to check this length against them." checked={replace} onChange={setReplace} />
          )}
          <button type="submit" className="primary" disabled={!(value > 0)}>
            Apply scale
          </button>
        </form>
      )}

      {doc.references.length > 0 && (
        <section>
          <h3>References</h3>
          <ul className="references num">
            {doc.references.map((r, i) => (
              <li key={i}>
                <span>{(r.distance_mm / MM_PER[doc.display_unit]).toFixed(doc.display_unit === "mm" ? 0 : 3)} {doc.display_unit}</span>
                <span>misfit {doc.residuals_mm[i]?.toFixed(1) ?? "0.0"} mm</span>
              </li>
            ))}
          </ul>
          <button type="button" onClick={() => run({ type: "clear_calibration" })}>
            Clear scale
          </button>
        </section>
      )}

      {suggestions.length > 0 && (
        <section>
          <h3>Dimensions read from the drawing</h3>
          <p>Use one only after checking it against the drawing.</p>
          {!scalesAgree(suggestions) && (
            <p className="warning" role="alert">
              These values imply different scales, so at least one of them is wrong.
            </p>
          )}
          <div className="row">
            {suggestions.map((d, i) => (
              <button
                key={i}
                type="button"
                className="num"
                onClick={async () => {
                  const ok = await run({ type: "calibrate", p1: d.p1, p2: d.p2, distance: d.stated_mm!, unit: "mm", replace, kind: "confirmed_dimension" });
                  if (ok) done();
                }}
              >
                {formatLength(d.stated_mm! , 1, "mm")}
              </button>
            ))}
          </div>
        </section>
      )}

      {source?.format === "pdf" && source.dpi && (
        <section>
          <h3>Print scale of the PDF</h3>
          <div className="row">
            <label className="field">
              <span>1 :</span>
              <input className="num" inputMode="numeric" value={ratio} onChange={(e) => setRatio(e.target.value)} />
            </label>
            <button type="button" disabled={!(Number(ratio) > 0)} onClick={applyScale}>
              Use print scale
            </button>
          </div>
        </section>
      )}
    </Modal>
  );
}

const FORMATS: [ExportFormat, string, string][] = [
  ["dxf", "DXF", "Editable CAD drawing with layers and blocks"],
  ["svg", "SVG", "Vector image for the web and design tools"],
  ["pdf", "PDF", "Vector page for printing and review"],
  ["png", "PNG", "Raster image"],
  ["json", "JSON", "Full geometry, confidence and review data"],
  ["csv", "CSV", "Schedule of objects and measurements"],
];

function ExportDialog() {
  const doc = useStore((s) => s.doc)!;
  const exportFile = useStore((s) => s.exportFile);
  const [format, setFormat] = useState<ExportFormat>("dxf");
  const [options, setOptions] = useState<ExportOptions>({
    unit: null,
    include_rooms: true,
    include_wall_centerlines: true,
    include_dimensions: true,
    include_unclassified: true,
    include_unreviewed: true,
    visible_layers_only: false,
  });
  const [report, setReport] = useState<ExportReport | null>(null);
  const change = (c: Partial<ExportOptions>) => setOptions({ ...options, ...c });

  useEffect(() => {
    backend.call<ExportReport>("export_report", { options }).then(setReport, () => setReport(null));
  }, [options, doc.version]);

  return (
    <Modal title="Export" onClose={close} wide>
      <div className="formats" role="radiogroup" aria-label="Format">
        {FORMATS.map(([id, name, note]) => (
          <button key={id} type="button" role="radio" aria-checked={format === id} onClick={() => setFormat(id)}>
            <strong>{name}</strong>
            <small>{note}</small>
          </button>
        ))}
      </div>
      <div className="export-options">
        <label className="field">
          <span>Unit</span>
          <select value={options.unit ?? doc.display_unit} disabled={doc.mm_per_unit == null} onChange={(e) => change({ unit: e.target.value as Unit })}>
            {UNITS.map((u) => (
              <option key={u}>{u}</option>
            ))}
          </select>
        </label>
        <Check label="Rooms" checked={options.include_rooms} onChange={(include_rooms) => change({ include_rooms })} />
        <Check label="Wall centre lines" checked={options.include_wall_centerlines} onChange={(include_wall_centerlines) => change({ include_wall_centerlines })} />
        <Check label="Dimensions" checked={options.include_dimensions} onChange={(include_dimensions) => change({ include_dimensions })} />
        <Check label="Unclassified shapes" checked={options.include_unclassified} onChange={(include_unclassified) => change({ include_unclassified })} />
        <Check label="Objects not yet reviewed" checked={options.include_unreviewed} onChange={(include_unreviewed) => change({ include_unreviewed })} />
        <Check label="Only visible layers" checked={options.visible_layers_only} onChange={(visible_layers_only) => change({ visible_layers_only })} />
      </div>

      {doc.mm_per_unit == null && <p className="warning">No scale is set. Coordinates will be written in image pixels, not real units.</p>}
      {doc.summary.errors > 0 && <p className="warning">The inspector reports {doc.summary.errors} errors. Review them before relying on this file.</p>}
      {report && (
        <div className="report">
          <p className="num">
            {report.entities_exported} objects to export, {report.entities_skipped} left out, unit: {report.unit}
          </p>
          {report.warnings.map((w) => (
            <p key={w}>{w}</p>
          ))}
        </div>
      )}
      <p className="disclaimer">Verify reconstructed drawings professionally before engineering, construction, regulatory or safety-critical use.</p>
      <button
        type="button"
        className="primary"
        onClick={async () => {
          if (await exportFile(format, options)) close();
        }}
      >
        Export {format.toUpperCase()}
      </button>
    </Modal>
  );
}

function Activate() {
  const license = useStore((s) => s.license)!;
  const [token, setToken] = useState("");
  const [error, setError] = useState("");
  const activate = async () => {
    try {
      await useStore.getState().adopt(await backend.call<AppState>("activate", { token }));
      useStore.getState().toast("info", "License activated");
      close();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <Modal title="License" onClose={close}>
      <p>
        {license.edition === "trial"
          ? license.entitlements.export
            ? `Evaluation with all export formats. ${license.trial_days_left} days left.`
            : "The evaluation has ended. You can still open, edit and save projects."
          : `${license.edition} license for ${license.licensee}.`}
      </p>
      {license.problem && <p className="warning">{license.problem}</p>}
      <label className="field">
        <span>License key</span>
        <textarea rows={4} value={token} onChange={(e) => setToken(e.target.value)} placeholder="FCL1." />
      </label>
      {error && (
        <p className="warning" role="alert">
          {error}
        </p>
      )}
      <button type="button" className="primary" disabled={!token.trim()} onClick={activate}>
        Activate
      </button>
    </Modal>
  );
}

function RecoveryDialog() {
  const recoveries = useStore((s) => s.recoveries);
  const set = useStore((s) => s.set);
  const drop = (id: string) => {
    const rest = recoveries.filter((r) => r.id !== id);
    set({ recoveries: rest, dialog: rest.length ? "recovery" : null });
  };
  return (
    <Modal title="Recover unsaved work" description="FloorConvert closed before these changes were saved." onClose={close}>
      <ul className="recoveries">
        {recoveries.map((r) => (
          <li key={r.id}>
            <span>
              {r.name}
              <small>{new Date(r.modified * 1000).toLocaleString("en-US")}</small>
            </span>
            <button
              type="button"
              className="primary"
              onClick={async () => {
                const state = await backend.call<AppState>("recover", { id: r.id });
                await useStore.getState().adopt(state);
                drop(r.id);
                close();
              }}
            >
              Recover
            </button>
            <button
              type="button"
              onClick={async () => {
                await backend.call("discard_recovery", { id: r.id });
                drop(r.id);
              }}
            >
              Discard
            </button>
          </li>
        ))}
      </ul>
    </Modal>
  );
}

function Shortcuts() {
  const shortcuts = useStore((s) => s.shortcuts);
  const setShortcuts = useStore((s) => s.setShortcuts);
  const [editing, setEditing] = useState<ActionId | null>(null);
  return (
    <Modal title="Keyboard shortcuts" description="Select a shortcut, then press the new keys." onClose={close} wide>
      <ul className="shortcuts">
        {(Object.keys(ACTION_LABELS) as ActionId[]).map((action) => (
          <li key={action}>
            <span>{ACTION_LABELS[action]}</span>
            <button
              type="button"
              aria-pressed={editing === action}
              onClick={() => setEditing(action)}
              onBlur={() => setEditing(null)}
              onKeyDown={(e) => {
                if (editing !== action) return;
                e.preventDefault();
                e.stopPropagation();
                if (e.key === "Escape") return setEditing(null);
                const next = chord(e);
                if (!next) return;
                const taken = (Object.keys(shortcuts) as ActionId[]).find((a) => a !== action && shortcuts[a] === next);
                setShortcuts({ ...shortcuts, [action]: next, ...(taken ? { [taken]: shortcuts[action] } : {}) });
                setEditing(null);
              }}
            >
              {editing === action ? "Press keys" : formatChord(shortcuts[action])}
            </button>
          </li>
        ))}
      </ul>
      <button type="button" onClick={() => setShortcuts(DEFAULT_SHORTCUTS)}>
        Restore defaults
      </button>
    </Modal>
  );
}

export function Dialogs() {
  const dialog = useStore((s) => s.dialog);
  const doc = useStore((s) => s.doc);
  if (dialog === "calibrate" && doc) return <Calibrate />;
  if (dialog === "export" && doc) return <ExportDialog />;
  if (dialog === "activate") return <Activate />;
  if (dialog === "recovery") return <RecoveryDialog />;
  if (dialog === "shortcuts") return <Shortcuts />;
  return null;
}
