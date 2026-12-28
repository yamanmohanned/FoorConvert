# Product requirements

## Problem

Architects, civil engineers, interior designers and CAD technicians often have a floor
plan only as a scan, photograph or PDF and must redraw it by hand before they can use it.

## Product

A local desktop application that reconstructs such a plan as editable CAD geometry, shows
where it is uncertain, and lets a professional verify and correct it before export.

It is **not** a CAD suite, BIM platform or structural tool. Scope: import, recognise,
reconstruct, correct, validate, export.

## Requirements and status

| Area | Requirement | Status |
| --- | --- | --- |
| Import | PNG, JPEG, TIFF, BMP | Done |
| Import | Vector, raster and mixed PDF with page selection | Done (mixed pages use the vector layer) |
| Import | Drag and drop, paste | Done; not covered by automated tests |
| Preparation | Rotate, deskew, perspective, region, cleanup, preview | Done |
| Scale | Reference distances, units, residuals, PDF print scale | Done |
| Scale | Dimension suggestions | PDF text, and text recognition for images (measured on synthetic data only) |
| Recognition | Walls, doors, windows, openings, columns, rooms, stairs | Done (rule based), measured on synthetic data |
| Recognition | Room names | PDF text, and text recognition for images |
| Recognition | Machine-learned geometry model | Not done |
| Correction | Draw, insert, split, join, trim, extend, move, rotate, delete, numeric edit | Done |
| Quality | Findings with severity, navigation and recorded decisions | Done |
| Export | DXF, SVG, PDF, PNG, JSON, CSV | Done |
| Export | DWG, IFC | Out of scope for now |
| Projects | Versioned file, atomic save, backup, autosave, recovery | Done |
| Projects | Recent projects list | Done |
| Licensing | Offline signed license, evaluation period | Done; no payment provider |
| Platform | Windows installer | Built and smoke tested in CI; unsigned |
