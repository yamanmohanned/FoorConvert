# Recognition specification

## Current: classical, rule based (`classical-1`)

No machine-learned model is shipped or used.

1. **Evidence.** Raster: thresholding, connected components, solid-face extraction,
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

## Confidence

A number in [0, 1] expressing how completely the drawing supported a rule, for example
how much of both wall faces was found. It is **not a calibrated probability** and has not
been evaluated against error rates. Objects below 0.6 are highlighted for review. User
edits replace it with a user-modified state.

## Machine-learned recognition (planned, not implemented)

Intended role: per-pixel wall/opening evidence that the existing rules consume, not a
replacement for geometry reconstruction. Admission criteria: trained only on data whose
license permits commercial use; exported to ONNX; run locally on CPU; numerically checked
against the training framework; and a measured improvement on plans it was not trained
on. Public floor plan datasets reviewed so far do not meet the license criterion
(see DATASET_REGISTRY.md).
