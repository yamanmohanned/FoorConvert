# Implementation plan and acceptance gates

| Milestone | Acceptance gate | State |
| --- | --- | --- |
| M0 Architecture | Geometry specification; crate boundaries | Met |
| M1 Desktop foundation | Runnable shell, design system, command architecture | Met |
| M2 Import and preparation | All listed formats; limits; non-destructive recipe | Met |
| M3 Classical vectorization | Clean plan → valid editable DXF | Met |
| M4 Machine-learned recognition | Dataset registry, training, ONNX inference, measured gain | **Not met** |
| M5 Geometry reconstruction | Junctions, merging, openings, rooms; deterministic | Met on synthetic data |
| M6 CAD workspace | All correction tools with undo | Met |
| M7 Export and validation | Independent DXF read-back; quality inspector | Met |
| M8 Beta quality | Real plans, profiling, security review, Windows tests | **Partly**: no real plans |
| M9 Commercial readiness | Signed installer, licensing, documents, launch material | **Partly**: unsigned; owner decisions open |

## Next, in order

1. Collect real floor plans with permission; annotate; measure; fix the largest failures.
2. Improve plain wall openings, the weakest class.
3. Decide on a learned model using the real-plan failures (see AI specification).
4. Code signing certificate, license issuing key, payment provider (owner).
