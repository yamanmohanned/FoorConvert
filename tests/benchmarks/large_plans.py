#!/usr/bin/env python3
"""Time and peak memory of conversion as the sheet grows.

Sheets are grids of generated plans, so content grows with area. Each run is a
separate process of the release command line tool.

    python tests/benchmarks/large_plans.py --cli target/release/floorconvert-cli
"""

from __future__ import annotations

import argparse
import json
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from PIL import Image

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "ml" / "synthetic-generator"))
import generate  # noqa: E402

# Runs one conversion in a child of its own so that peak memory is per run.
PROBE = """
import json, resource, subprocess, sys, time
start = time.perf_counter()
done = subprocess.run(sys.argv[1:], capture_output=True, text=True)
seconds = time.perf_counter() - start
peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
print(json.dumps({"code": done.returncode, "seconds": seconds, "peak_kb": peak,
                  "stdout": done.stdout, "stderr": done.stderr[-2000:]}))
"""


def sheet(tiles: int) -> Image.Image:
    plans = [generate.make(100 + i, "clean")[0].convert("L") for i in range(tiles * tiles)]
    width, height = max(p.width for p in plans), max(p.height for p in plans)
    out = Image.new("L", (width * tiles, height * tiles), 255)
    for i, plan in enumerate(plans):
        out.paste(plan, ((i % tiles) * width, (i // tiles) * height))
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cli", required=True, type=Path)
    parser.add_argument("--runs", type=int, default=5)
    args = parser.parse_args()
    print("| Sheet (px) | Megapixels | Objects | Time median (s) | Time worst (s) | Peak memory (MB) |")
    print("| --- | --- | --- | --- | --- | --- |")
    with tempfile.TemporaryDirectory() as work:
        for tiles in (1, 2, 3, 4, 5):
            image = sheet(tiles)
            png = Path(work) / f"sheet{tiles}.png"
            image.save(png)
            results = []
            for _ in range(args.runs):
                command = [str(args.cli.resolve()), str(png), "-o", str(Path(work) / "out.json")]
                probe = subprocess.run([sys.executable, "-c", PROBE, *command], capture_output=True, text=True, check=True)
                result = json.loads(probe.stdout)
                if result["code"] != 0:
                    print(result["stderr"])
                    return 1
                results.append(result)
            document = json.loads((Path(work) / "out.json").read_text())["document"]
            seconds = [r["seconds"] for r in results]
            print(
                f"| {image.width}×{image.height} | {image.width * image.height / 1e6:.1f} "
                f"| {len(document['entities'])} | {statistics.median(seconds):.2f} | {max(seconds):.2f} "
                f"| {max(r['peak_kb'] for r in results) / 1024:.0f} |",
                flush=True,
            )
    return 0


if __name__ == "__main__":
    sys.exit(main())
