// GPU drawing of the document. Static geometry is rebuilt only when the
// document or theme changes; pan and zoom just move the container.

import "pixi.js/unsafe-eval"; // Lets PixiJS run under a CSP without eval.
import { Application, Assets, ColorMatrixFilter, Container, Graphics, Sprite, Text, type Texture } from "pixi.js";

import { dimensionPath, doorPath, strokes } from "../lib/snap";
import type { DocumentView, Entity, Point, Polygon } from "../types";
import type { Camera } from "./camera";

export interface Palette {
  wall: string;
  wallFill: string;
  opening: string;
  detail: string;
  text: string;
  review: string;
  selection: string;
  hover: string;
  snap: string;
}

export function readPalette(element: HTMLElement): Palette {
  const css = getComputedStyle(element);
  const v = (name: string) => css.getPropertyValue(name).trim();
  return {
    wall: v("--geometry"),
    wallFill: v("--geometry"),
    opening: v("--geometry-opening"),
    detail: v("--geometry-detail"),
    text: v("--text"),
    review: v("--review"),
    selection: v("--accent"),
    hover: v("--geometry-hover"),
    snap: v("--review"),
  };
}

/** Findings below this recognition confidence are drawn as "needs review". */
export const REVIEW_CONFIDENCE = 0.6;

export const needsReview = (e: Entity) =>
  e.review === "unreviewed" && ((e.confidence != null && e.confidence < REVIEW_CONFIDENCE) || e.kind === "unknown");

export interface Overlay {
  /** Lines in plan coordinates drawn while a tool is active. */
  lines: Point[][];
  marker: { point: Point; kind: string } | null;
  box: { a: Point; b: Point; crossing: boolean } | null;
  handles: Point[];
  label: { at: Point; text: string } | null;
}

export const EMPTY_OVERLAY: Overlay = { lines: [], marker: null, box: null, handles: [], label: null };

export class Renderer {
  private app = new Application();
  private world = new Container();
  private source: Sprite | null = null;
  private sourceUrl: string | null = null;
  private fills = new Graphics();
  private lines = new Graphics();
  private labels = new Container();
  private highlight = new Graphics();
  private overlay = new Graphics();
  private overlayText = new Text({ text: "", style: { fontSize: 12, fontFamily: "JetBrains Mono Variable" } });
  private height = 0;
  private frame = 0;
  private ready = false;
  private destroyed = false;

  async mount(host: HTMLElement) {
    await this.app.init({
      autoStart: false,
      antialias: true,
      backgroundAlpha: 0,
      resolution: window.devicePixelRatio || 1,
      autoDensity: true,
      preference: "webgl",
      resizeTo: host,
    });
    if (this.destroyed) return this.app.destroy(true);
    host.appendChild(this.app.canvas);
    this.world.addChild(this.fills, this.lines, this.labels);
    this.app.stage.addChild(this.world, this.highlight, this.overlay, this.overlayText);
    this.ready = true;
    this.invalidate();
  }

  destroy() {
    this.destroyed = true;
    cancelAnimationFrame(this.frame);
    if (this.ready) this.app.destroy(true, { children: true });
  }

