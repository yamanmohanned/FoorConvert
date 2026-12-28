# Geometry Specification

Schema version: **1**. This document is the single authority for coordinate
systems, units, tolerances and entity semantics. Code that disagrees with it is
a bug in one of the two, and both must be reconciled in the same change.

## 1. Coordinate systems

| Symbol | Name | Origin / axes | Stored? |
|---|---|---|---|
| S | Source pixels | top-left of the imported raster (or of the PDF page rendered at the import DPI), x right, y down | source asset only |
| W | Working pixels | top-left of the preprocessed image, x right, y down | preview only |
| P | **Plan units** (canonical) | bottom-left of the working image, x right, y **up** | **yes — all geometry** |
| M | World (millimetres) | P × `mm_per_unit` | derived |
| V | Viewport (CSS px) | top-left of canvas, y down | never |

Transforms:

* `W = H · S` where `H` is a 3×3 homography composed from the preprocessing
  operations (rotation, perspective correction, crop). `H⁻¹` is stored alongside,
  so every entity can be traced back to source pixels.
* `P = (x_w, h_w − y_w)` where `h_w` is the working image height.
* `M = P · k`, `k = mm_per_unit`, defined only when calibrated.
* `V = (x_p · zoom + pan_x, pan_y − y_p · zoom)`.

**Geometry is never rescaled by calibration.** Calibration changes only `k`, so
recalibrating any number of times cannot accumulate rounding error. Values typed
by a user in world units are converted once with `P = M / k`.

For vector PDF input, S is page space rendered at the import DPI; native paths
are mapped with the same transform as the raster render, so vector and raster
evidence share one frame.

## 2. Units and calibration

* Internal world unit: millimetre, `f64`.
* Display/export units: mm, cm, m, in (25.4 mm), ft (304.8 mm).
* One reference: `k = d / L` (`d` real distance, `L` length in plan units).
* Several references: least squares through the origin,
  `k = Σ Lᵢdᵢ / Σ Lᵢ²`, residual `rᵢ = k·Lᵢ − dᵢ` (mm).
* Status:
  * `uncalibrated` — no reference. World dimensions are not reported.
  * `single_reference` — one reference; no redundancy, so no error estimate.
  * `consistent` — ≥2 references, max relative residual ≤ 1 %.
  * `inconsistent` — ≥2 references, max relative residual > 1 %.
* A PDF drawing scale (e.g. 1:100) may be entered for vector pages:
  `k = 25.4 / dpi × scale`. It is recorded as a reference of kind
  `drawing_scale` and is only as good as the statement on the drawing.
* OCR-read dimensions are suggestions. They never calibrate without the user
  confirming them.
* A single isotropic factor is used. Anisotropic distortion (uncorrected
  perspective) shows up as residual and is reported, not hidden.

## 3. Tolerances

Tolerances live in `geometry_engine::Tolerances` and are expressed in plan units.
They are derived from the measured wall thickness `t` of the drawing, so they
scale with resolution:

| Name | Default | Use |
|---|---|---|
| `point_eps` | 1e-6 | coincident points after construction |
| `snap` | max(2, 0.25·t) | endpoint snapping |
| `angle_parallel` | 3° | parallel / collinear tests |
| `collinear_offset` | max(2, 0.35·t) | lateral offset for collinear merge |
| `junction_reach` | 1.35·max(t₁,t₂) + snap | L/T junction extension |

Orthogonalisation is **opt-in evidence-based only**: an axis is squared to the
drawing's dominant direction only when it is within 1.0° of it. Diagonal and
curved walls are never straightened.

## 4. Entities

Every entity has: `id` (u64, never reused within a document), `layer`, `kind`
with geometry, `provenance` (method and working-image bounding box of the
evidence), `confidence` (optional), `review` state, `revision`.

| Kind | Geometry | Notes |
|---|---|---|
| `line` | a, b | |
| `polyline` | points, closed | |
| `arc` | center, radius, start, sweep | radians, CCW, sweep in (0, 2π] |
| `circle` | center, radius | |
| `wall` | axis (line or arc), thickness | continuous **through** hosted openings |
| `opening` | a, b, thickness, host | a, b lie on the host axis |
| `door` | a, b, thickness, hinge (a/b), swing side (±1), leaves (1/2), open angle, host | |
| `window` | a, b, thickness, host | |
| `column` | outline polygon, or center + radius | |
| `room` | net polygon, label | area derived, never stored as truth |
| `stair` | treads (segments) | |
| `text` | anchor, height, rotation, content | |
| `dimension` | p1, p2, offset, stated value | stated value is what the drawing says, not what is measured |
| `unknown` | polyline | evidence that was not classified |

Swing side: `+1` means the leaf opens toward the left of the direction a→b in
plan (y-up) coordinates, `−1` toward the right.

## 5. Openings versus gaps

A discontinuity in a wall is one of:

1. **Door** — swing-arc evidence whose centre is at a jamb and whose radius
   matches the clear width.
2. **Window** — thin lines spanning the discontinuity, parallel to the wall.
3. **Opening** — empty, aligned jambs with a plausible width; flagged for review.
4. **Accidental gap** — shorter than `snap`; closed, and the closure is logged.
5. **Unresolved** — anything else stays open and is reported by validation.

Nothing is closed silently beyond rule 4.

## 6. Confidence

`confidence` is a **heuristic evidence score** in [0, 1], not a probability. It
measures how much of the expected evidence for a classification was found (for a
solid wall: ink fill ratio along the footprint; for a door: arc coverage and
radius agreement). It is not comparable across entity kinds and must not be
presented as accuracy. Measured accuracy lives in `BENCHMARKS.md`.

Review state is separate: `unreviewed`, `confirmed`, `rejected`, and
`user_modified` is a flag set by any manual edit.

## 7. Numerics

* All geometry is `f64`. No geometry is rounded on save.
* JSON uses shortest round-trip float formatting, so save → load is bit exact.
* DXF coordinates are written with 6 decimals in the export unit (mm export:
  1 nm resolution), which bounds round-trip error to 5e-7 units.
