# System architecture

A local-first desktop application: a Rust core with a web interface hosted by Tauri 2.

```
React + PixiJS interface  (apps/desktop/src)
        │  JSON commands / bytes
Tauri shell (src-tauri)    dev-server (browser testing only)
        └───────────┬──────────┘
            application-core: App::dispatch → Session → Editor
   ┌────────┬───────────┼───────────┬───────────┬──────────┐
 import   recognition  editing   validation   export   project/licence
```

## Crates

| Crate | Responsibility |
| --- | --- |
| `geometry-engine` | Points, segments, arcs, polygons, homographies, fitting, tolerances |
| `document-model` | Entities, layers, calibration, transactional editor |
| `image-processing` | Decoding with limits, preprocessing, binary masks |
| `pdf-import` | Page inspection, rendering, native path and text extraction |
| `vectorization` | Raster or vector input → common `Evidence` |
| `text-recognition` | Local reading of dimension values and room names in images |
| `recognition-engine` | Rule-based interpretation of evidence into entities |
| `topology-engine` | Wall merging, junctions, joined wall bodies, rooms |
| `validation-engine` | Quality findings |
| `cad-export` | One display list; DXF, SVG, PDF, PNG, JSON, CSV writers |
| `project-format` | `.fcproj` container, atomic save, autosave |
| `licensing` | Signed license tokens and entitlements |
| `application-core` | Conversion pipeline, commands, session, view model, dispatcher |
| `cli` | Headless conversion |
| `dev-server` | Loopback HTTP harness for the interface; not shipped |

## Invariants

- One authoritative document in the core. Each command returns a fresh view of it.
- Display, hit testing and export derive from the same entity primitives.
- Editing is transactional; hosted openings follow their walls and derived rooms are
  recomputed inside the same transaction.
- The original file is stored unmodified; preparation is a recipe applied to a copy.
- Recognition is deterministic for equal input and options.

## Threading

Conversion runs outside the session lock with progress polling and cancellation, so the
interface stays responsive. A panic inside a parser or recogniser is caught and reported.

## Interface boundary

The webview has no file system, shell or network permission. It calls seven application
commands; all dialogs are opened by the Rust side.
