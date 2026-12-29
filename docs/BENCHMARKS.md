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
| test | 5000–8999 | Reporting; aggregate results prompted fixes (below), individual plans were not inspected |
| holdout | 9000+ | Run once per release candidate |

Variants: `clean` solid walls; `outline` double-line walls; `degraded` noise, blur, JPEG
and shading; `rotated` small rotation; `combined` all together. Harder conditions:
`diagonal` a 45° exterior wall; `lowres` about half the resolution with 1 px lines;
`furnished` thin-lined furniture in the rooms; `photo` perspective, uneven light, noise and
blur, converted **without** the manual corner correction a user would apply; `hatched` walls
drawn as two faces filled with 45° hatching.

## Recognition: test split, 50 plans per variant

```bash
python ml/evaluation/evaluate.py --cli target/release/floorconvert-cli --split test --count 50
```

| Metric | clean | outline | degraded | rotated | combined |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.990 | 0.992 | 0.988 | 0.989 | 0.984 |
| Junction recall | 0.990 | 0.993 | 0.989 | 0.989 | 0.981 |
| Junction error, mm (median / p95) | 2.8 / 5.4 | 7.4 / 13.3 | 3.2 / 9.0 | 3.1 / 6.3 | 2.9 / 6.2 |
| Wall thickness error, mm | 4.1 / 9.7 | 6.7 / 12.4 | 4.0 / 11.3 | 6.5 / 12.6 | 5.8 / 13.3 |
| Door F1 | 0.992 | 0.959 | 0.973 | 0.990 | 0.979 |
| Window F1 | 0.996 | 0.993 | 1.000 | 1.000 | 0.990 |
| Plain opening F1 | 0.870 | 0.441 | 0.679 | 0.851 | 0.735 |
| Column F1 | 1.000 | 1.000 | 1.000 | 0.974 | 0.916 |
| Stair F1 | 1.000 | 1.000 | 0.977 | 0.976 | 0.977 |
| Room F1 | 0.972 | 0.894 | 0.923 | 0.970 | 0.908 |
| Dimension values read / wrong | 68 of 100 / 1 | 69 of 100 / 1 | 52 of 100 / 0 | 60 of 100 / 0 | 50 of 100 / 0 |
| Room names read / wrong | 238 of 258 / 0 | 210 of 227 / 0 | 161 of 235 / 0 | 238 of 258 / 0 | 202 of 233 / 1 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

| Metric | diagonal | lowres | furnished | photo | hatched |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.998 | 0.995 | 0.989 | 0.987 | 0.998 |
| Junction recall | 0.991 | 0.988 | 0.989 | 0.988 | 0.989 |
| Junction error, mm (median / p95) | 2.7 / 6.0 | 5.1 / 10.3 | 3.0 / 5.8 | 19.6 / 70.1 | 3.0 / 6.0 |
| Wall thickness error, mm | 4.4 / 9.4 | 9.1 / 23.2 | 4.3 / 9.1 | 2.4 / 10.3 | 5.7 / 15.0 |
| Door F1 | 0.992 | 0.983 | 0.975 | 0.981 | 0.985 |
| Window F1 | 1.000 | 0.988 | 0.993 | 0.970 | 0.993 |
| Plain opening F1 | 0.870 | 0.800 | 0.784 | 0.667 | 0.833 |
| Column F1 | 1.000 | 1.000 | 1.000 | 0.962 | 1.000 |
| Stair F1 | 1.000 | 1.000 | 0.977 | 1.000 | 1.000 |
| Room F1 | 0.966 | 0.977 | 0.932 | 0.949 | 0.975 |
| Dimension values read / wrong | 98 of 100 / 0 | 94 of 100 / 0 | 100 of 100 / 0 | 100 of 100 / 0 | 100 of 100 / 0 |
| Room names read / wrong | 227 of 254 / 0 | 234 of 258 / 0 | 137 of 248 / 1 | 222 of 244 / 0 | 237 of 257 / 0 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

A "wrong" dimension value or room name is one reported that the drawing does not say (or
a value put on the wrong line). Values are suggestions until the user confirms one, but
wrong ones do occur and must be checked. In the five first variants the text of vertical
dimensions overlaps the dimension line, as the generator draws it; such values are refused
rather than guessed, which is most of what is not read there. The other variants write it
bottom to top. All text is set in DejaVu Sans: **other fonts and handwriting have not been
measured.** A conversion including text reading takes about 0.6–0.8 s on these sheets
(median).

## Recognition: holdout split, 30 plans per variant

```bash
python ml/evaluation/evaluate.py --cli target/release/floorconvert-cli --split holdout --count 30
```

Run on 2026-12-29 with the same build as the test figures. Nothing was tuned or changed
in the recognition after seeing these results.

| Metric | clean | outline | degraded | rotated | combined |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.991 | 0.995 | 0.992 | 0.992 | 0.987 |
| Junction recall | 0.984 | 0.984 | 0.982 | 0.984 | 0.976 |
| Junction error, mm (median / p95) | 3.1 / 6.3 | 7.1 / 13.0 | 3.1 / 7.7 | 3.0 / 6.7 | 3.0 / 7.8 |
| Wall thickness error, mm | 4.9 / 12.7 | 6.2 / 10.0 | 4.6 / 11.1 | 6.0 / 14.9 | 5.6 / 12.8 |
| Door F1 | 1.000 | 0.961 | 0.979 | 1.000 | 0.983 |
| Window F1 | 0.997 | 1.000 | 0.995 | 0.997 | 0.992 |
| Plain opening F1 | 0.933 | 0.242 | 0.500 | 0.933 | 0.700 |
| Column F1 | 1.000 | 1.000 | 1.000 | 0.980 | 0.941 |
| Stair F1 | 0.966 | 1.000 | 0.966 | 0.966 | 0.929 |
| Room F1 | 0.984 | 0.937 | 0.937 | 0.984 | 0.907 |
| Dimension values read / wrong | 40 of 60 / 0 | 40 of 60 / 0 | 32 of 60 / 0 | 34 of 60 / 0 | 31 of 60 / 0 |
| Room names read / wrong | 142 of 153 / 0 | 131 of 141 / 0 | 116 of 142 / 0 | 141 of 153 / 0 | 111 of 136 / 0 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

