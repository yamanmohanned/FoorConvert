#!/usr/bin/env python3
"""Synthetic floor plan generator with exact ground truth.

All drawings are original, procedurally generated content: no third-party
plans, fonts beyond the DejaVu family (permissive licence) or datasets are used.

Usage:
    python generate.py OUT_DIR --count 40 --seed 1000 --variant clean

Ground truth coordinates are pixels of the written image (x right, y down).
"""

from __future__ import annotations

import argparse
import io
import json
import math
import random
from dataclasses import dataclass, field
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

VARIANTS = ("clean", "outline", "degraded", "rotated", "combined")
SUPERSAMPLE = 3
FONT_PATHS = (
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "C:/Windows/Fonts/arial.ttf",
)
ROOM_NAMES = ("LIVING", "BEDROOM", "KITCHEN", "BATH", "OFFICE", "HALL", "DINING", "STORE", "STUDY")


@dataclass
class Opening:
    kind: str  # door | window | opening
    start: float  # distance along the wall, mm
    width: float
    hinge: str = "a"
    swing: int = 1  # +1: left of a->b in a y-up frame
    leaves: int = 1


@dataclass
class Wall:
    a: tuple[float, float]  # millimetres, y down
    b: tuple[float, float]
    t: float
    exterior: bool
    openings: list[Opening] = field(default_factory=list)

    @property
    def length(self) -> float:
        return math.dist(self.a, self.b)

    def point(self, s: float) -> tuple[float, float]:
        k = s / self.length
        return (self.a[0] + (self.b[0] - self.a[0]) * k, self.a[1] + (self.b[1] - self.a[1]) * k)


@dataclass
class ArcWall:
    center: tuple[float, float]
    radius: float
    start: float  # degrees, image convention (clockwise from +x)
    end: float
    t: float


@dataclass
class Plan:
    walls: list[Wall] = field(default_factory=list)
    arc_walls: list[ArcWall] = field(default_factory=list)
    columns: list[dict] = field(default_factory=list)
    stairs: list[list[tuple]] = field(default_factory=list)
    rooms: list[tuple[float, float, float, float]] = field(default_factory=list)  # net rects
    labels: list[tuple[str, tuple[float, float]]] = field(default_factory=list)
    dimensions: list[tuple[tuple, tuple, float]] = field(default_factory=list)
    size: tuple[float, float] = (0.0, 0.0)


