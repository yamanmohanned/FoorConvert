# Known limitations

## Recognition

- Measured only on synthetic plans. **Performance on real scans and photographs is
  unknown** and should be expected to be noticeably worse.
- Plain wall openings without a door or window symbol are often missed or misread.
- Furniture, symbols, hatching and patterned walls are not recognised; they may be kept
  as unclassified linework or confuse wall detection.
- No OCR: text in images is not read (room names, dimensions). PDF text is read.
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
- Large plans (tens of megapixels) have not been benchmarked.
