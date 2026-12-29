# Progress

Last updated: 2026-12-29.

## Starting state

The repository was empty, with no commits. All content was created from then on, on
branch `claude/brave-gauss-xgjvbz`.

Development environment: Linux container, 4 vCPUs, 15 GB; Rust 1.101.0 (pinned in
`rust-toolchain.toml`), Node 22, pnpm 10.28.0, Python 3.13.

## State by milestone

See [IMPLEMENTATION_PLAN.md](IMPLEMENTATION_PLAN.md). M0–M3 and M5–M7 met (recognition
measured on synthetic data only); M4 not met; M8 and M9 partly.

## Verified

- 87 Rust tests and 17 interface tests pass, including a golden geometry test and a
  project compatibility fixture.
- Browser end-to-end test against the real core: import to DXF export and save.
- Desktop application smoke test on Linux (WebKitGTK), run on an earlier build.
- CI on Windows (GitHub runner): Rust tests, installer build, silent install, the
  installed application starts, converts a plan and writes DXF, silent uninstall.
- DXF read back with ezdxf; rendered in LibreCAD 2.2.
- `cargo audit` (one unmaintained-crate warning) and `pnpm audit --prod` clean.
- Benchmarks in [BENCHMARKS.md](BENCHMARKS.md).

## Not verified

- Anything on real-world plans, other fonts than DejaVu Sans, or handwriting.
- Use on a physical Windows 10/11 machine; the Windows interface has not been looked at
  by a person; native file dialogs; drag and drop; paste; high-DPI.
- AutoCAD, BricsCAD or other CAD products.

## Next actions

1. Obtain real floor plans with permission, annotate, measure, fix the largest failures.
2. Check photograph correction on real photographs (curl, lens distortion, shadows); it
   has been measured on simulated ones only.
3. Train a geometry model if the real plans show a need (DECISIONS.md, 13).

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
