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
| holdout | 10000+ | Run once per release candidate. Seeds 9000–9029 served the previous candidate and are spent |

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
| Wall length F1 | 0.990 | 0.993 | 0.989 | 0.989 | 0.984 |
| Junction recall | 0.990 | 0.993 | 0.989 | 0.989 | 0.981 |
| Junction error, mm (median / p95) | 2.8 / 5.4 | 7.4 / 13.3 | 3.2 / 9.0 | 3.1 / 6.3 | 2.9 / 6.2 |
| Wall thickness error, mm | 4.1 / 9.7 | 6.7 / 12.8 | 4.0 / 11.3 | 6.5 / 12.6 | 5.8 / 13.3 |
| Door F1 | 1.000 | 0.979 | 0.994 | 0.998 | 0.992 |
| Window F1 | 0.996 | 0.993 | 1.000 | 1.000 | 0.990 |
| Plain opening F1 | 0.930 | 0.821 | 0.864 | 0.933 | 0.826 |
| Column F1 | 1.000 | 1.000 | 1.000 | 0.974 | 0.916 |
| Stair F1 | 1.000 | 1.000 | 0.977 | 0.976 | 0.977 |
| Room F1 | 0.977 | 0.908 | 0.937 | 0.981 | 0.926 |
| Dimension values read / wrong | 68 of 100 / 1 | 69 of 100 / 1 | 52 of 100 / 0 | 60 of 100 / 0 | 50 of 100 / 0 |
| Room names read / wrong | 239 of 260 / 0 | 214 of 232 / 0 | 166 of 240 / 0 | 241 of 262 / 0 | 206 of 239 / 1 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

| Metric | diagonal | lowres | furnished | photo | hatched |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.998 | 0.995 | 0.989 | 0.988 | 0.999 |
| Junction recall | 0.991 | 0.989 | 0.989 | 0.988 | 0.989 |
| Junction error, mm (median / p95) | 2.7 / 6.0 | 5.1 / 10.7 | 3.0 / 5.8 | 19.6 / 70.1 | 3.0 / 6.0 |
| Wall thickness error, mm | 4.4 / 9.4 | 9.1 / 23.2 | 4.3 / 9.1 | 2.4 / 10.3 | 5.6 / 15.0 |
| Door F1 | 1.000 | 0.994 | 0.992 | 0.988 | 0.996 |
| Window F1 | 1.000 | 0.991 | 0.993 | 0.970 | 0.993 |
| Plain opening F1 | 0.909 | 0.894 | 0.889 | 0.690 | 0.889 |
| Column F1 | 1.000 | 1.000 | 1.000 | 0.962 | 1.000 |
| Stair F1 | 1.000 | 1.000 | 0.977 | 1.000 | 1.000 |
| Room F1 | 0.977 | 0.989 | 0.944 | 0.955 | 0.983 |
| Dimension values read / wrong | 98 of 100 / 0 | 94 of 100 / 0 | 100 of 100 / 0 | 100 of 100 / 0 | 100 of 100 / 0 |
| Room names read / wrong | 228 of 258 / 0 | 238 of 262 / 0 | 137 of 252 / 1 | 223 of 246 / 0 | 239 of 260 / 0 |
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

Run once on 2026-12-29 on seeds that had not been used before, after the change to opening
detection described below. Nothing was changed after seeing these results.

| Metric | clean | outline | degraded | rotated | combined |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.985 | 0.996 | 0.986 | 0.986 | 0.988 |
| Junction recall | 0.965 | 0.969 | 0.957 | 0.965 | 0.961 |
| Junction error, mm (median / p95) | 2.7 / 6.7 | 7.2 / 13.1 | 3.0 / 9.8 | 2.8 / 6.1 | 2.8 / 6.7 |
| Wall thickness error, mm | 3.9 / 11.7 | 6.5 / 11.9 | 4.1 / 10.7 | 5.8 / 13.4 | 5.0 / 15.2 |
| Door F1 | 1.000 | 0.990 | 0.993 | 1.000 | 0.997 |
| Window F1 | 0.985 | 0.985 | 0.973 | 0.985 | 0.985 |
| Plain opening F1 | 0.960 | 0.960 | 0.880 | 0.960 | 0.929 |
| Column F1 | 0.985 | 1.000 | 0.985 | 0.970 | 0.970 |
| Stair F1 | 1.000 | 0.941 | 0.971 | 0.971 | 0.971 |
| Room F1 | 0.972 | 0.976 | 0.907 | 0.972 | 0.963 |
| Dimension values read / wrong | 39 of 60 / 0 | 37 of 60 / 0 | 32 of 60 / 0 | 36 of 60 / 0 | 36 of 60 / 0 |
| Room names read / wrong | 138 of 158 / 0 | 139 of 160 / 0 | 96 of 141 / 0 | 139 of 158 / 0 | 127 of 155 / 0 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

| Metric | diagonal | lowres | furnished | photo | hatched |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.989 | 0.986 | 0.981 | 0.979 | 0.991 |
| Junction recall | 0.965 | 0.965 | 0.961 | 0.965 | 0.965 |
| Junction error, mm (median / p95) | 2.8 / 7.4 | 4.6 / 9.0 | 2.6 / 6.8 | 21.7 / 81.7 | 2.8 / 6.6 |
| Wall thickness error, mm | 3.9 / 10.1 | 8.3 / 25.8 | 4.0 / 11.7 | 2.9 / 11.7 | 5.3 / 12.0 |
| Door F1 | 1.000 | 0.987 | 0.997 | 0.983 | 1.000 |
| Window F1 | 0.984 | 0.980 | 0.985 | 0.941 | 0.977 |
| Plain opening F1 | 0.900 | 0.857 | 0.923 | 0.733 | 0.960 |
| Column F1 | 0.981 | 0.970 | 0.985 | 0.928 | 0.985 |
| Stair F1 | 1.000 | 0.971 | 1.000 | 0.971 | 1.000 |
| Room F1 | 0.963 | 0.963 | 0.963 | 0.935 | 0.975 |
| Dimension values read / wrong | 60 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 |
| Room names read / wrong | 131 of 155 / 0 | 134 of 155 / 0 | 76 of 156 / 3 | 130 of 145 / 0 | 138 of 158 / 0 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

Junction recall and window F1 are a little lower than on the test split, and three room
names are wrong on `furnished` sheets. The test split, on the same seeds before and after
the last change, shows no such drop.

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

* Plain wall openings were the weakest class, mostly through false reports: a gap where
  walls meet, a gap reaching past the jamb to the next junction, and double doors whose
  crossed swings were not recognised. Fixed on development seeds. On the test split, plain
  opening F1 went from 0.44 to 0.82 on `outline`, and no variant went down.

Plain openings are still the weakest class (0.69 on uncorrected photographs, test split).
Their count per run is small, so the figure is noisy.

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
