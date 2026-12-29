# User guide

## Getting good input

- Use the highest resolution you have. Walls should be at least 6 pixels thick.
- A PDF exported from CAD converts best: its own lines are read directly.
- For photographs, hold the camera as straight as you can, in even light, with the whole
  sheet in view on a darker surface.

## Preparing

Preparation never changes your file. You can rotate, straighten, correct perspective,
limit the region, even out shading, raise contrast, reduce noise and ignore light marks.
*Reduce noise* and *Ignore light grey marks* can remove faint lines: check the preview.
*Change preprocessing and convert again* starts over from the original; it replaces the
reconstructed geometry, including your corrections.

*Correct photographs* removes what surrounds the sheet and undoes the camera angle, using
the drawing's own lines. Look at the preview: if the result is wrong, switch it off and use
*Correct perspective* to set the four corners yourself. It cannot flatten curled or folded
paper or remove lens distortion, so check lengths against a second dimension.

Walls drawn solid, as two lines, or hatched at 45° are read. If something hatched that is
not a wall turns into one, switch off *Read hatched walls as solid* and convert again.

## Scale

Scale comes only from a distance you confirm (mm, cm, m, in or ft). Add more references
to check the first one: the difference for each is shown, and large differences mean the
drawing is distorted or a value is wrong. For PDF drawings the print scale can be used
if you know it.

The *Set scale* dialog also lists dimension values found in the drawing. In an image they
are read by text recognition on your computer, which can misread or drop a digit: compare
the value with the drawing before you use it. If the values imply different scales, the
dialog says so. Text recognition can be turned off before converting ("Read dimensions
and room names").

## Viewing

Overlay the source under the geometry with adjustable opacity, place them side by side,
or show geometry alone. Zoom with the wheel; pan with the hand tool or by dragging with
the middle button. Snapping to ends, intersections, midpoints, objects and the grid can
be switched on and off.

## Correcting

| Task | How |
| --- | --- |
| Move a wall end | Select the wall, drag its square handle, or type coordinates in the inspector |
| Add walls, lines, columns | Choose the tool and click the points |
| Add a door, window or opening | Choose the tool and click on a straight wall |
| Change swing, hinge, width or type | Select it and use the inspector |
| Split, trim, extend, join | Choose the tool and follow the hint in the status bar |
| Turn lines into walls | Select lines and use the inspector |
| Mark as checked or rejected | Select and set the review state |

Layers can be hidden or locked. Rooms are recalculated after each edit and keep their
names.

## Quality inspector

Findings are errors, warnings or notes. Select one to jump to it. Fix the cause, or record
that you checked it or that it is not a problem.

**Confidence** describes how completely the drawing supported a reading. It is not a
probability that the reading is correct.

## Projects and recovery

A `.fcproj` file contains the geometry, your decisions and an untouched copy of the
source. The previous version is kept as `.fcproj.bak`. Unsaved work is copied every 30
seconds; after an unexpected exit FloorConvert offers to recover it.

## License

FloorConvert can be evaluated for 30 days with every export format. Afterwards export is
disabled; your projects still open, edit and save. Enter a license key under *License*.
Activation works offline.
