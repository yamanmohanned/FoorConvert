import { formatNumber, fromDisplay, unitLabel } from "../lib/units";
import type { SnapSettings } from "../lib/snap";
import { useStore } from "../store";
import { NumberField } from "./ui";

const SNAPS: [keyof SnapSettings, string][] = [
  ["endpoint", "End"],
  ["midpoint", "Mid"],
  ["intersection", "Int"],
  ["nearest", "Near"],
  ["grid", "Grid"],
];

export function StatusBar() {
  const { doc, cursor, zoom, prefs, license, selection, snapLabel } = useStore();
  const setPrefs = useStore((s) => s.setPrefs);
  const mm = doc?.mm_per_unit ?? null;
  const unit = doc?.display_unit ?? "mm";
  const status = doc?.calibration_status;

  return (
    <footer className="statusbar">
      {doc && (
        <>
          <span className="num coords" data-testid="cursor">
            {cursor ? `X ${formatNumber(cursor.x, mm, unit)}  Y ${formatNumber(cursor.y, mm, unit)}` : "X —  Y —"} {unitLabel(mm, unit)}
            {snapLabel && <em>{snapLabel}</em>}
          </span>
          <div className="snaps" role="group" aria-label="Object snap">
            {SNAPS.map(([key, label]) => (
              <button key={key} type="button" aria-pressed={!!prefs.snap[key]} onClick={() => setPrefs({ snap: { ...prefs.snap, [key]: !prefs.snap[key] } })}>
                {label}
              </button>
            ))}
            {prefs.snap.grid && (
              <NumberField
                label="Spacing"
                value={formatNumber(prefs.snap.gridSize, mm, unit)}
                onCommit={(v) => v > 0 && setPrefs({ snap: { ...prefs.snap, gridSize: fromDisplay(v, mm, unit) } })}
              />
            )}
          </div>
          <span className="scale-state" data-state={status}>
            {status === "uncalibrated" && "Uncalibrated"}
            {status === "single_reference" && "Scale from 1 reference"}
            {status === "consistent" && `Scale from ${doc.references.length} references`}
            {status === "inconsistent" && "References disagree"}
          </span>
          <span className="num">{selection.length} selected</span>
          <span className="num">{Math.round(zoom * 100)}%</span>
        </>
      )}
      <span className="license" data-ended={license?.entitlements.export === false}>
        {license?.edition === "trial"
          ? license.entitlements.export
            ? `Evaluation: ${license.trial_days_left} days left`
            : "Evaluation ended"
          : license && `${license.edition} · ${license.licensee}`}
      </span>
    </footer>
  );
}
