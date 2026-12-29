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

BASE_VARIANTS = ("clean", "outline", "degraded", "rotated", "combined")
# Harder conditions: a diagonal wall, half the resolution, furniture in the
# rooms, an uncorrected photograph, and a photograph of the sheet on a table.
HARD_VARIANTS = ("diagonal", "lowres", "furnished", "photo", "hatched", "desk")
VARIANTS = BASE_VARIANTS + HARD_VARIANTS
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
    # How far the drawn body runs past each end; None keeps the default.
    extend: tuple[float, float] | None = None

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


def layout(rng: random.Random, curved: bool, chamfer: bool = False) -> Plan:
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

    cut = 0.0
    if chamfer:
        # Replace the top right corner with a diagonal wall, if the room there
        # is large enough to lose it.
        for i, (x0, y0, x1, y1) in enumerate(leaves):
            if abs(x1 - (width - ext / 2)) < 1 and abs(y0 - ext / 2) < 1:
                size = min(x1 - x0, y1 - y0) - 700
                if size >= 900:
                    cut = round(min(size, rng.uniform(1200, 2200)) / 50) * 50
                    cut = min(cut, size + 400)
                    inset = ext / 2 * math.sqrt(2)
                    plan.rooms[i] = [
                        (x0, y0),
                        (width - cut - inset + ext / 2, y0),
                        (x1, cut + inset - ext / 2),
                        (x1, y1),
                        (x0, y1),
                    ]
        if cut:
            miter = ext / 2 * math.tan(math.pi / 8)
            top.b, top.extend = (width - cut, 0), (ext / 2, miter)
            right.a, right.extend = (width, cut), (miter, ext / 2)
            slant = Wall((width - cut, 0), (width, cut), ext, True, extend=(miter, miter))
            if slant.length > 1500:
                slant.openings.append(Opening("window", (slant.length - 900) / 2, 900))
            plan.walls.insert(4, slant)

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
    # A chamfered room is kept free of columns and stairs.
    big = sorted((r for r in leaves if len(r) == 4), key=lambda r: -(r[2] - r[0]) * (r[3] - r[1]))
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

    for i, room in enumerate(leaves):
        x0, y0, x1, y1 = bounds(room)
        if x1 - x0 > 1800 and y1 - y0 > 1000:
            plan.labels.append((rng.choice(ROOM_NAMES), ((x0 + x1) / 2, y0 + (y1 - y0) * 0.22)))

    off = 900
    plan.dimensions.append(((0, -off), (width, -off), width))
    plan.dimensions.append(((-off, 0), (-off, height), height))
    return plan


def bounds(room) -> tuple[float, float, float, float]:
    """Bounding box of a room given as a rectangle or as its corner points."""
    if len(room) == 4 and not isinstance(room[0], tuple):
        return room
    xs, ys = zip(*room)
    return min(xs), min(ys), max(xs), max(ys)


@dataclass
class Style:
    px_per_mm: float
    line: int
    solid: bool
    fill: int
    margin_mm: float = 1500
    # Outline walls filled with 45° hatching.
    hatch: bool = False
    # Vertical dimension values written bottom to top, as drafting standards ask.
    turned_dimensions: bool = False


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

    def rect_of(a, b, t, extend, extend_b=None):
        ux, uy = (b[0] - a[0]), (b[1] - a[1])
        n = math.hypot(ux, uy)
        ux, uy = ux / n, uy / n
        nx, ny = -uy, ux
        a2 = (a[0] - ux * extend, a[1] - uy * extend)
        far = extend if extend_b is None else extend_b
        b2 = (b[0] + ux * far, b[1] + uy * far)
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
        before, after = wall.extend or ((wall.t / 2,) * 2 if wall.exterior else (0, 0))
        bd.polygon([T(p) for p in rect_of(wall.a, wall.b, wall.t, before, after)], fill=255)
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
        if style.hatch:
            yy, xx = np.mgrid[0:h, 0:w]
            spacing = 7 * SUPERSAMPLE
            canvas[mask & ((xx + yy) % spacing < line)] = 20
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
        if vertical and style.turned_dimensions:
            box = font.getbbox(text)
            label = Image.new("L", (box[2] - box[0] + 4, box[3] - box[1] + 4), 0)
            ImageDraw.Draw(label).text((2 - box[0], 2 - box[1]), text, fill=255, font=font)
            label = label.transpose(Image.ROTATE_90)
            x, y = T(pos)
            img.paste(20, (int(x - label.width / 2), int(y - label.height / 2)), label)
        else:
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
    rooms = [
        [px(p) for p in room]
        if isinstance(room[0], tuple)
        else [px((room[0], room[1])), px((room[2], room[1])), px((room[2], room[3])), px((room[0], room[3]))]
        for room in plan.rooms
    ]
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


