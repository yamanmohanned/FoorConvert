# Working on FloorConvert

Read `docs/PROGRESS.md` first, then `docs/SYSTEM_ARCHITECTURE.md`. Geometry rules live in
`docs/GEOMETRY_SPECIFICATION.md` and are authoritative.

## Rules

- All interface text, documentation, errors and code comments are in English.
- The Rust core is authoritative. The interface renders what the core returns and edits
  only through commands; it never stores derived geometry of its own.
- Plan coordinates are y-up in working-image pixels; calibration is only a multiplier.
- Every edit is one transaction with exact undo.
- Never claim accuracy, compatibility or platform support that has not been verified.
  Record measurements in `docs/BENCHMARKS.md` with the command that produced them.
- Never weaken or disable a test to make it pass.
- No private keys, customer plans, or datasets/models without verified commercial
  licenses in the repository.

## Checks before a commit

```bash
cargo fmt --all --check
```

```bash
cargo clippy --workspace --all-targets -- -D warnings -A clippy::needless_range_loop -A clippy::too_many_arguments -A clippy::neg_cmp_op_on_partial_ord
```

```bash
cargo test --workspace
```

```bash
cd apps/desktop && pnpm test && pnpm build
```
