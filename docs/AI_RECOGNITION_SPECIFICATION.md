# Recognition specification

## Current: classical, rule based (`classical-1`)

Geometry is reconstructed by rules only. One machine-learned model is used, for reading
text in raster drawings (below).

0. **Photographs** (raster only, before anything else; see below).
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

## Photographs

Both steps are estimates from the image alone, with no trained model. They run when no
corners were set by hand, and each one does nothing unless its evidence is clear.

1. **Surroundings.** After thin dark marks are wiped from a small copy, the sheet is the
   largest bright area. It is accepted only if what lies outside is darker, reaches the
   frame, holds no paper-white areas and the boundary is a sharp edge rather than a
   shadow. The outside is then filled with the paper's tone, so that the table and the
   sheet's edge are not read as walls.
2. **Camera angle.** Edge points of the two families of lines (near level, near upright)
   are fitted with a slope and a convergence that make them parallel, and the pair gives
   the homography. A flat or merely turned drawing is left to the ordinary deskew. When
   no surroundings were found, so that the image may as well be a scan, the correction
   needs much stronger evidence: clear convergence or shear, and a fit clearly sharper
   than without it.

The estimate assumes that most lines in the drawing are square to each other. A drawing
whose walls are mostly at other angles gives it nothing to work from. Switch it off with
"Correct photographs" (CLI: `--no-photo-correction`). Reopening a project places the
working image with the recorded transform; nothing is estimated again. What a rotation or
correction adds around the page takes the paper's tone, not white, so that the page edge
does not read as a line.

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