| Metric | diagonal | lowres | furnished | photo | hatched |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.997 | 0.992 | 0.984 | 0.990 | 0.995 |
| Junction recall | 0.986 | 0.974 | 0.984 | 0.984 | 0.980 |
| Junction error, mm (median / p95) | 3.0 / 6.4 | 5.1 / 10.1 | 3.0 / 6.2 | 21.9 / 73.2 | 3.0 / 6.4 |
| Wall thickness error, mm | 3.8 / 10.6 | 8.4 / 28.5 | 4.7 / 12.7 | 2.8 / 12.4 | 6.4 / 14.9 |
| Door F1 | 0.993 | 0.976 | 0.986 | 0.993 | 0.997 |
| Window F1 | 0.998 | 0.992 | 0.992 | 0.966 | 0.990 |
| Plain opening F1 | 0.909 | 0.556 | 0.824 | 0.667 | 0.667 |
| Column F1 | 1.000 | 0.958 | 1.000 | 0.980 | 1.000 |
| Stair F1 | 1.000 | 1.000 | 0.966 | 1.000 | 0.966 |
| Room F1 | 0.977 | 0.951 | 0.948 | 0.970 | 0.971 |
| Dimension values read / wrong | 60 of 60 / 0 | 55 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 |
| Room names read / wrong | 132 of 151 / 0 | 134 of 145 / 0 | 78 of 146 / 0 | 135 of 148 / 0 | 139 of 150 / 0 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

The results are close to the test split. Plain openings are worse here (F1 0.24 on
`outline` against 0.44), which confirms that class as unreliable.

## History

* The first test run showed column precision 0.78 on clean plans: an L-shaped wall block
  between two windows was read as a column, and the windows were lost. The cause was found
  on development seeds 26–139. After the fix, column F1 on the test split went from 0.87
  to 1.00 and window F1 from 0.97 to 1.00 (clean variant).
* Uncorrected photographs showed doors and windows read as empty openings. The automatic
  threshold could erase anti-aliased thin lines; the fix came from development seeds. On
  the test split, plain opening F1 in `combined` rose from 0.35 to 0.74 and door F1 from
  0.90 to 0.98. The first form of the fix also thickened solid walls (thickness error about
  10 mm); the test split showed it, and it was corrected before these figures.
* Hatched walls were not read at all: on three development plans no door and no room was
  found. Filling hatched regions during preprocessing, tuned on development seeds, brought
  them level with solid walls. The other variants' figures did not change.
* Timing the largest sheet exposed a precision fault in the distance transform: on images
  wider than about 4,096 pixels, thinning and filling operations were wrong in places.
  The synthetic plans above are smaller than that, so they could not show it.

Plain openings (a gap with no door or window symbol) remain the weakest class, mainly
through false positives. Their count per run is small, so the figure is noisy.

## Speed and memory

```bash
python tests/benchmarks/large_plans.py --cli target/release/floorconvert-cli
```

Sheets are grids of generated plans. Time includes process start, image decoding,
conversion and writing JSON; five runs each.

| Sheet (px) | Megapixels | Objects | Time median (s) | Time worst (s) | Peak memory (MB) |
| --- | --- | --- | --- | --- | --- |
| 1560×1005 | 1.6 | 40 | 0.47 | 0.49 | 79 |
| 3270×2340 | 7.7 | 152 | 1.70 | 1.71 | 203 |
| 5688×3510 | 20.0 | 301 | 3.94 | 4.01 | 508 |
| 7584×5180 | 39.3 | 574 | 7.61 | 7.94 | 731 |
| 9480×7770 | 73.7 | 921 | 12.83 | 12.90 | 1354 |

The times include reading dimension values and room names, which works on all cores and
takes about 2.5 s on the largest sheet; `--no-text` skips it.

## Pointer interaction on large drawings

```bash
node --experimental-strip-types tests/benchmarks/pick_snap.mjs
```

Snapping and picking filter by bounding box, without a spatial index. On a grid of walls:

| Entities | Snap, median / p95 (ms) | Pick, median / p95 (ms) |
| --- | --- | --- |
| 1,000 | 0.05 / 0.22 | 0.05 / 0.09 |
| 5,000 | 0.04 / 0.07 | 0.05 / 0.08 |
| 20,000 | 0.25 / 0.29 | 0.27 / 0.31 |

Targets from the requirements (conversion under 30 s for a medium plan) are met on these
fixtures. **Not measured:** viewport frame rate, application start time, import time in
the desktop application, memory of the whole application, and the time an edit takes on a
large document.

## Interoperability

```bash
python tests/interop/verify_dxf.py --cli target/release/floorconvert-cli
```

The DXF output is read by ezdxf in strict mode with no audit errors and its geometry
matches the document. LibreCAD 2.2.0.2 renders it correctly (checked by eye).
