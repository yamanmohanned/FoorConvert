# Known limitations

## Recognition

- Measured only on synthetic plans. **Performance on real scans and photographs is
  unknown** and should be expected to be noticeably worse.
- Plain wall openings without a door or window symbol are the least reliable class; check
  them, especially on photographs.
- Walls hatched at 45° are read. Other wall patterns (level or upright hatching, stipple,
  concrete symbols) are not. Hatched areas that are not walls, such as a hatched floor or
  section, may be read as solid; turn "Read hatched walls as solid" off.
- Furniture and symbols are not recognised; they may be kept as unclassified linework or
  confuse wall detection.
- Text in images is read only beside lines (dimensions) and inside rooms (names). Other
  notes, areas and tags are not read. The reader can drop or confuse characters, so check
  every value before confirming a scale. Dimensions whose line is broken by the number,
  and numbers touching their line, are not suggested. Measured only on one font.
- Photographs that are not corrected for perspective place junctions several centimetres
  off. Set the four corners first.
- Elliptical or free-form walls are not reconstructed as curves.
- One floor plan per conversion; no multi-sheet alignment.

## Editing

- Openings can be inserted on straight walls only.
- Trim, extend, split and join work on straight walls and lines.
- Rotation is numeric or 90°, not by dragging.
- No copy, paste, mirror or offset.

## Export

- DXF is AutoCAD 2000 (AC1015). Verified with ezdxf and LibreCAD 2.2 only. **Not tested in
  AutoCAD, BricsCAD or other products.**
- No DWG or IFC.

## Platform

- Windows installer is unsigned: SmartScreen will warn.
- macOS builds are not produced; Linux is used for development only.
- No automatic updates.
- No spatial index or viewport culling. Snapping stays fast to 20,000 entities; drawing
  speed on very large documents has not been measured.
- Large plans need memory: about 1.3 GB at 74 megapixels (see BENCHMARKS.md).
