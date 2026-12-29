# FloorConvert

**From static plans to editable geometry.** A VELQOR desktop application that converts
architectural floor plans (scans, photographs, images and PDF drawings) into editable,
layered CAD geometry. Everything runs on the user's computer.

> Reconstructed drawings require professional verification before engineering,
> construction, regulatory or safety-critical use.

## Status

Pre-release (0.1.0). The pipeline, editor and exporters work and are covered by automated
tests. Accuracy has been measured **only on synthetic drawings**; no real-world plans have
been evaluated yet. See [docs/PROGRESS.md](docs/PROGRESS.md) and
[docs/KNOWN_LIMITATIONS.md](docs/KNOWN_LIMITATIONS.md) before relying on it.

## What it does

- Imports PNG, JPEG, TIFF, BMP and PDF (native vector paths where the page has them).
- Non-destructive preparation: rotation, deskew, perspective, region, cleanup.
- Reconstructs walls (straight, diagonal, curved), doors, windows, openings, columns,
  stair flights and rooms, keeping unrecognised linework rather than discarding it.
- Lets you check the result against the source and correct it, with undo for every edit.
- Reads printed dimension values and room names in images, locally, as suggestions.
- Calibrates to real units from a distance you confirm.
- Exports DXF, SVG, PDF, PNG, JSON and CSV.

## Build

Requirements: Rust stable (1.92+), Node.js 22, pnpm 10. On Linux also
`libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev`; on Windows the MSVC build tools and
WebView2.

```bash
cd apps/desktop && pnpm install && pnpm build
```

```bash
cd apps/desktop && pnpm tauri build
```

The command line converter needs no interface toolchain:

```bash
cargo run --release -p floorconvert-cli -- plan.png -o plan.dxf --mm-per-px 10
```

## Test

```bash
cargo test --workspace
```

```bash
cd apps/desktop && pnpm test
```

Interoperability, end-to-end and benchmark commands are in
[docs/TEST_STRATEGY.md](docs/TEST_STRATEGY.md). The interface must be built before
`cargo test --workspace`, because the desktop crate embeds it.

## Repository

| Path | Contents |
| --- | --- |
| `apps/desktop` | React interface and the Tauri shell (`src-tauri`) |
| `crates/` | Rust core, command line tool and development server |
| `ml/` | Synthetic plan generator and evaluation |
| `tests/` | Interoperability, end-to-end tests and fixtures |
| `docs/` | Design, status, user and commercial documents |

## License

Proprietary. Copyright (c) VELQOR. All rights reserved. See [LICENSE](LICENSE).
Third-party components keep their own licenses
([docs/LICENSE_AUDIT.md](docs/LICENSE_AUDIT.md)).