def layout(rng: random.Random, curved: bool) -> Plan:
    plan = Plan()
    width = rng.randrange(8000, 16001, 500)
    height = rng.randrange(6000, 11001, 500)
    ext = rng.choice([200, 250, 300])
    inner = rng.choice([100, 120, 150])
    plan.size = (width, height)
    ox, oy = 0.0, 0.0

    # Exterior walls on their centre lines.
    top = Wall((ox, oy), (width, oy), ext, True)
    right = Wall((width, oy), (width, height), ext, True)
    bottom = Wall((width, height), (ox, height), ext, True)
    left = Wall((ox, height), (ox, oy), ext, True)
    plan.walls += [top, right, bottom, left]

    # Recursive partition of the interior.
    leaves: list[tuple[float, float, float, float]] = []
    partitions: list[Wall] = []

    def split(x0, y0, x1, y1, tx0, ty0, tx1, ty1, depth):
        w, h = x1 - x0, y1 - y0
        can_v, can_h = w >= 5200, h >= 5200
        if depth >= 3 or not (can_v or can_h) or (depth >= 1 and rng.random() < 0.25):
            leaves.append((x0 + tx0 / 2, y0 + ty0 / 2, x1 - tx1 / 2, y1 - ty1 / 2))
            return
        vertical = can_v and (not can_h or w > h or rng.random() < 0.3)
        if vertical:
            x = x0 + round(rng.uniform(0.38, 0.62) * w / 50) * 50
            partitions.append(Wall((x, y0), (x, y1), inner, False))
            split(x0, y0, x, y1, tx0, ty0, inner, ty1, depth + 1)
            split(x, y0, x1, y1, inner, ty0, tx1, ty1, depth + 1)
        else:
            y = y0 + round(rng.uniform(0.38, 0.62) * h / 50) * 50
            partitions.append(Wall((x0, y), (x1, y), inner, False))
            split(x0, y0, x1, y, tx0, ty0, tx1, inner, depth + 1)
            split(x0, y, x1, y1, tx0, inner, tx1, ty1, depth + 1)

    split(0, 0, width, height, ext, ext, ext, ext, 0)
    plan.walls += partitions
    plan.rooms = leaves

    def junctions(wall: Wall) -> list[float]:
        """Distances along `wall` where other walls meet it."""
        out = [0.0, wall.length]
        horizontal = abs(wall.a[1] - wall.b[1]) < 1e-6
        for other in plan.walls:
            if other is wall:
                continue
            other_h = abs(other.a[1] - other.b[1]) < 1e-6
            if other_h == horizontal:
                continue
            for p in (other.a, other.b):
                off = abs(p[1] - wall.a[1]) if horizontal else abs(p[0] - wall.a[0])
                along = abs(p[0] - wall.a[0]) if horizontal else abs(p[1] - wall.a[1])
                lo, hi = sorted((wall.a[0], wall.b[0]) if horizontal else (wall.a[1], wall.b[1]))
                coord = p[0] if horizontal else p[1]
                if off < 1e-6 and lo - 1e-6 <= coord <= hi + 1e-6:
                    out.append(along)
        return sorted(set(out))

    def place(wall: Wall, kind: str, width_mm: float) -> bool:
        cuts = junctions(wall)
        spans = [(a + ext / 2 + 180, b - ext / 2 - 180) for a, b in zip(cuts, cuts[1:])]
        spans = [s for s in spans if s[1] - s[0] >= width_mm]
        rng.shuffle(spans)
        for lo, hi in spans:
            start = rng.uniform(lo, hi - width_mm)
            clash = any(start < o.start + o.width + 300 and start + width_mm + 300 > o.start for o in wall.openings)
            if clash:
                continue
            opening = Opening(kind, start, width_mm, rng.choice("ab"), rng.choice((1, -1)))
            if kind == "door" and width_mm >= 1400:
                opening.leaves = 2
            wall.openings.append(opening)
            return True
        return False

    for wall in partitions:
        roll = rng.random()
        if roll < 0.82:
            place(wall, "door", rng.choice([800, 900, 1000]))
        elif roll < 0.9:
            place(wall, "door", 1600)
        else:
            place(wall, "opening", rng.choice([1200, 1500]))
    exterior = [top, right, bottom, left]
    place(rng.choice(exterior), "door", rng.choice([1000, 1100]))
    for wall in exterior:
        for _ in range(rng.randint(1, 3)):
            place(wall, "window", rng.choice([900, 1200, 1500, 1800, 2400]))

    # Free-standing columns and a stair in roomy leaves.
    big = sorted(leaves, key=lambda r: -(r[2] - r[0]) * (r[3] - r[1]))
    if big and rng.random() < 0.6:
        x0, y0, x1, y1 = big[0]
        if x1 - x0 > 3600 and y1 - y0 > 3000:
            size = rng.choice([300, 350, 400])
            round_col = rng.random() < 0.3
            for fx in (0.34, 0.66):
                cx, cy = x0 + (x1 - x0) * fx, y0 + (y1 - y0) * 0.5
                plan.columns.append({"center": (cx, cy), "size": size, "round": round_col})
    if len(big) > 1 and rng.random() < 0.55:
        x0, y0, x1, y1 = big[1]
        step, run = 270, 1000
        n = min(int((y1 - y0 - 1400) // step), 12)
        if n >= 6 and x1 - x0 > run + 1200:
            sx = x0 + 60
            sy = y0 + 700
            plan.stairs.append([((sx, sy + i * step), (sx + run, sy + i * step)) for i in range(n)])

    if curved:
        # A curved bay closing a garden terrace below the building.
        chord = min(width * 0.5, 5000)
        cx = width / 2
        half = chord / 2
        depth = rng.uniform(0.45, 0.8) * half
        radius = (half * half + depth * depth) / (2 * depth)
        cy = height - (radius - depth)
        ang = math.degrees(math.asin(half / radius))
        plan.arc_walls.append(ArcWall((cx, cy), radius, 90 - ang, 90 + ang, ext))

    for i, (x0, y0, x1, y1) in enumerate(leaves):
        if x1 - x0 > 1800 and y1 - y0 > 1000:
            plan.labels.append((rng.choice(ROOM_NAMES), ((x0 + x1) / 2, y0 + (y1 - y0) * 0.22)))

    off = 900
    plan.dimensions.append(((0, -off), (width, -off), width))
    plan.dimensions.append(((-off, 0), (-off, height), height))
    return plan


@dataclass
class Style:
    px_per_mm: float
    line: int
    solid: bool
    fill: int
    margin_mm: float = 1500


def render(plan: Plan, style: Style) -> tuple[Image.Image, dict]:
    s = style.px_per_mm * SUPERSAMPLE
    depth = 0.0
    if plan.arc_walls:
        a = plan.arc_walls[0]
        depth = max(0.0, a.center[1] + a.radius - plan.size[1])
    w = int((plan.size[0] + 2 * style.margin_mm) * s)
    h = int((plan.size[1] + 2 * style.margin_mm + depth) * s)
    w -= w % SUPERSAMPLE
    h -= h % SUPERSAMPLE
    img = Image.new("L", (w, h), 255)
    d = ImageDraw.Draw(img)

    def T(p):
        return ((p[0] + style.margin_mm) * s, (p[1] + style.margin_mm) * s)

    line = style.line * SUPERSAMPLE

    def rect_of(a, b, t, extend):
        ux, uy = (b[0] - a[0]), (b[1] - a[1])
        n = math.hypot(ux, uy)
        ux, uy = ux / n, uy / n
        nx, ny = -uy, ux
        a2 = (a[0] - ux * extend, a[1] - uy * extend)
        b2 = (b[0] + ux * extend, b[1] + uy * extend)
        h2 = t / 2
        return [
            (a2[0] + nx * h2, a2[1] + ny * h2),
            (b2[0] + nx * h2, b2[1] + ny * h2),
            (b2[0] - nx * h2, b2[1] - ny * h2),
            (a2[0] - nx * h2, a2[1] - ny * h2),
        ]

    # Wall bodies on a mask so that outlines follow the union.
    body = Image.new("L", (w, h), 0)
    bd = ImageDraw.Draw(body)
    for wall in plan.walls:
        bd.polygon([T(p) for p in rect_of(wall.a, wall.b, wall.t, wall.t / 2 if wall.exterior else 0)], fill=255)
    for arc in plan.arc_walls:
        pts_out, pts_in = [], []
        for i in range(181):
            ang = math.radians(arc.start + (arc.end - arc.start) * i / 180)
            for r, lst in ((arc.radius + arc.t / 2, pts_out), (arc.radius - arc.t / 2, pts_in)):
                lst.append(T((arc.center[0] + r * math.cos(ang), arc.center[1] + r * math.sin(ang))))
        bd.polygon(pts_out + pts_in[::-1], fill=255)
    for wall in plan.walls:
        for o in wall.openings:
            a, b = wall.point(o.start), wall.point(o.start + o.width)
            bd.polygon([T(p) for p in rect_of(a, b, wall.t + 2 / s, 0)], fill=0)

    mask = np.asarray(body) > 127
    inner = np.asarray(body.filter(ImageFilter.MinFilter(line * 2 + 1))) > 127
    canvas = np.array(img)
    if style.solid:
        canvas[mask] = style.fill
        if style.fill > 60:
            canvas[mask & ~inner] = 20
    else:
        canvas[mask & ~inner] = 20
    img = Image.fromarray(canvas)
    d = ImageDraw.Draw(img)

    truth_doors, truth_windows, truth_openings = [], [], []
    for wall in plan.walls:
        ux = (wall.b[0] - wall.a[0]) / wall.length
        uy = (wall.b[1] - wall.a[1]) / wall.length
        nx, ny = -uy, ux  # in image coordinates this is to the right of a->b on screen
        for o in wall.openings:
            a, b = wall.point(o.start), wall.point(o.start + o.width)
            entry = {"a": [c / SUPERSAMPLE for c in T(a)], "b": [c / SUPERSAMPLE for c in T(b)],
                     "thickness": wall.t * style.px_per_mm}
            if o.kind == "window":
                half = wall.t / 2 - style.line / style.px_per_mm / 2
                for off in (-half, 0.0, half):
                    d.line([T((a[0] + nx * off, a[1] + ny * off)), T((b[0] + nx * off, b[1] + ny * off))],
                           fill=20, width=line)
                truth_windows.append(entry)
            elif o.kind == "door":
                # swing +1 means left of a->b with y up, i.e. -n in image coords.
                side = -o.swing
                leaf = o.width / o.leaves
                hinges = [(a, ux, uy), (b, -ux, -uy)]
                if o.leaves == 1:
                    hinges = [hinges[0] if o.hinge == "a" else hinges[1]]
                for hinge, dx, dy in hinges:
                    tip = (hinge[0] + nx * side * leaf, hinge[1] + ny * side * leaf)
                    d.line([T(hinge), T(tip)], fill=20, width=line)
                    a0 = math.degrees(math.atan2(dy, dx))
                    a1 = math.degrees(math.atan2(ny * side, nx * side))
                    start, end = (a0, a1) if (a1 - a0) % 360 < 180 else (a1, a0)
                    cx, cy = T(hinge)
                    r = leaf * s
                    d.arc([cx - r - line / 2, cy - r - line / 2, cx + r + line / 2, cy + r + line / 2],
                          start, end, fill=20, width=line)
                entry.update(hinge=o.hinge, swing=o.swing, leaves=o.leaves)
                truth_doors.append(entry)
            else:
                truth_openings.append(entry)

    columns = []
    for c in plan.columns:
        cx, cy = c["center"]
        half = c["size"] / 2
        box = [T((cx - half, cy - half)), T((cx + half, cy + half))]
        if c["round"]:
            d.ellipse([box[0], box[1]], fill=style.fill if style.solid else 20)
        else:
            d.rectangle([box[0], box[1]], fill=style.fill if style.solid else 20)
        columns.append({"center": [v / SUPERSAMPLE for v in T((cx, cy))], "size": c["size"] * style.px_per_mm,
                        "round": c["round"]})

    stairs = []
    for flight in plan.stairs:
        for a, b in flight:
            d.line([T(a), T(b)], fill=20, width=line)
        stairs.append([[[v / SUPERSAMPLE for v in T(a)], [v / SUPERSAMPLE for v in T(b)]] for a, b in flight])

    font_path = next((p for p in FONT_PATHS if Path(p).exists()), None)
    text_px = max(11, int(240 * style.px_per_mm)) * SUPERSAMPLE
    font = ImageFont.truetype(font_path, text_px) if font_path else ImageFont.load_default()
    texts = []
    for label, pos in plan.labels:
        d.text(T(pos), label, fill=20, font=font, anchor="mm")
        texts.append({"text": label, "center": [v / SUPERSAMPLE for v in T(pos)]})
    dims = []
    for a, b, value in plan.dimensions:
        d.line([T(a), T(b)], fill=20, width=line)
        for p in (a, b):
            x, y = T(p)
            tick = 120 * s
            d.line([(x - tick, y + tick), (x + tick, y - tick)], fill=20, width=line)
        mid = ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2)
        vertical = abs(a[0] - b[0]) < 1
        text = f"{int(value)}"
        if vertical:
            pos = (mid[0] - 300, mid[1])
        else:
            pos = (mid[0], mid[1] - 300)
        d.text(T(pos), text, fill=20, font=font, anchor="mm")
        dims.append({"a": [v / SUPERSAMPLE for v in T(a)], "b": [v / SUPERSAMPLE for v in T(b)], "mm": value})

    img = img.resize((w // SUPERSAMPLE, h // SUPERSAMPLE), Image.LANCZOS)

    def px(p):
        return [v / SUPERSAMPLE for v in T(p)]

    truth_walls = [{"a": px(wl.a), "b": px(wl.b), "thickness": wl.t * style.px_per_mm} for wl in plan.walls]
    truth_arcs = [
        {"center": px(a.center), "radius": a.radius * style.px_per_mm, "start": a.start, "end": a.end,
         "thickness": a.t * style.px_per_mm}
        for a in plan.arc_walls
    ]
    rooms = [[px((x0, y0)), px((x1, y0)), px((x1, y1)), px((x0, y1))] for x0, y0, x1, y1 in plan.rooms]
    truth = {
        "px_per_mm": style.px_per_mm,
        "walls": truth_walls,
        "arc_walls": truth_arcs,
        "doors": truth_doors,
        "windows": truth_windows,
        "openings": truth_openings,
        "columns": columns,
        "stairs": stairs,
        "rooms": rooms,
        "texts": texts,
        "dimensions": dims,
    }
    return img, truth


def map_truth(truth: dict, f) -> dict:
    """Apply a pixel transform to every coordinate in the ground truth."""
    def walk(node, key=None):
        if isinstance(node, dict):
            return {k: walk(v, k) for k, v in node.items()}
        if isinstance(node, list):
            if len(node) == 2 and all(isinstance(v, (int, float)) for v in node):
                return list(f(node[0], node[1]))
            return [walk(v, key) for v in node]
        return node

    return walk(truth)


def degrade(img: Image.Image, truth: dict, rng: random.Random, variant: str):
    nrng = np.random.default_rng(rng.randrange(2**32))
    if variant in ("rotated", "combined"):
        angle = rng.uniform(-6, 6) if variant == "rotated" else rng.uniform(-3, 3)
        w, h = img.size
        rotated = img.rotate(angle, resample=Image.BICUBIC, expand=True, fillcolor=255)
        nw, nh = rotated.size
        rad = math.radians(-angle)  # PIL rotates counter-clockwise on screen
        c, sn = math.cos(rad), math.sin(rad)

        def f(x, y):
            dx, dy = x - w / 2, y - h / 2
            return (c * dx - sn * dy + nw / 2, sn * dx + c * dy + nh / 2)

        truth = map_truth(truth, f)
        truth["rotation_deg"] = -angle
        for arc in truth["arc_walls"]:
            arc["start"] -= angle
            arc["end"] -= angle
        img = rotated
    if variant in ("degraded", "combined"):
        a = np.asarray(img).astype(np.float32)
        h, w = a.shape
        # Missing fragments on linework.
        for _ in range(rng.randint(30, 90)):
            x, y = rng.randrange(w - 4), rng.randrange(h - 4)
            a[y : y + rng.randint(1, 3), x : x + rng.randint(1, 3)] = 255
        # Uneven paper and a soft scan shadow.
        gx = np.linspace(0, 1, w, dtype=np.float32)
        gy = np.linspace(0, 1, h, dtype=np.float32)[:, None]
        direction = rng.uniform(0, 2 * math.pi)
        shade = 1.0 - rng.uniform(0.1, 0.32) * np.clip(math.cos(direction) * (gx - 0.5) + math.sin(direction) * (gy - 0.5) + 0.5, 0, 1)
        paper = rng.uniform(225, 250)
        a = a * (paper / 255.0) * shade
        a += nrng.normal(0, rng.uniform(4, 11), a.shape)
        speckle = nrng.random(a.shape)
        a[speckle < 0.0015] = 40
        a[speckle > 0.9985] = 255
        img = Image.fromarray(np.clip(a, 0, 255).astype(np.uint8))
        if rng.random() < 0.5:
            img = img.filter(ImageFilter.GaussianBlur(rng.uniform(0.3, 0.7)))
        buf = io.BytesIO()
        img.save(buf, "JPEG", quality=rng.randint(45, 75))
        img = Image.open(buf).convert("L")
    return img, truth


def make(seed: int, variant: str) -> tuple[Image.Image, dict]:
    rng = random.Random(seed)
    plan = layout(rng, curved=rng.random() < 0.2)
    solid = variant != "outline" and not (variant == "degraded" and rng.random() < 0.2)
    style = Style(
        px_per_mm=rng.uniform(0.07, 0.11),
        line=rng.choice((1, 2, 2)),
        solid=solid,
        fill=rng.choice((15, 15, 15, 110)),
    )
    img, truth = render(plan, style)
    img, truth = degrade(img, truth, rng, variant)
    truth.update(seed=seed, variant=variant, solid=solid, width=img.width, height=img.height)
    return img, truth


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("out", type=Path)
    ap.add_argument("--count", type=int, default=10)
    ap.add_argument("--seed", type=int, default=0)
    ap.add_argument("--variant", choices=VARIANTS, default="clean")
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    for i in range(args.count):
        seed = args.seed + i
        img, truth = make(seed, args.variant)
        stem = f"{args.variant}-{seed:05d}"
        img.save(args.out / f"{stem}.png")
        (args.out / f"{stem}.json").write_text(json.dumps(truth))
    print(f"wrote {args.count} {args.variant} plans to {args.out}")


if __name__ == "__main__":
    main()