  invalidate() {
    if (!this.ready || this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      this.app.render();
    });
  }

  resize() {
    if (!this.ready) return;
    this.app.resize();
    this.invalidate();
  }

  /**
   * `url` is null when the source is shown elsewhere or not at all. On a dark
   * canvas the plan is shown inverted (light ink on dark), so that geometry
   * stays legible on top of it. Only the display changes.
   */
  async setSource(url: string | null, opacity: number, invert: boolean) {
    if (url !== this.sourceUrl) {
      this.sourceUrl = url;
      this.source?.destroy();
      this.source = null;
      if (url) {
        const texture = await Assets.load<Texture>({ src: url, parser: "texture" });
        if (this.sourceUrl !== url || this.destroyed) return;
        this.source = new Sprite(texture);
        this.world.addChildAt(this.source, 0);
      }
    }
    if (this.source) {
      this.source.alpha = opacity;
      if (invert) {
        const filter = new ColorMatrixFilter();
        filter.negative(false);
        this.source.filters = [filter];
      } else {
        this.source.filters = [];
      }
    }
    this.invalidate();
  }

  private sheet = (p: Point) => ({ x: p.x, y: this.height - p.y });

  private path(g: Graphics, points: Point[], map: (p: Point) => Point) {
    points.forEach((p, i) => {
      const q = map(p);
      if (i === 0) g.moveTo(q.x, q.y);
      else g.lineTo(q.x, q.y);
    });
  }

  private polygon(g: Graphics, poly: Polygon, color: string, alpha: number) {
    g.poly(poly.outer.map(this.sheet)).fill({ color, alpha });
    if (poly.holes.length) {
      for (const hole of poly.holes) g.poly(hole.map(this.sheet));
      g.cut();
    }
  }

  setDocument(doc: DocumentView, palette: Palette) {
    this.height = doc.working_size[1];
    const visible = new Set(doc.layers.filter((l) => l.visible).map((l) => l.name));
    const { fills, lines } = this;
    fills.clear();
    lines.clear();
    this.labels.removeChildren().forEach((c) => c.destroy());

    const colorOf = (e: Entity) => {
      if (needsReview(e)) return palette.review;
      if (e.kind === "door" || e.kind === "window" || e.kind === "opening") return palette.opening;
      if (e.kind === "wall" || e.kind === "column") return palette.wall;
      return palette.detail;
    };

    if (visible.has("A-WALL")) {
      for (const body of doc.wall_bodies) this.polygon(fills, body, palette.wallFill, 0.22);
      for (const body of doc.wall_bodies) {
        for (const ring of [body.outer, ...body.holes]) {
          this.path(lines, [...ring, ring[0]], this.sheet);
          lines.stroke({ width: 1, color: palette.wall, pixelLine: true });
        }
      }
    }

    for (const e of doc.entities) {
      if (!visible.has(e.layer) || e.review === "rejected") continue;
      const color = colorOf(e);
      if (e.data.kind === "column") {
        for (const line of e.shapes.flatMap(strokes)) fills.poly(line.map(this.sheet)).fill({ color, alpha: 0.3 });
      }
      if (e.data.kind === "wall") {
        // The axis of a wall is shown faintly; its boundary comes from the joined bodies.
        if (visible.has("A-WALL-CENTER") || needsReview(e)) {
          for (const line of e.shapes.flatMap(strokes)) this.path(lines, line, this.sheet);
          lines.stroke({ width: 1, color, alpha: needsReview(e) ? 1 : 0.35, pixelLine: true });
        }
        continue;
      }
      const alpha = e.data.kind === "room" ? 0.45 : 1;
      for (const line of e.shapes.flatMap(strokes)) this.path(lines, line, this.sheet);
      lines.stroke({ width: 1, color, alpha, pixelLine: true });
      for (const shape of e.shapes) {
        if (shape.t === "text") {
          if (!visible.has("A-TEXT")) continue;
          this.addLabel(shape.content, shape.anchor, shape.height, shape.rotation, shape.centered, palette.text);
        } else if (shape.t === "dimension") {
          const { a, b } = dimensionPath(shape);
          const mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
          const angle = Math.atan2(b.y - a.y, b.x - a.x);
          const upright = angle > Math.PI / 2 || angle <= -Math.PI / 2 ? angle + Math.PI : angle;
          this.addLabel(shape.label, mid, shape.text_height, upright, true, palette.detail);
        }
      }
    }
    this.invalidate();
  }

  private addLabel(content: string, anchor: Point, height: number, rotation: number, centered: boolean, color: string) {
    const size = 48;
    const text = new Text({ text: content, style: { fontSize: size, fill: color, fontFamily: "Inter Variable" } });
    const at = this.sheet(anchor);
    text.anchor.set(centered ? 0.5 : 0, 0.8);
    text.position.set(at.x, at.y);
    text.rotation = -rotation;
    text.scale.set((height * 1.25) / size);
    this.labels.addChild(text);
  }

  setCamera(camera: Camera) {
    this.world.position.set(camera.x, camera.y);
    this.world.scale.set(camera.zoom);
    this.invalidate();
  }

  /** Selection, hover and tool feedback are drawn in screen space. */
  drawOverlay(camera: Camera, selected: Entity[], hover: Entity | null, overlay: Overlay, palette: Palette) {
    const screen = (p: Point) => ({
      x: p.x * camera.zoom + camera.x,
      y: (this.height - p.y) * camera.zoom + camera.y,
    });
    const h = this.highlight;
    h.clear();
    const mark = (e: Entity, color: string, width: number) => {
      const d = e.data;
      if (d.kind === "wall") {
        for (const line of e.shapes.flatMap(strokes)) this.path(h, line, screen);
        h.stroke({ width: Math.max(width, d.thickness * camera.zoom), color, alpha: 0.35, cap: "butt" });
      }
      if (d.kind === "door" || d.kind === "window" || d.kind === "opening") {
        const span = d.kind === "door" ? d.door : d.span;
        this.path(h, [span.a, span.b], screen);
        h.stroke({ width: Math.max(width, span.thickness * camera.zoom), color, alpha: 0.35, cap: "butt" });
      }
      for (const line of e.shapes.flatMap(strokes)) this.path(h, line, screen);
      h.stroke({ width, color });
      if (d.kind === "door") {
        for (const s of e.shapes) if (s.t === "door") this.path(h, doorPath(s).swing, screen);
        h.stroke({ width, color });
      }
      if (d.kind === "text" && e.bbox) {
        const a = screen(e.bbox.min);
        const b = screen(e.bbox.max);
        h.rect(a.x, b.y, b.x - a.x || 8, a.y - b.y || 8).stroke({ width, color });
      }
    };
    if (hover && !selected.includes(hover)) mark(hover, palette.hover, 1.5);
    selected.forEach((e) => mark(e, palette.selection, 2));

    const o = this.overlay;
    o.clear();
    for (const line of overlay.lines) this.path(o, line.map(screen), (p) => p);
    if (overlay.lines.length) o.stroke({ width: 1.5, color: palette.selection });
    for (const p of overlay.handles) {
      const q = screen(p);
      o.rect(q.x - 4, q.y - 4, 8, 8).fill(palette.selection).stroke({ width: 1, color: "#ffffff" });
    }
    if (overlay.box) {
      const a = screen(overlay.box.a);
      const b = screen(overlay.box.b);
      o.rect(Math.min(a.x, b.x), Math.min(a.y, b.y), Math.abs(a.x - b.x), Math.abs(a.y - b.y))
        .fill({ color: overlay.box.crossing ? palette.hover : palette.selection, alpha: 0.08 })
        .stroke({ width: 1, color: overlay.box.crossing ? palette.hover : palette.selection });
    }
    if (overlay.marker && overlay.marker.kind !== "none") {
      const q = screen(overlay.marker.point);
      const color = palette.snap;
      // Marker shapes follow drafting convention: square end, triangle middle, cross intersection.
      switch (overlay.marker.kind) {
        case "endpoint":
          o.rect(q.x - 5, q.y - 5, 10, 10);
          break;
        case "midpoint":
          o.poly([q.x - 6, q.y + 5, q.x + 6, q.y + 5, q.x, q.y - 6]);
          break;
        case "intersection":
          o.moveTo(q.x - 5, q.y - 5).lineTo(q.x + 5, q.y + 5).moveTo(q.x + 5, q.y - 5).lineTo(q.x - 5, q.y + 5);
          break;
        default:
          o.circle(q.x, q.y, 4);
      }
      o.stroke({ width: 1.5, color });
    }
    this.overlayText.visible = !!overlay.label;
    if (overlay.label) {
      const q = screen(overlay.label.at);
      this.overlayText.text = overlay.label.text;
      this.overlayText.style.fill = palette.selection;
      this.overlayText.position.set(q.x + 10, q.y - 20);
    }
    this.invalidate();
  }
}
