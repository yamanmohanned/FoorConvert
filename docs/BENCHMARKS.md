# Benchmarks

All figures come from the commands shown, on a cloud container with 4 vCPUs
(Intel Xeon 2.30 GHz) and 15 GB of memory, Linux, release build, 2026-12-29.
Windows performance has not been measured.

**All recognition figures are on synthetic drawings.** They show that the pipeline does
what it was built to do on clean, known conventions. They are not an estimate of accuracy
on real plans, which has not been measured.

## Data splits

| Split | Seeds | Use |
| --- | --- | --- |
| dev | 1–999 | Rule tuning |
| test | 5000–8999 | Reporting; aggregate results prompted fixes (below), individual plans were not inspected |
| holdout | 12000+ | Run once per release candidate. Seeds 9000–9029, 10000–10029 and 11000–11029 served earlier candidates and are spent |

Variants: `clean` solid walls; `outline` double-line walls; `degraded` noise, blur, JPEG
and shading; `rotated` small rotation; `combined` all together. Harder conditions:
`diagonal` a 45° exterior wall; `lowres` about half the resolution with 1 px lines;
`furnished` thin-lined furniture in the rooms; `photo` a slight perspective, uneven light,
noise and blur; `hatched` walls drawn as two faces filled with 45° hatching; `desk` the
sheet photographed on a dark textured table with up to 18° of tilt in each direction, up
to 8° of turn, a lighting gradient, noise, blur and JPEG. `photo` and `desk` are converted
with the automatic photograph correction and no manual corners. Both are simulated: flat
paper and a pinhole camera. **No real photograph has been measured.**

## Recognition: test split, 50 plans per variant

```bash
python ml/evaluation/evaluate.py --cli target/release/floorconvert-cli --split test --count 50
```

| Metric | clean | outline | degraded | rotated | combined |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.990 | 0.993 | 0.989 | 0.989 | 0.986 |
| Junction recall | 0.990 | 0.993 | 0.989 | 0.989 | 0.983 |
| Junction error, mm (median / p95) | 2.8 / 5.4 | 7.4 / 13.3 | 3.2 / 9.0 | 3.1 / 6.3 | 2.9 / 6.2 |
| Wall thickness error, mm | 4.1 / 9.7 | 6.7 / 12.8 | 4.0 / 11.3 | 6.5 / 12.6 | 5.8 / 13.3 |
| Door F1 | 1.000 | 0.979 | 0.994 | 0.998 | 0.992 |
| Window F1 | 0.996 | 0.993 | 1.000 | 1.000 | 0.988 |
| Plain opening F1 | 0.930 | 0.821 | 0.884 | 0.933 | 0.800 |
| Column F1 | 1.000 | 1.000 | 1.000 | 0.974 | 0.987 |
| Stair F1 | 1.000 | 1.000 | 0.977 | 0.976 | 0.977 |
| Room F1 | 0.977 | 0.908 | 0.940 | 0.981 | 0.919 |
| Dimension values read / wrong | 68 of 100 / 1 | 69 of 100 / 1 | 52 of 100 / 0 | 60 of 100 / 0 | 50 of 100 / 0 |
| Room names read / wrong | 239 of 260 / 0 | 214 of 232 / 0 | 166 of 241 / 0 | 241 of 262 / 0 | 204 of 237 / 1 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

| Metric | diagonal | lowres | furnished | photo | hatched | desk |
| --- | --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.998 | 0.995 | 0.989 | 0.999 | 0.999 | 0.997 |
| Junction recall | 0.991 | 0.989 | 0.989 | 0.990 | 0.989 | 0.989 |
| Junction error, mm (median / p95) | 2.7 / 6.0 | 5.1 / 10.7 | 3.0 / 5.8 | 3.1 / 7.0 | 3.0 / 6.0 | 2.8 / 5.5 |
| Wall thickness error, mm | 4.4 / 9.4 | 9.1 / 23.2 | 4.3 / 9.1 | 3.2 / 9.4 | 5.6 / 15.0 | 9.0 / 18.4 |
| Door F1 | 1.000 | 0.994 | 0.992 | 0.996 | 0.996 | 1.000 |
| Window F1 | 1.000 | 0.991 | 0.993 | 1.000 | 0.993 | 1.000 |
| Plain opening F1 | 0.909 | 0.894 | 0.889 | 0.889 | 0.889 | 0.930 |
| Column F1 | 1.000 | 1.000 | 1.000 | 1.000 | 1.000 | 1.000 |
| Stair F1 | 1.000 | 1.000 | 0.977 | 0.977 | 1.000 | 0.952 |
| Room F1 | 0.977 | 0.989 | 0.944 | 0.983 | 0.983 | 0.983 |
| Dimension values read / wrong | 98 of 100 / 0 | 94 of 100 / 0 | 100 of 100 / 0 | 100 of 100 / 0 | 100 of 100 / 0 | 100 of 100 / 0 |
| Room names read / wrong | 228 of 258 / 0 | 238 of 262 / 0 | 137 of 252 / 1 | 238 of 260 / 0 | 239 of 260 / 0 | 237 of 260 / 0 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 | 0 |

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

Run once on 2026-12-29 on seeds that had not been used before, after the photograph
correction described below. Nothing was changed after seeing these results.

