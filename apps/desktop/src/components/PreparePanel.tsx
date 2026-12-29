import { RotateCw } from "lucide-react";
import { useEffect, useRef, useState, type PointerEvent } from "react";

import { backend } from "../backend";
import { DEFAULT_CONVERT, useStore } from "../store";
import type { ConvertOptions, PageInfo, Point, PreprocessParams } from "../types";
import { Check, NumberField } from "./ui";

const PAGE_KINDS: Record<PageInfo["kind"], string> = {
  vector: "vector drawing",
  raster: "scanned image",
  mixed: "drawing and image",
  empty: "empty",
};

/** Map a point picked on the quarter-turned preview back to source pixels. */
export function toSource(p: Point, turns: number, width: number, height: number): Point {
  switch (turns % 4) {
    case 1:
      return { x: p.y, y: width - p.x };
    case 2:
      return { x: width - p.x, y: height - p.y };
    case 3:
      return { x: height - p.y, y: p.x };
    default:
      return p;
  }
}

export function PreparePanel() {
  const source = useStore((s) => s.source)!;
  const doc = useStore((s) => s.doc);
  const options = useStore((s) => s.options);
  const progress = useStore((s) => s.progress);
  const set = useStore((s) => s.set);
  const [preview, setPreview] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [size, setSize] = useState<[number, number]>([0, 0]);
  const [mode, setMode] = useState<"crop" | "perspective">("crop");
  const [corners, setCorners] = useState<Point[]>([]);
  const [drag, setDrag] = useState<{ a: Point; b: Point } | null>(null);
  const image = useRef<HTMLImageElement>(null);

  const params = options.preprocess;
  const page = source.pages[options.page];
  const vectorPage = source.format === "pdf" && options.use_vectors && (page?.kind === "vector" || page?.kind === "mixed");
  const update = (change: Partial<ConvertOptions>) => set({ options: { ...options, ...change } });
  const recipe = (change: Partial<PreprocessParams>) => update({ preprocess: { ...params, ...change } });

  // The preview omits the crop, which is drawn on top instead.
  const previewParams: PreprocessParams =
    mode === "perspective"
      ? { ...params, crop: null, perspective: null, rotation_deg: 0, auto_deskew: false, correct_photo: false }
      : { ...params, crop: null };
  const request = JSON.stringify({ page: options.page, dpi: options.dpi, preprocess: previewParams });

  useEffect(() => {
    let current = true;
    const timer = setTimeout(async () => {
      setLoading(true);
      try {
        const bytes = await backend.bytes("preview", JSON.parse(request));
        if (current) setPreview(URL.createObjectURL(new Blob([bytes as BlobPart], { type: "image/png" })));
      } catch (e) {
        if (current) useStore.getState().toast("error", e instanceof Error ? e.message : String(e));
      } finally {
        if (current) setLoading(false);
      }
    }, 250);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [request, source.file_name]);
  useEffect(() => () => void (preview && URL.revokeObjectURL(preview)), [preview]);

  const pixel = (e: PointerEvent): Point => {
    const box = image.current!.getBoundingClientRect();
    const clamp = (v: number, max: number) => Math.min(max, Math.max(0, v));
    return {
      x: clamp(((e.clientX - box.left) / box.width) * size[0], size[0]),
      y: clamp(((e.clientY - box.top) / box.height) * size[1], size[1]),
    };
  };

  const finishCrop = () => {
    if (!drag) return;
    const x = Math.round(Math.min(drag.a.x, drag.b.x));
    const y = Math.round(Math.min(drag.a.y, drag.b.y));
    const width = Math.round(Math.abs(drag.a.x - drag.b.x));
    const height = Math.round(Math.abs(drag.a.y - drag.b.y));
    setDrag(null);
    if (width > 16 && height > 16) recipe({ crop: { x, y, width, height } });
  };

  const pickCorner = (p: Point) => {
    const next = [...corners, p];
    if (next.length < 4) return setCorners(next);
    const [w, h] = size;
    const quad = next.map((c) => toSource(c, params.quarter_turns, w, h)) as [Point, Point, Point, Point];
    setCorners([]);
    setMode("crop");
    recipe({ perspective: quad, crop: null });
  };

  const percent = (p: Point) => ({ left: `${(p.x / size[0]) * 100}%`, top: `${(p.y / size[1]) * 100}%` });
  const rect = drag
    ? { x: Math.min(drag.a.x, drag.b.x), y: Math.min(drag.a.y, drag.b.y), width: Math.abs(drag.a.x - drag.b.x), height: Math.abs(drag.a.y - drag.b.y) }
    : mode === "crop"
      ? params.crop
      : null;

  return (
    <main className="prepare">
      <figure aria-busy={loading}>
        {preview ? (
          <div
            className="preview"
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture(e.pointerId);
              if (mode === "perspective") pickCorner(pixel(e));
              else setDrag({ a: pixel(e), b: pixel(e) });
            }}
            onPointerMove={(e) => drag && setDrag({ a: drag.a, b: pixel(e) })}
            onPointerUp={finishCrop}
          >
            <img
              ref={image}
              src={preview}
              alt="Preview of the prepared plan"
              draggable={false}
              onLoad={(e) => setSize([e.currentTarget.naturalWidth, e.currentTarget.naturalHeight])}
            />
            {rect && size[0] > 0 && (
              <div
                className="crop"
                style={{ ...percent(rect), width: `${(rect.width / size[0]) * 100}%`, height: `${(rect.height / size[1]) * 100}%` }}
              />
            )}
            {size[0] > 0 && corners.map((c, i) => <b key={i} style={percent(c)}>{i + 1}</b>)}
          </div>
        ) : (
          <p className="empty">{loading ? "Rendering preview" : "No preview"}</p>
        )}
        <figcaption>
          {mode === "perspective"
            ? `Click the ${["top-left", "top-right", "bottom-right", "bottom-left"][corners.length]} corner of the sheet.`
            : "Drag on the preview to limit conversion to a region."}
        </figcaption>
      </figure>

      <form className="panel prepare-options" onSubmit={(e) => e.preventDefault()}>
        <h2>Prepare {source.file_name}</h2>

        {source.pages.length > 1 && (
          <label className="field">
            <span>Page</span>
            <select value={options.page} onChange={(e) => update({ page: Number(e.target.value), preprocess: { ...params, crop: null, perspective: null } })}>
              {source.pages.map((p) => (
                <option key={p.index} value={p.index}>
                  Page {p.index + 1}: {PAGE_KINDS[p.kind]}
                </option>
              ))}
            </select>
          </label>
        )}
        {source.format === "pdf" && (
          <>
            {(page?.kind === "vector" || page?.kind === "mixed") && (
              <Check
                label="Use the drawing's own lines"
                hint="Reads vector paths and text from the PDF instead of tracing pixels."
                checked={options.use_vectors}
                onChange={(use_vectors) => update({ use_vectors })}
              />
            )}
            <NumberField label="Render resolution" value={String(options.dpi)} suffix="dpi" onCommit={(dpi) => update({ dpi: Math.min(600, Math.max(72, dpi)) })} />
          </>
        )}

        <fieldset>
          <legend>Geometry of the sheet</legend>
          <div className="row">
            <button type="button" onClick={() => recipe({ quarter_turns: (params.quarter_turns + 1) % 4, crop: null, perspective: null })}>
              <RotateCw size={14} /> Rotate 90°
            </button>
            <button
              type="button"
              aria-pressed={mode === "perspective"}
              onClick={() => {
                setCorners([]);
                if (params.perspective) recipe({ perspective: null, crop: null });
                else setMode(mode === "crop" ? "perspective" : "crop");
              }}
            >
              {params.perspective ? "Undo perspective" : "Correct perspective"}
            </button>
            {params.crop && (
              <button type="button" onClick={() => recipe({ crop: null })}>
                Remove region
              </button>
            )}
          </div>
          <Check label="Straighten automatically" checked={params.auto_deskew} onChange={(auto_deskew) => recipe({ auto_deskew })} />
          {!vectorPage && (
            <Check label="Correct photographs" hint="Removes the table around the sheet and undoes the camera angle." checked={params.correct_photo} onChange={(v) => recipe({ correct_photo: v, crop: null })} />
          )}
          <NumberField label="Extra rotation" value={String(params.rotation_deg)} suffix="°" onCommit={(v) => recipe({ rotation_deg: v, crop: null })} />
        </fieldset>

        {!vectorPage && (
          <fieldset>
            <legend>Cleanup</legend>
            <Check label="Read hatched walls as solid" checked={params.fill_hatching} onChange={(v) => recipe({ fill_hatching: v })} />
            <Check label="Even out background shading" checked={params.normalize_background} onChange={(v) => recipe({ normalize_background: v })} />
            <Check label="Increase contrast" checked={params.enhance_contrast} onChange={(v) => recipe({ enhance_contrast: v })} />
            <Check label="Reduce noise" hint="Can remove very thin lines." checked={params.denoise} onChange={(v) => recipe({ denoise: v })} />
            <Check
              label="Ignore light grey marks"
              hint="Grid lines and watermarks. Faint linework is lost too."
              checked={params.remove_light_background != null}
              onChange={(v) => recipe({ remove_light_background: v ? 200 : null })}
            />
            <label className="field">
              <span>Ink detection</span>
              <select
                value={params.threshold.method}
                onChange={(e) => {
                  const method = e.target.value;
                  recipe({
                    threshold:
                      method === "sauvola"
                        ? { method, window: 31, k: 0.2 }
                        : method === "fixed"
                          ? { method, level: 160 }
                          : { method: method as "auto" | "otsu" },
                  });
                }}
              >
                <option value="auto">Automatic</option>
                <option value="otsu">One level for the page</option>
                <option value="sauvola">Adapts to local shading</option>
                <option value="fixed">Fixed level</option>
              </select>
            </label>
            {params.threshold.method === "fixed" && (
              <NumberField label="Level" value={String(params.threshold.level)} onCommit={(v) => recipe({ threshold: { method: "fixed", level: Math.min(254, Math.max(1, Math.round(v))) } })} />
            )}
            <NumberField label="Remove specks below" value={String(params.min_component_px)} suffix="px" onCommit={(v) => recipe({ min_component_px: Math.max(0, Math.round(v)) })} />
            <NumberField label="Close line breaks up to" value={String(params.close_gaps_px)} suffix="px" onCommit={(v) => recipe({ close_gaps_px: Math.min(20, Math.max(0, Math.round(v))) })} />
          </fieldset>
        )}

        <fieldset>
          <legend>Reconstruction</legend>
          <Check label="Find rooms" checked={options.detect_rooms} onChange={(detect_rooms) => update({ detect_rooms })} />
          {!vectorPage && (
            <Check
              label="Read dimensions and room names"
              hint="Runs on this computer. Check what it reads."
              checked={options.read_text}
              onChange={(read_text) => update({ read_text })}
            />
          )}
          <Check
            label="Square nearly right-angled walls"
            hint="Diagonal and curved walls are kept as drawn."
            checked={options.orthogonalize}
            onChange={(orthogonalize) => update({ orthogonalize })}
          />
          <Check label="Keep unrecognised shapes" checked={options.keep_unclassified} onChange={(keep_unclassified) => update({ keep_unclassified })} />
        </fieldset>

        {progress ? (
          <div className="progress" role="status">
            <progress value={progress.fraction} max={1} />
            <span>{progress.stage}</span>
            <button type="button" onClick={() => useStore.getState().cancel()}>
              Cancel
            </button>
          </div>
        ) : (
          <>
            {doc && <p className="warning">Converting again replaces the current geometry and its edit history.</p>}
            <div className="row actions">
              <button type="button" className="primary" onClick={() => useStore.getState().convert()}>
                Convert to geometry
              </button>
              <button type="button" onClick={() => set({ options: { ...DEFAULT_CONVERT, page: options.page } })}>
                Reset
              </button>
              {doc && (
                <button type="button" onClick={() => set({ preparing: false })}>
                  Back to drawing
                </button>
              )}
            </div>
          </>
        )}
      </form>
    </main>
  );
}
