import { useStore } from "../store";

const STEP = 16;

interface Props {
  label: string;
  /** Which preference holds the width of the panel beside this handle. */
  pref: "layersWidth" | "inspectorWidth";
  /** Side of the handle the panel is on. */
  panel: "left" | "right";
  min: number;
  max: number;
}

/** A draggable edge that sets the width of a side panel; arrow keys work too. */
export function Splitter({ label, pref, panel, min, max }: Props) {
  const width = useStore((s) => s.prefs[pref]);
  const set = (value: number) => useStore.getState().setPrefs({ [pref]: Math.round(Math.min(max, Math.max(min, value))) });
  // Moving the handle away from its panel widens it.
  const sign = panel === "left" ? 1 : -1;

  return (
    <div
      className="splitter"
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuenow={width}
      aria-valuemin={min}
      aria-valuemax={max}
      tabIndex={0}
      onPointerDown={(e) => {
        e.preventDefault();
        const handle = e.currentTarget;
        const startX = e.clientX;
        handle.setPointerCapture(e.pointerId);
        const move = (m: PointerEvent) => set(width + sign * (m.clientX - startX));
        const end = () => {
          handle.removeEventListener("pointermove", move);
          handle.removeEventListener("pointerup", end);
          handle.removeEventListener("pointercancel", end);
        };
        handle.addEventListener("pointermove", move);
        handle.addEventListener("pointerup", end);
        handle.addEventListener("pointercancel", end);
      }}
      onKeyDown={(e) => {
        const direction = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
        if (!direction) return;
        e.preventDefault();
        set(width + sign * direction * STEP);
      }}
    />
  );
}
