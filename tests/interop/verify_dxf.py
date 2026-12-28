#!/usr/bin/env python3
"""Verify DXF exports with an independent parser (ezdxf).

For each input drawing the command line tool writes a DXF and the JSON
geometry; the DXF is read strictly, audited, and compared with the JSON
entity by entity.

Usage:
    python tests/interop/verify_dxf.py --cli target/release/floorconvert-cli
"""

from __future__ import annotations

import argparse
import json
import math
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

import ezdxf

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "ml" / "synthetic-generator"))
import generate  # noqa: E402

TOLERANCE_MM = 1e-3


def vector_pdf(path: Path) -> None:
    """A small native-vector sheet with a dimension, so DIMENSION is covered."""
    from reportlab.pdfgen import canvas

    c = canvas.Canvas(str(path), pagesize=(500, 400))
    for rect in [(50, 50, 400, 10), (50, 290, 400, 10), (50, 60, 10, 230), (440, 60, 10, 230)]:
        c.rect(*rect, stroke=0, fill=1)
    c.setLineWidth(0.6)
    c.line(50, 330, 450, 330)
    for x in (50, 450):
        c.line(x - 5, 325, x + 5, 335)
    c.setFont("Helvetica", 10)
    c.drawString(236, 334, "10000")
    c.showPage()
    c.save()


def close(a, b) -> bool:
    return math.dist(a, b) <= TOLERANCE_MM


def check(dxf_path: Path, json_path: Path) -> list[str]:
    problems: list[str] = []
    report = json.loads(json_path.read_text())
    doc = report["document"]
    k = report["mm_per_unit"]
    dxf = ezdxf.readfile(dxf_path)  # strict: raises on structural errors
    audit = dxf.audit()
    problems += [f"audit: {e.message}" for e in audit.errors + audit.fixes]
    if dxf.header.get("$INSUNITS", 0) != (4 if k else 0):
        problems.append(f"unexpected $INSUNITS {dxf.header.get('$INSUNITS')}")
    k = k or 1.0
    at = lambda p: (p["x"] * k, p["y"] * k)

    space = list(dxf.modelspace())
    by_layer = lambda kind, layer: [e for e in space if e.dxftype() == kind and e.dxf.layer == layer]
    centre_lines = by_layer("LINE", "A-WALL-CENTER")
    centre_arcs = by_layer("ARC", "A-WALL-CENTER")
    entities = list(doc["entities"].values())
    counts = Counter(e["kind"] for e in entities)

    for e in entities:
        if e["kind"] != "wall":
            continue
        axis = e["axis"]
        if axis["type"] == "line":
            a, b = at(axis["a"]), at(axis["b"])
            if not any(close(a, tuple(l.dxf.start)[:2]) and close(b, tuple(l.dxf.end)[:2]) for l in centre_lines):
                problems.append(f"wall {e['id']}: centre line missing or moved")
        else:
            c, r = at(axis["center"]), axis["radius"] * k
            if not any(close(c, tuple(l.dxf.center)[:2]) and abs(r - l.dxf.radius) <= TOLERANCE_MM for l in centre_arcs):
                problems.append(f"wall {e['id']}: centre arc missing or moved")

    doors = [e for e in space if e.dxftype() == "INSERT" and e.dxf.layer == "A-DOOR"]
    # A double door is written as one block reference per leaf.
    leaves = sum(e["door"]["leaves"] for e in entities if e["kind"] == "door")
    if len(doors) != leaves:
        problems.append(f"{leaves} door leaves but {len(doors)} block references")

    circles = by_layer("CIRCLE", "A-COLUMN")
    for e in entities:
        if e["kind"] == "column" and e["column"]["shape"] == "round":
            c, r = at(e["column"]["center"]), e["column"]["radius"] * k
            if not any(close(c, tuple(o.dxf.center)[:2]) and abs(r - o.dxf.radius) <= TOLERANCE_MM for o in circles):
                problems.append(f"column {e['id']}: circle missing or moved")

    rooms = [[tuple(p[:2]) for p in e.get_points("xy")] for e in by_layer("LWPOLYLINE", "A-ROOM")]
    for e in entities:
        if e["kind"] == "room":
            ring = [at(p) for p in e["outline"]["outer"]]
            if not any(len(r) == len(ring) and all(close(p, q) for p, q in zip(ring, r)) for r in rooms):
                problems.append(f"room {e['id']}: outline missing or moved")

    dimensions = [e for e in space if e.dxftype() == "DIMENSION"]
    if len(dimensions) != counts["dimension"]:
        problems.append(f"{counts['dimension']} dimensions but {len(dimensions)} DIMENSION entities")
    return problems


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cli", type=Path, default=ROOT / "target/release/floorconvert-cli")
    ap.add_argument("--keep", type=Path, help="keep generated files here")
    args = ap.parse_args()
    work = args.keep or Path(tempfile.mkdtemp(prefix="fc-dxf-"))
    work.mkdir(parents=True, exist_ok=True)

    cases: list[tuple[str, Path, list[str]]] = []
    for seed, variant, extra in [(11, "clean", ["--mm-per-px", "10"]), (5, "outline", []), (3, "clean", [])]:
        img, _ = generate.make(seed, variant)
        path = work / f"{variant}-{seed}{'-cal' if extra else ''}.png"
        img.save(path)
        cases.append((path.stem, path, extra))
    pdf = work / "vector.pdf"
    vector_pdf(pdf)
    cases.append(("vector-pdf", pdf, ["--mm-per-px", "7.2"]))

    failed = 0
    for name, source, extra in cases:
        dxf, js = work / f"{name}.dxf", work / f"{name}.json"
        subprocess.run([str(args.cli), str(source), "-o", str(dxf), "-o", str(js), *extra], check=True,
                       capture_output=True)
        problems = check(dxf, js)
        doc = json.loads(js.read_text())["document"]
        summary = dict(sorted(Counter(e["kind"] for e in doc["entities"].values()).items()))
        print(f"{'FAIL' if problems else 'ok  '} {name}: {summary}")
        for p in problems:
            print("     ", p)
        failed += bool(problems)
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