def furnish(img: Image.Image, truth: dict, rng: random.Random) -> Image.Image:
    """Thin-lined furniture inside rooms, which must not become walls or columns."""
    d = ImageDraw.Draw(img)
    k = truth["px_per_mm"]
    taken = [c["center"] for c in truth["columns"]] + [p for flight in truth["stairs"] for t in flight for p in t]
    for room in truth["rooms"]:
        xs, ys = zip(*room)
        x0, y0, x1, y1 = min(xs), min(ys), max(xs), max(ys)
        for _ in range(rng.randint(1, 4)):
            kind = rng.choice(("bed", "table", "sofa", "round", "counter"))
            w, h = {"bed": (1500, 2000), "table": (1400, 800), "sofa": (2000, 850),
                    "round": (900, 900), "counter": (1800, 600)}[kind]
            w, h = w * k, h * k
            if rng.random() < 0.5:
                w, h = h, w
            margin = 180 * k
            if x1 - x0 < w + 2 * margin or y1 - y0 < h + 2 * margin:
                continue
            x, y = rng.uniform(x0 + margin, x1 - margin - w), rng.uniform(y0 + margin, y1 - margin - h)
            if any(x - margin < px < x + w + margin and y - margin < py < y + h + margin for px, py in taken):
                continue
            taken.append((x + w / 2, y + h / 2))
            box = [x, y, x + w, y + h]
            if kind == "round":
                d.ellipse(box, outline=60)
                d.ellipse([x + w * 0.3, y + h * 0.3, x + w * 0.7, y + h * 0.7], outline=60)
                continue
            d.rectangle(box, outline=60)
            if kind == "bed":
                d.rectangle([x + w * 0.1, y + h * 0.06, x + w * 0.45, y + h * 0.22], outline=60)
                d.rectangle([x + w * 0.55, y + h * 0.06, x + w * 0.9, y + h * 0.22], outline=60)
            elif kind == "sofa":
                d.rectangle([x + w * 0.08, y + h * 0.25, x + w * 0.92, y + h * 0.92], outline=60)
            elif kind == "table":
                for fx in (0.25, 0.75):
                    d.rectangle([x + w * fx - 6, y - 14, x + w * fx + 6, y - 2], outline=60)
                    d.rectangle([x + w * fx - 6, y + h + 2, x + w * fx + 6, y + h + 14], outline=60)
            else:
                d.ellipse([x + w * 0.1, y + h * 0.2, x + w * 0.3, y + h * 0.8], outline=60)
                d.line([x + w * 0.5, y, x + w * 0.5, y + h], fill=60)
    return img


def photograph(img: Image.Image, truth: dict, rng: random.Random):
    """A hand-held photograph of the print: mild perspective, uneven light, noise."""
    w, h = img.size
    jitter = lambda: rng.uniform(0.0, 0.035)
    corners = [(w * jitter(), h * jitter()), (w * (1 - jitter()), h * jitter()),
               (w * (1 - jitter()), h * (1 - jitter())), (w * jitter(), h * (1 - jitter()))]
    source = [(0, 0), (w, 0), (w, h), (0, h)]

    def solve(a, b):
        rows, rhs = [], []
        for (x, y), (u, v) in zip(a, b):
            rows += [[x, y, 1, 0, 0, 0, -u * x, -u * y], [0, 0, 0, x, y, 1, -v * x, -v * y]]
            rhs += [u, v]
        return np.linalg.solve(np.array(rows, float), np.array(rhs, float))

    back = solve(corners, source)  # PIL maps output pixels to input pixels
    forward = solve(source, corners)
    img = img.transform((w, h), Image.PERSPECTIVE, tuple(back), resample=Image.BICUBIC, fillcolor=205)

    def f(x, y):
        a, b, c, d, e, g, p, q = forward
        n = p * x + q * y + 1
        return ((a * x + b * y + c) / n, (d * x + e * y + g) / n)

    truth = map_truth(truth, f)
    a = np.asarray(img).astype(np.float32)
    nrng = np.random.default_rng(rng.randrange(2**32))
    gx = np.linspace(0, 1, w, dtype=np.float32)
    gy = np.linspace(0, 1, h, dtype=np.float32)[:, None]
    a *= 0.96 - rng.uniform(0.12, 0.3) * (gx * rng.random() + gy * rng.random()) / 2
    a += nrng.normal(0, rng.uniform(3, 7), a.shape)
    img = Image.fromarray(np.clip(a, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.6))
    buf = io.BytesIO()
    img.save(buf, "JPEG", quality=rng.randint(65, 85))
    return Image.open(buf).convert("L"), truth


