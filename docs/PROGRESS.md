# Progress

Last updated: 2026-12-28.

## Starting state

The repository was empty, with no commits. All content was created from then on, on
branch `claude/brave-gauss-xgjvbz`.

Development environment: Linux container, 4 vCPUs, 15 GB; Rust 1.101.0 (pinned in
`rust-toolchain.toml`), Node 22, pnpm 10.28.0, Python 3.13.

## State by milestone

See [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md). M0–M3, M5–M7 met (recognition on
synthetic data only); M4 not met; M8 and M9 partly.

## Verified

- 68 Rust tests and 15 interface tests pass.
- Browser end-to-end test against the real core: import to DXF export and save.
- Desktop application smoke test on Linux (WebKitGTK).
- DXF read back with ezdxf; rendered in LibreCAD 2.2.
- `cargo audit` and `pnpm audit --prod` clean.
- CI on Windows: Rust tests, installer build, silent install, application starts.
- Benchmarks in [BENCHMARKS.md](BENCHMARKS.md).

## Not verified

- Anything on real-world plans.
- Installed-application smoke test and uninstall on Windows (check the latest CI run).
- Use on a physical Windows 10/11 machine; native file dialogs; drag and drop; paste;
  high-DPI.
- AutoCAD, BricsCAD or other CAD products.

## Next actions

1. Confirm the Windows job of the latest CI run; fix what it reports.
2. Obtain real floor plans with permission and measure.
3. Learned recognition (M4): train a small segmentation model on synthetic data, export
   to ONNX, check parity, and keep it only if it measurably helps.

## Waiting on the owner

Real plans; code signing certificate; license signing key; legal entity and lawyer review;
prices and evaluation length; payment provider; repository visibility (it is currently
public); release authorization.

## Reproduce

```bash
cargo test --workspace
```

```bash
cd apps/desktop && pnpm install && pnpm test && pnpm build
```

```bash
python ml/evaluation/evaluate.py --cli target/release/floorconvert-cli --split test --count 50
```

Python needs `numpy` and `pillow` (benchmarks) and `ezdxf` (interoperability).
