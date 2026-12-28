# Export compatibility

| Format | Contents | Verified with |
| --- | --- | --- |
| DXF (AutoCAD 2000, AC1015) | LINE, LWPOLYLINE, ARC, CIRCLE, TEXT, BLOCK, INSERT, DIMENSION on named layers; real units when calibrated | ezdxf 1.4 (strict read, audit, geometry comparison); LibreCAD 2.2 (visual) |
| SVG | Layered vector drawing | Automated structure tests |
| PDF | Vector drawing on one page | Automated structure tests |
| PNG | Picture of the drawing | Visual check |
| JSON | The complete document model | Round-trip tests |
| CSV | Schedule of objects with measurements | Automated tests |

**Not tested** in AutoCAD, BricsCAD, DraftSight or other products. No DWG or IFC.

Layers: `A-WALL`, `A-WALL-CENTER`, `A-DOOR`, `A-WINDOW`, `A-COLUMN`, `A-STAIR`,
`A-ROOM`, `A-DIMS`, `A-TEXT`, `A-FURNITURE`, `A-UNCLASSIFIED`.

Without a scale, coordinates are written in image pixels and the export says so.