def on_desk(img: Image.Image, truth: dict, rng: random.Random):
    """The print lying on a darker table, photographed at an angle: the sheet is
    turned and foreshortened, and the table shows around it."""
    w, h = img.size
    # A pinhole camera looking at the sheet from a tilted position.
    focal = rng.uniform(1.0, 1.4) * max(w, h)
    tilt_x, tilt_y = (math.radians(rng.uniform(-18, 18)) for _ in range(2))
    spin = math.radians(rng.uniform(-8, 8))

    def rotate(a, b, angle):
        c, s = math.cos(angle), math.sin(angle)
        return c * a - s * b, s * a + c * b

    def project(x, y):
        px, py, pz = x - w / 2, y - h / 2, 0.0
        px, py = rotate(px, py, spin)
        py, pz = rotate(py, pz, tilt_x)
        px, pz = rotate(px, pz, tilt_y)
        pz += focal
        return focal * px / pz, focal * py / pz

    corners = [project(*c) for c in ((0, 0), (w, 0), (w, h), (0, h))]
    xs, ys = zip(*corners)
    margin = rng.uniform(0.03, 0.09) * max(w, h)
    left, top = min(xs) - margin, min(ys) - margin
    out_w, out_h = int(max(xs) + margin - left), int(max(ys) + margin - top)
    corners = [(x - left, y - top) for x, y in corners]

    def solve(a, b):
        rows, rhs = [], []
        for (x, y), (u, v) in zip(a, b):
            rows += [[x, y, 1, 0, 0, 0, -u * x, -u * y], [0, 0, 0, x, y, 1, -v * x, -v * y]]
            rhs += [u, v]
        return np.linalg.solve(np.array(rows, float), np.array(rhs, float))

    source = [(0, 0), (w, 0), (w, h), (0, h)]
    back = solve(corners, source)
    forward = solve(source, corners)
    size = (out_w, out_h)
    paper = img.transform(size, Image.PERSPECTIVE, tuple(back), resample=Image.BICUBIC, fillcolor=255)
    mask = Image.new("L", img.size, 255).transform(size, Image.PERSPECTIVE, tuple(back), resample=Image.BICUBIC, fillcolor=0)

    nrng = np.random.default_rng(rng.randrange(2**32))
    grain = Image.fromarray(nrng.integers(0, 255, (out_h // 6 + 1, out_w // 3 + 1), dtype=np.uint8))
    grain = np.asarray(grain.resize(size, Image.BILINEAR)).astype(np.float32)
    table = Image.fromarray(np.clip(rng.uniform(55, 150) + (grain - 128) * 0.25, 0, 255).astype(np.uint8))
    table.paste(paper, (0, 0), mask)

    def f(x, y):
        a, b, c, d, e, g, p, q = forward
        n = p * x + q * y + 1
        return ((a * x + b * y + c) / n, (d * x + e * y + g) / n)

    truth = map_truth(truth, f)
    a = np.asarray(table).astype(np.float32)
    gx = np.linspace(0, 1, out_w, dtype=np.float32)
    gy = np.linspace(0, 1, out_h, dtype=np.float32)[:, None]
    a *= 0.96 - rng.uniform(0.12, 0.3) * (gx * rng.random() + gy * rng.random()) / 2
    a += nrng.normal(0, rng.uniform(3, 7), a.shape)
    out = Image.fromarray(np.clip(a, 0, 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(0.6))
    buf = io.BytesIO()
    out.save(buf, "JPEG", quality=rng.randint(65, 85))
    return Image.open(buf).convert("L"), truth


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
    curved = rng.random() < 0.2 and variant not in HARD_VARIANTS
    plan = layout(rng, curved=curved, chamfer=variant == "diagonal")
    solid = variant not in ("outline", "hatched") and not (variant == "degraded" and rng.random() < 0.2)
    style = Style(
        px_per_mm=rng.uniform(0.07, 0.11),
        line=rng.choice((1, 2, 2)),
        solid=solid,
        fill=rng.choice((15, 15, 15, 110)),
    )
    style.turned_dimensions = variant in HARD_VARIANTS
    style.hatch = variant == "hatched"
    if variant == "lowres":
        style.px_per_mm *= 0.55
        style.line = 1
    img, truth = render(plan, style)
    if variant == "furnished":
        img = furnish(img, truth, rng)
    if variant == "photo":
        img, truth = photograph(img, truth, rng)
    if variant == "desk":
        img, truth = on_desk(img, truth, rng)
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