| Metric | clean | outline | degraded | rotated | combined |
| --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.987 | 0.992 | 0.987 | 0.986 | 0.991 |
| Junction recall | 0.970 | 0.985 | 0.970 | 0.966 | 0.974 |
| Junction error, mm (median / p95) | 3.1 / 6.5 | 7.5 / 24.4 | 3.2 / 9.5 | 3.1 / 6.9 | 3.1 / 8.1 |
| Wall thickness error, mm | 3.4 / 9.1 | 7.0 / 14.3 | 5.0 / 10.2 | 4.9 / 10.6 | 4.2 / 12.6 |
| Door F1 | 0.997 | 0.981 | 0.984 | 0.994 | 0.994 |
| Window F1 | 0.981 | 0.964 | 0.986 | 0.986 | 0.986 |
| Plain opening F1 | 0.960 | 0.917 | 0.846 | 0.960 | 0.963 |
| Column F1 | 0.917 | 1.000 | 0.957 | 0.917 | 0.917 |
| Stair F1 | 0.923 | 0.929 | 0.923 | 1.000 | 1.000 |
| Room F1 | 0.968 | 0.953 | 0.868 | 0.971 | 0.945 |
| Dimension values read / wrong | 41 of 60 / 0 | 40 of 60 / 0 | 28 of 60 / 1 | 35 of 60 / 0 | 28 of 60 / 0 |
| Room names read / wrong | 154 of 168 / 0 | 151 of 164 / 0 | 111 of 145 / 0 | 154 of 169 / 0 | 136 of 162 / 1 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 |

| Metric | diagonal | lowres | furnished | photo | hatched | desk |
| --- | --- | --- | --- | --- | --- | --- |
| Wall length F1 | 0.993 | 0.986 | 0.985 | 0.993 | 0.991 | 0.995 |
| Junction recall | 0.973 | 0.968 | 0.970 | 0.966 | 0.974 | 0.966 |
| Junction error, mm (median / p95) | 2.9 / 7.0 | 5.5 / 11.1 | 3.1 / 6.5 | 3.2 / 21.3 | 3.1 / 6.8 | 3.0 / 8.8 |
| Wall thickness error, mm | 3.6 / 10.2 | 9.0 / 24.1 | 2.8 / 10.6 | 2.2 / 7.7 | 5.0 / 14.4 | 8.9 / 16.1 |
| Door F1 | 1.000 | 0.991 | 0.991 | 0.994 | 0.997 | 0.991 |
| Window F1 | 0.984 | 0.986 | 0.977 | 0.972 | 0.984 | 0.981 |
| Plain opening F1 | 0.923 | 0.889 | 0.889 | 1.000 | 0.960 | 0.963 |
| Column F1 | 0.970 | 0.978 | 0.917 | 0.898 | 0.936 | 0.917 |
| Stair F1 | 1.000 | 0.923 | 0.923 | 1.000 | 0.923 | 0.960 |
| Room F1 | 0.977 | 0.968 | 0.928 | 0.971 | 0.974 | 0.980 |
| Dimension values read / wrong | 60 of 60 / 0 | 55 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 | 60 of 60 / 0 |
| Room names read / wrong | 147 of 169 / 0 | 151 of 167 / 0 | 77 of 162 / 0 | 150 of 166 / 0 | 153 of 168 / 0 | 153 of 169 / 0 |
| Conversion failures | 0 | 0 | 0 | 0 | 0 | 0 |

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

* Photographs were converted as they came. Tilt left openings and junctions wrong, and a
  table around the sheet became walls. The correction was built and tuned on development
  seeds. On the same test seeds, before and after:

  | Test split | `photo` before | `photo` after | `desk` before | `desk` after |
  | --- | --- | --- | --- | --- |
  | Wall length F1 | 0.988 | 0.999 | 0.945 | 0.997 |
  | Junction error, mm (median / p95) | 19.6 / 70.1 | 3.1 / 7.0 | 11.7 / 64.5 | 2.8 / 5.5 |
  | Door F1 | 0.988 | 0.996 | 0.953 | 1.000 |
  | Window F1 | 0.970 | 1.000 | 0.966 | 1.000 |
  | Plain opening F1 | 0.690 | 0.889 | 0.648 | 0.930 |
  | Column F1 | 0.962 | 1.000 | 0.594 | 1.000 |
  | Room F1 | 0.955 | 0.983 | 0.959 | 0.983 |

  "Before" for `desk` is the previous build run on the new variant:

  ```bash
  python ml/evaluation/evaluate.py --cli <previous build> --split test --count 50 --variants desk
  ```

  The same change fills what a rotation adds around a page with the paper's tone instead of
  white. On `degraded` and `combined` test plans this changed the entities of 15 of 100:
  fewer false lines and columns at the page edge (`combined` column F1 0.92 → 0.99), and
  one opening and one window fewer (`combined` opening F1 0.83 → 0.80). No other variant's
  figures changed.

Plain openings remain the least reliable class. Their count per run is small, so the figure
is noisy.

## Speed and memory

```bash
python tests/benchmarks/large_plans.py --cli target/release/floorconvert-cli
```

Sheets are grids of generated plans. Time includes process start, image decoding,
conversion and writing JSON; five runs each.

| Sheet (px) | Megapixels | Objects | Time median (s) | Time worst (s) | Peak memory (MB) |
| --- | --- | --- | --- | --- | --- |
| 1560×1005 | 1.6 | 40 | 0.64 | 0.72 | 79 |
| 3270×2340 | 7.7 | 152 | 2.07 | 2.15 | 204 |
| 5688×3510 | 20.0 | 301 | 4.60 | 4.73 | 505 |
| 7584×5180 | 39.3 | 573 | 8.68 | 8.99 | 728 |
| 9480×7770 | 73.7 | 906 | 14.79 | 14.82 | 1355 |

Timings on this shared cloud machine vary between sessions: the build before the photograph
correction measured 14.84 s on the largest sheet on the same day (12.83 s in an earlier
session). Looking for a photograph adds about 0.4 s at that size.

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
