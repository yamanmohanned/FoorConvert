#!/usr/bin/env python3
"""Measure FloorConvert against synthetic ground truth.

Runs the release CLI on generated plans and reports recognition, geometry and
topology metrics per variant. Seed ranges keep tuning and reporting apart:

    1–999      development (used while tuning rules)
    5000–8999  test (reported)
    12000+     holdout (reported once per release candidate, never tuned on)

Usage:
    python evaluate.py --cli target/release/floorconvert-cli --split test --count 30
"""

from __future__ import annotations

import argparse
import json
import math
import statistics
import subprocess
import sys
import tempfile
import time
from collections import defaultdict
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "synthetic-generator"))
import generate  # noqa: E402

SPLITS = {"dev": 1, "test": 5000, "holdout": 12000}


def inverse_h(h):
    return np.linalg.inv(np.array(h))


class Prediction:
    """Entities mapped from plan units back to source pixels."""

    def __init__(self, doc: dict):
        height = doc["working_size"][1]
        inv = inverse_h(doc["source_to_working"])

        def src(p):
            v = inv @ np.array([p["x"], height - p["y"], 1.0])
            return (float(v[0] / v[2]), float(v[1] / v[2]))

        self.walls, self.arc_walls, self.doors, self.windows, self.openings = [], [], [], [], []
        self.columns, self.stairs, self.rooms = [], [], []
        self.dimensions, self.room_names = [], []
        for e in doc["entities"].values():
            kind = e["kind"]
            if kind == "wall":
                axis = e["axis"]
                if axis["type"] == "line":
                    self.walls.append({"a": src(axis["a"]), "b": src(axis["b"]), "thickness": e["thickness"]})
                else:
                    c = axis["center"]
                    pts = [
                        src({"x": c["x"] + axis["radius"] * math.cos(axis["start"] + axis["sweep"] * i / 90),
                             "y": c["y"] + axis["radius"] * math.sin(axis["start"] + axis["sweep"] * i / 90)})
                        for i in range(91)
                    ]
                    self.arc_walls.append({"points": pts, "thickness": e["thickness"]})
            elif kind in ("door", "window", "opening"):
                span = e["door"] if kind == "door" else e["span"]
                item = {"a": src(span["a"]), "b": src(span["b"]), "thickness": span["thickness"]}
                if kind == "door":
                    d = span
                    item.update(hinge=d["hinge"], swing=d["swing"], leaves=d["leaves"])
                getattr(self, kind + "s").append(item)
            elif kind == "column":
                col = e["column"]
                if col["shape"] == "round":
                    self.columns.append({"center": src(col["center"])})
                else:
                    pts = [src(p) for p in col["points"]]
                    xs, ys = zip(*pts)
                    self.columns.append({"center": ((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2)})
            elif kind == "stair":
                pts = [src(p) for t in e["treads"] for p in (t["a"], t["b"])]
                xs, ys = zip(*pts)
                self.stairs.append({"center": ((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2), "n": len(e["treads"])})
            elif kind == "room":
                self.rooms.append([src(p) for p in e["outline"]["outer"]])
                self.room_names.append(e.get("label", ""))
            elif kind == "dimension":
                a, b = src(e["p1"]), src(e["p2"])
                self.dimensions.append({"center": ((a[0] + b[0]) / 2, (a[1] + b[1]) / 2), "mm": e.get("stated_mm")})


def sample(a, b, step=3.0):
    n = max(2, int(math.dist(a, b) / step))
    return [(a[0] + (b[0] - a[0]) * (i + 0.5) / n, a[1] + (b[1] - a[1]) * (i + 0.5) / n) for i in range(n)]


def arc_points(arc):
    out = []
    for i in range(91):
        ang = math.radians(arc["start"] + (arc["end"] - arc["start"]) * i / 90)
        out.append((arc["center"][0] + arc["radius"] * math.cos(ang), arc["center"][1] + arc["radius"] * math.sin(ang)))
    return out


def point_segment(p, a, b):
    ax, ay = a
    dx, dy = b[0] - ax, b[1] - ay
    l2 = dx * dx + dy * dy
    t = 0.0 if l2 == 0 else max(0.0, min(1.0, ((p[0] - ax) * dx + (p[1] - ay) * dy) / l2))
    return math.hypot(p[0] - ax - t * dx, p[1] - ay - t * dy)


def segments_of(walls, arcs):
    segs = [(w["a"], w["b"], w["thickness"]) for w in walls]
    for arc in arcs:
        pts = arc.get("points") or arc_points(arc)
        segs += [(p, q, arc["thickness"]) for p, q in zip(pts, pts[1:])]
    return segs


def coverage(of, against):
    """Length fraction of `of` lying near `against`."""
    hit = total = 0
    for a, b, t in of:
        for p in sample(a, b):
            total += 1
            if any(point_segment(p, c, d) <= max(3.0, 0.35 * min(t, t2)) for c, d, t2 in against):
                hit += 1
    return hit, total


def match(truth, pred, distance):
    """Greedy one-to-one matching; returns index pairs."""
    cand = sorted(
        (d, i, j)
        for i, t in enumerate(truth)
        for j, p in enumerate(pred)
        if (d := distance(t, p)) is not None
    )
    used_t, used_p, out = set(), set(), []
    for _, i, j in cand:
        if i not in used_t and j not in used_p:
            used_t.add(i)
            used_p.add(j)
            out.append((i, j))
    return out


def span_distance(t, p):
    mt = ((t["a"][0] + t["b"][0]) / 2, (t["a"][1] + t["b"][1]) / 2)
    mp = ((p["a"][0] + p["b"][0]) / 2, (p["a"][1] + p["b"][1]) / 2)
    d = math.dist(mt, mp)
    return d if d <= 0.25 * math.dist(t["a"], t["b"]) else None


def center_distance(limit):
    def f(t, p):
        d = math.dist(t["center"], p["center"])
        return d if d <= limit else None
    return f


def raster(poly, size):
    img = Image.new("1", size, 0)
    ImageDraw.Draw(img).polygon(poly, fill=1)
    return np.asarray(img)


def evaluate_one(truth, doc, acc):
    pred = Prediction(doc)
    k = truth["px_per_mm"]

    ts = segments_of(truth["walls"], truth["arc_walls"])
    ps = segments_of(pred.walls, pred.arc_walls)
    h, n = coverage(ts, ps)
    acc["wall_recall_hit"] += h
    acc["wall_recall_n"] += n
    h, n = coverage(ps, ts)
    acc["wall_precision_hit"] += h
    acc["wall_precision_n"] += n

    # Junctions: ends of ground truth walls that touch another wall.
    ends = [p for w in pred.walls for p in (w["a"], w["b"])]
    for i, w in enumerate(truth["walls"]):
        for p in (w["a"], w["b"]):
            if not any(j != i and point_segment(p, o["a"], o["b"]) < 1.0 for j, o in enumerate(truth["walls"])):
                continue
            if ends:
                d = min(math.dist(p, q) for q in ends)
                if d <= 1.5 * w["thickness"]:
                    acc.setdefault("junction_err_mm", []).append(d / k)
                    acc["junction_hit"] += 1
            acc["junction_n"] += 1

    for pw in pred.walls:
        mid = ((pw["a"][0] + pw["b"][0]) / 2, (pw["a"][1] + pw["b"][1]) / 2)
        near = [w for w in truth["walls"] if point_segment(mid, w["a"], w["b"]) <= 0.35 * w["thickness"]]
        if near:
            w = near[0]
            acc.setdefault("thickness_err_mm", []).append(abs(pw["thickness"] - w["thickness"]) / k)
            a1 = math.atan2(pw["b"][1] - pw["a"][1], pw["b"][0] - pw["a"][0])
            a2 = math.atan2(w["b"][1] - w["a"][1], w["b"][0] - w["a"][0])
            diff = abs((a1 - a2 + math.pi / 2) % math.pi - math.pi / 2)
            if math.dist(pw["a"], pw["b"]) > 3 * w["thickness"]:
                acc.setdefault("angle_err_deg", []).append(math.degrees(diff))

    for name in ("doors", "windows", "openings"):
        t, p = truth[name], getattr(pred, name)
        pairs = match(t, p, span_distance)
        acc[f"{name}_tp"] += len(pairs)
        acc[f"{name}_truth"] += len(t)
        acc[f"{name}_pred"] += len(p)
        for i, j in pairs:
            acc.setdefault(f"{name}_width_err_mm", []).append(
                abs(math.dist(t[i]["a"], t[i]["b"]) - math.dist(p[j]["a"], p[j]["b"])) / k)
            if name == "doors":
                # Same swing side and hinge position, independent of a/b order.
                tt, pp = t[i], p[j]
                same = (tt["a"][0] - tt["b"][0]) * (pp["a"][0] - pp["b"][0]) + (tt["a"][1] - tt["b"][1]) * (pp["a"][1] - pp["b"][1]) > 0
                acc["door_leaves_ok"] += tt["leaves"] == pp["leaves"]
                if tt["leaves"] == 1 and pp["leaves"] == 1:
                    hinge = pp["hinge"] if same else {"a": "b", "b": "a"}[pp["hinge"]]
                    swing = pp["swing"] if same else -pp["swing"]
                    acc["door_hinge_ok"] += hinge == tt["hinge"]
                    acc["door_swing_ok"] += swing == tt["swing"]
                    acc["door_orient_n"] += 1
                else:
                    acc["door_double_swing_n"] += 1

    size_of_column = max((c["size"] for c in truth["columns"]), default=20)
    pairs = match(truth["columns"], pred.columns, center_distance(size_of_column * 0.5))
    acc["columns_tp"] += len(pairs)
    acc["columns_truth"] += len(truth["columns"])
    acc["columns_pred"] += len(pred.columns)

    flights = []
    for f in truth["stairs"]:
        pts = [p for t in f for p in t]
        xs, ys = zip(*pts)
        flights.append({"center": ((min(xs) + max(xs)) / 2, (min(ys) + max(ys)) / 2), "r": max(max(xs) - min(xs), max(ys) - min(ys))})
    pairs = match(flights, pred.stairs, lambda t, p: (d if (d := math.dist(t["center"], p["center"])) < t["r"] * 0.3 else None))
    acc["stairs_tp"] += len(pairs)
    acc["stairs_truth"] += len(flights)
    acc["stairs_pred"] += len(pred.stairs)

    size = (truth["width"], truth["height"])
    tr = [raster([tuple(p) for p in r], size) for r in truth["rooms"]]
    pr = [raster(r, size) for r in pred.rooms]

    def iou(a, b):
        u = np.logical_or(a, b).sum()
        return float(np.logical_and(a, b).sum() / u) if u else 0.0

    ious = [[iou(a, b) for b in pr] for a in tr]
    pairs = match(range(len(tr)), range(len(pr)), lambda i, j: (1 - ious[i][j]) if ious[i][j] >= 0.8 else None)
    acc["rooms_tp"] += len(pairs)
    acc["rooms_truth"] += len(tr)
    acc["rooms_pred"] += len(pr)
    for i, j in pairs:
        acc.setdefault("room_iou", []).append(ious[i][j])
        inside = [t["text"] for t in truth["texts"] if tr[i][int(t["center"][1]), int(t["center"][0])]]
        if inside:
            acc["room_names_truth"] += 1
            acc["room_names_right"] += pred.room_names[j] in inside
            acc["room_names_wrong"] += bool(pred.room_names[j]) and pred.room_names[j] not in inside

    lines = [{"center": ((t["a"][0] + t["b"][0]) / 2, (t["a"][1] + t["b"][1]) / 2), "mm": t["mm"]}
             for t in truth["dimensions"]]
    pairs = match(lines, pred.dimensions, center_distance(0.03 * max(size)))
    right = sum(pred.dimensions[j]["mm"] == lines[i]["mm"] for i, j in pairs)
    acc["dimensions_truth"] += len(lines)
    acc["dimensions_right"] += right
    acc["dimensions_wrong"] += len(pred.dimensions) - right


def prf(tp, truth, pred):
    p = tp / pred if pred else float("nan")
    r = tp / truth if truth else float("nan")
    f = 2 * p * r / (p + r) if (p + r) > 0 else 0.0
    return {"precision": round(p, 3), "recall": round(r, 3), "f1": round(f, 3), "n_truth": truth}


def quantiles(values):
    if not values:
        return None
    v = sorted(values)
    return {"median": round(statistics.median(v), 2), "p95": round(v[min(len(v) - 1, int(0.95 * len(v)))], 2), "n": len(v)}


def summarise(acc, times):
    wp = acc["wall_precision_hit"] / max(1, acc["wall_precision_n"])
    wr = acc["wall_recall_hit"] / max(1, acc["wall_recall_n"])
    out = {
        "plans": acc["plans"],
        "failures": acc["failures"],
        "wall_length": {"precision": round(wp, 3), "recall": round(wr, 3), "f1": round(2 * wp * wr / max(1e-9, wp + wr), 3)},
        "junction_recall": round(acc["junction_hit"] / max(1, acc["junction_n"]), 3),
        "junction_error_mm": quantiles(acc.get("junction_err_mm")),
        "thickness_error_mm": quantiles(acc.get("thickness_err_mm")),
        "angle_error_deg": quantiles(acc.get("angle_err_deg")),
    }
    for name in ("doors", "windows", "openings", "columns", "stairs", "rooms"):
        out[name] = prf(acc[f"{name}_tp"], acc[f"{name}_truth"], acc[f"{name}_pred"])
    out["door_width_error_mm"] = quantiles(acc.get("doors_width_err_mm"))
    out["window_width_error_mm"] = quantiles(acc.get("windows_width_err_mm"))
    n = acc["door_orient_n"]
    out["door_hinge_accuracy"] = round(acc["door_hinge_ok"] / n, 3) if n else None
    out["door_swing_accuracy"] = round(acc["door_swing_ok"] / n, 3) if n else None
    out["room_iou"] = quantiles(acc.get("room_iou"))
    out["dimension_values"] = {"read": acc["dimensions_right"], "wrong": acc["dimensions_wrong"], "n_truth": acc["dimensions_truth"]}
    out["room_names"] = {"read": acc["room_names_right"], "wrong": acc["room_names_wrong"], "n_truth": acc["room_names_truth"]}
    out["cli_seconds"] = quantiles(times)
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cli", type=Path, default=Path("target/release/floorconvert-cli"))
    ap.add_argument("--split", choices=SPLITS, default="dev")
    ap.add_argument("--count", type=int, default=20)
    ap.add_argument("--variants", nargs="*", default=list(generate.VARIANTS))
    ap.add_argument("--work", type=Path, help="keep generated files here")
    ap.add_argument("--json", type=Path, help="write the report here")
    ap.add_argument("--per-plan", action="store_true", help="print the worst plans")
    args = ap.parse_args()

    work = args.work or Path(tempfile.mkdtemp(prefix="fc-eval-"))
    work.mkdir(parents=True, exist_ok=True)
    report = {"split": args.split, "count_per_variant": args.count, "variants": {}}
    for variant in args.variants:
        acc = defaultdict(int)
        times, scores = [], []
        for i in range(args.count):
            seed = SPLITS[args.split] + i
            img, truth = generate.make(seed, variant)
            png = work / f"{variant}-{seed}.png"
            out = png.with_suffix(".doc.json")
            img.save(png)
            start = time.perf_counter()
            run = subprocess.run([str(args.cli), str(png), "-o", str(out)], capture_output=True, text=True)
            times.append(time.perf_counter() - start)
            acc["plans"] += 1
            if run.returncode != 0:
                acc["failures"] += 1
                print(f"FAILED {png.name}: {run.stderr.strip()}", file=sys.stderr)
                continue
            doc = json.loads(out.read_text())["document"]
            before = dict(acc)
            evaluate_one(truth, doc, acc)
            if args.per_plan:
                missed = sum((acc[f"{n}_truth"] - before.get(f"{n}_truth", 0)) - (acc[f"{n}_tp"] - before.get(f"{n}_tp", 0))
                             for n in ("doors", "windows", "rooms", "columns"))
                extra = sum((acc[f"{n}_pred"] - before.get(f"{n}_pred", 0)) - (acc[f"{n}_tp"] - before.get(f"{n}_tp", 0))
                            for n in ("doors", "windows", "openings", "rooms", "columns", "stairs"))
                scores.append((missed + extra, png.name, missed, extra))
        report["variants"][variant] = summarise(acc, times)
        if args.per_plan:
            for total, name, missed, extra in sorted(scores, reverse=True)[:5]:
                print(f"  {variant} {name}: missed={missed} spurious={extra}")
    text = json.dumps(report, indent=2)
    if args.json:
        args.json.write_text(text + "\n")
    for variant, r in report["variants"].items():
        print(f"== {variant}: plans={r['plans']} failures={r['failures']}")
        print(f"   walls F1={r['wall_length']['f1']} (P={r['wall_length']['precision']} R={r['wall_length']['recall']})"
              f"  junction recall={r['junction_recall']} err={r['junction_error_mm']}")
        print("   " + "  ".join(f"{n} F1={r[n]['f1']}(P={r[n]['precision']},R={r[n]['recall']})" for n in ("doors", "windows", "openings")))
        print("   " + "  ".join(f"{n} F1={r[n]['f1']}(P={r[n]['precision']},R={r[n]['recall']})" for n in ("columns", "stairs", "rooms")))
        print(f"   dimensions {r['dimension_values']}  room names {r['room_names']}")
        print(f"   hinge={r['door_hinge_accuracy']} swing={r['door_swing_accuracy']} thick_mm={r['thickness_error_mm']} time_s={r['cli_seconds']}")


if __name__ == "__main__":
    main()
