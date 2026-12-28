# Recognition specification

## Current: classical, rule based (`classical-1`)

Geometry is reconstructed by rules only. One machine-learned model is used, for reading
text in raster drawings (below).

1. **Evidence.** Raster: thresholding, filling of 45° hatched regions so hatched walls
   read as solid, connected components, solid-face extraction,
   skeleton tracing, line and arc fitting. Vector PDF: native paths and text.
2. **Stairs** from runs of equally spaced parallel treads.
3. **Walls** from filled faces, from parallel line pairs (outline style), from concentric
   arcs; dimension lines (tick ends) are excluded.
4. **Reconstruction.** Merging, orthogonalisation of near-axis walls, thickness
   unification, stub recovery, junction snapping.
5. **Openings** classified by what lies in the gap: swing arc (door), glazing lines
   (window), nothing (opening).
6. **Columns, rooms, text, dimensions.** Remaining linework is kept as unclassified.

Orthogonalisation can be turned off. Curved and diagonal walls are never straightened.

## Text in raster drawings

Model: PP-OCRv4 mobile recognition (`ch_PP-OCRv4_rec`, ONNX), run on the CPU inside the
application with `tract`; nothing is sent anywhere. Its output matched ONNX Runtime on a
test tensor (same characters; largest score difference 8×10⁻⁵).

1. Marks too small to be linework are grouped into words (level, or bottom-to-top).
2. Only words that can matter are read: beside a leftover line (a possible dimension) or
   inside a room (a possible name). No separate text detection model is used.
3. Readings with a mean character probability below 0.8 are dropped.
4. A number becomes a suggested dimension when it parses as a length and sits beside a
   line. It is rejected if there is ink between the number and the line it runs into,
   because a digit may have merged with the line.
5. A word with at least two letters becomes the name of an unnamed room around it.

Suggestions never set the scale: the user confirms one in the calibration dialog, which
warns when the values imply different scales. Turn reading off with "Read dimensions and
room names" (CLI: `--no-text`). PDF pages with their own text are not read this way.

## Confidence

A number in [0, 1] expressing how completely the drawing supported a rule, for example
how much of both wall faces was found. It is **not a calibrated probability** and has not
been evaluated against error rates. Objects below 0.6 are highlighted for review. User
edits replace it with a user-modified state.

## Machine-learned geometry (planned, not implemented)

Intended role: per-pixel wall/opening evidence that the existing rules consume, not a
replacement for geometry reconstruction. Admission criteria: trained only on data whose
license permits commercial use; exported to ONNX; run locally on CPU; numerically checked
against the training framework; and a measured improvement on plans it was not trained
on. Public floor plan datasets reviewed so far do not meet the license criterion
(see DATASET_REGISTRY.md).
