# Benchmarks

All figures come from the commands shown, on a cloud container with 4 vCPUs
(Intel Xeon 2.30 GHz) and 15 GB of memory, Linux, release build, 2026-12-28.
Windows performance has not been measured.

**All recognition figures are on synthetic drawings.** They show that the pipeline does
what it was built to do on clean, known conventions. They are not an estimate of accuracy
on real plans, which has not been measured.

## Data splits

| Split | Seeds | Use |
| --- | --- | --- |
| dev | 1–999 | Rule tuning |
| test | 5000–8999 | Reporting; aggregate results prompted one fix (below), individual plans were not inspected |
| holdout | 9000+ | Run once per release candidate |

Variants: `clean` solid walls; `outline` double-line walls; `degraded` noise, blur, JPEG
and shading; `rotated` small rotation; `combined` all together.

## Recognition: test split, 50 plans per variant

```bash
python ml/evaluation/evaluate.py --cli target/release/floorconvert-cli --split test --count 50
```

| Metric | clean | outline | degraded | rotated | combined |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.987 | 0.992 | 0.989 | 0.988 | 0.988 |
| Junction recall | 0.990 | 0.993 | 0.989 | 0.989 | 0.983 |
| Junction error, mm (median / p95) | 2.8 / 5.4 | 7.4 / 13.3 | 3.2 / 10.4 | 3.1 / 6.3 | 2.9 / 6.2 |
| Wall thickness error, mm | 4.1 / 9.7 | 6.7 / 12.4 | 4.0 / 11.2 | 6.5 / 12.6 | 5.9 / 13.3 |
| Door F1 | 0.990 | 0.959 | 0.953 | 0.988 | 0.900 |
| Window F1 | 0.996 | 0.999 | 1.000 | 0.999 | 0.962 |
| Plain opening F1 | 0.833 | 0.441 | 0.581 | 0.816 | 0.350 |
| Column F1 | 1.000 | 1.000 | 1.000 | 0.987 | 0.987 |
| Stair F1 | 1.000 | 1.000 | 0.930 | 1.000 | 0.811 |
| Room F1 | 0.972 | 0.900 | 0.925 | 0.970 | 0.907 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

## Recognition: holdout split, 30 plans per variant

```bash
python ml/evaluation/evaluate.py --cli target/release/floorconvert-cli --split holdout --count 30
```

| Metric | clean | outline | degraded | rotated | combined |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.990 | 0.993 | 0.993 | 0.992 | 0.988 |
| Junction recall | 0.984 | 0.984 | 0.982 | 0.984 | 0.978 |
| Junction error, mm (median / p95) | 3.1 / 6.3 | 7.1 / 13.0 | 3.1 / 7.7 | 3.0 / 6.7 | 2.9 / 7.8 |
| Wall thickness error, mm | 4.9 / 12.7 | 6.2 / 10.3 | 4.6 / 11.1 | 6.0 / 14.9 | 5.6 / 12.8 |
| Door F1 | 0.993 | 0.961 | 0.961 | 0.993 | 0.939 |
| Window F1 | 0.997 | 0.997 | 0.995 | 0.995 | 0.968 |
| Plain opening F1 | 0.824 | 0.250 | 0.400 | 0.778 | 0.359 |
| Column F1 | 1.000 | 1.000 | 1.000 | 1.000 | 0.960 |
| Stair F1 | 0.966 | 1.000 | 0.897 | 0.966 | 0.929 |
| Room F1 | 0.984 | 0.933 | 0.937 | 0.984 | 0.913 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

## History

The first test run showed column precision 0.78 on clean plans: an L-shaped wall block
between two windows was read as a column, and the windows were lost. The cause was found
on development seeds 26–139, which had not been used before. After the fix, column F1 on
the test split went from 0.87 to 1.00 and window F1 from 0.97 to 1.00 (clean variant).

Plain openings (a gap with no door or window symbol) remain clearly the weakest class,
mainly through false positives. Their count per run is small, so the figure is noisy.

## Speed and memory

```bash
python tests/benchmarks/large_plans.py --cli target/release/floorconvert-cli
```

Sheets are grids of generated plans. Time includes process start, image decoding,
conversion and writing JSON; five runs each.

| Sheet (px) | Megapixels | Objects | Time median (s) | Time worst (s) | Peak memory (MB) |
| --- | --- | --- | --- | --- | --- |
| 1560×1005 | 1.6 | 40 | 0.13 | 0.14 | 38 |
| 3270×2340 | 7.7 | 154 | 0.61 | 0.61 | 161 |
| 5688×3510 | 20.0 | 302 | 1.60 | 1.67 | 392 |
| 7584×5180 | 39.3 | 557 | 3.31 | 3.32 | 721 |
| 9480×7770 | 73.7 | 910 | 6.31 | 6.31 | 1345 |

Targets from the requirements (conversion under 30 s for a medium plan) are met on these
fixtures. **Not measured:** viewport frame rate, application start time, import time in
the desktop application, memory of the whole application, and editing latency on large
documents.

## Interoperability

```bash
python tests/interop/verify_dxf.py --cli target/release/floorconvert-cli
```

The DXF output is read by ezdxf in strict mode with no audit errors and its geometry
matches the document. LibreCAD 2.2.0.2 renders it correctly (checked by eye).
