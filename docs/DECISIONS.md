# Decisions

| # | Decision | Reason | Revisit when |
| --- | --- | --- | --- |
| 1 | Pure Rust image processing instead of OpenCV | Simple Windows packaging, one toolchain, no large native dependency; the needed operators are small | A required operator is impractical to implement well |
| 2 | `hayro` for PDF | Pure Rust, permissive, gives paths and text; no PDFium binary to ship | Real PDFs show rendering gaps |
| 3 | Own DXF R2000 writer | Small, exactly the entities needed; verified with ezdxf and LibreCAD | DWG or newer DXF features are needed |
| 4 | Rule-based recognition first | Deterministic, explainable, needs no licensed dataset | Real plans show failures rules cannot fix |
| 5 | Plan units are working pixels; calibration is a multiplier | Recalibration never rewrites geometry, so no drift | — |
| 6 | Project file is a ZIP with JSON | Inspectable, versionable, no database needed; SQLite adds nothing yet | A recent-projects index or large libraries are needed |
| 7 | Plain CSS with design tokens, Radix primitives; no Tailwind or motion library | Small dependency surface; motion is minimal | — |
| 8 | PixiJS for the viewport | GPU drawing without a DOM node per entity | — |
| 9 | One dispatcher for desktop and test harness | The browser test exercises the same code as the app | — |
| 10 | Evaluation is 30 days with all exports; after it, export is disabled but projects open, edit and save | Meaningful evaluation without degrading geometry | **Owner to confirm** |
| 11 | NSIS installer, per-user or per-machine, WebView2 bootstrapper embedded | Small installer; Windows 10/11 normally include WebView2 | Customers need fully offline installation |
| 12 | Text in images is read with a pretrained PP-OCRv4 recognition model through `tract` | Apache-2.0, 11 MB, runs on the CPU in pure Rust; training an own reader would need licensed fonts and data | Other scripts or handwriting are needed |
| 13 | No trained geometry model yet | Public datasets found are non-commercial; a model trained only on the synthetic generator could not show a gain on anything it was not built from. Hatched walls, the clearest rule failure found, were solved by a rule | Annotated real plans with commercial rights exist |
| 14 | Photographs are squared up from the drawing's own straight lines, not by finding the sheet's corners or by a model | Works when the sheet's corners are out of frame or hard to see, needs no dataset, and leaves flat scans alone | Real photographs show curl or lens distortion that needs a mesh or a model |
