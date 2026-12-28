# Test strategy

| Layer | Where | Command |
| --- | --- | --- |
| Geometry unit and property tests | `crates/geometry-engine` | `cargo test --workspace` |
| Editing, undo, calibration | `crates/document-model`, `application-core/tests/session.rs` | same |
| Random editing sessions (property) | `application-core/tests/properties.rs` | same |
| Conversion regression on generated drawings | `application-core/tests/conversion.rs`, `pdf.rs` | same |
| Project format: round trip, corruption, hostile archive | `crates/project-format/tests` | same |
| Licensing | `crates/licensing` | same |
| Dispatcher, recovery, evaluation expiry | `application-core/tests/app.rs` | same |
| Interface logic | `apps/desktop/src/lib/*.test.ts` | `pnpm test` |
| Independent DXF read-back (ezdxf) | `tests/interop/verify_dxf.py` | `python tests/interop/verify_dxf.py` |
| Interface end to end, real core | `tests/e2e/workspace.mjs` | `node tests/e2e/workspace.mjs <dir>` |
| Packaged application (real webview) | `tests/e2e/desktop-smoke.mjs` | with `tauri-driver` running |
| Recognition benchmarks | `ml/evaluation/evaluate.py` | see BENCHMARKS.md |

The end-to-end test needs a built interface, `cargo build --release -p dev-server` and
Playwright on `NODE_PATH`. CI (`.github/workflows/build.yml`) runs all but the benchmarks,
and additionally installs, smoke tests and uninstalls the Windows package.

## Not covered

Native file dialogs, drag and drop, clipboard paste, perspective and region picking in
the interface, high-DPI layouts, and any real-world drawing.
