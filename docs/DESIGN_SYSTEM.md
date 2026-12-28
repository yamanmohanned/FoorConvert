# Design system

A drafting instrument, not a dashboard. Tokens are in
`apps/desktop/src/styles/tokens.css`; components use tokens only.

## Colour

| Token | Dark | Light | Meaning |
| --- | --- | --- | --- |
| `--canvas` | `#101316` | `#eef1f4` | Drawing area |
| `--surface` | `#171b20` | `#ffffff` | Panels and bars |
| `--accent` | `#4c86ff` | `#1c5ae0` | Selection, primary action |
| `--geometry` | `#3fcbe6` | `#05748f` | Reconstructed geometry |
| `--review` | `#f0a93c` | `#a35f00` | Needs a person's judgement |
| `--danger` | `#f0686a` | `#c62f34` | Errors, destructive hover |

Amber is reserved for review and uncertainty.

## Type

Inter for interface text; JetBrains Mono with tabular figures for coordinates and
measurements (both SIL OFL 1.1, bundled).

## Shape and motion

4 px spacing steps, 3–5 px radii, hairline separators. Translucency only on floating
surfaces. Motion is limited to 120 ms state changes and is removed under
`prefers-reduced-motion`; nothing delays editing.

## Signature elements

- The **graphic scale** in the drawing corner: a real scale bar once calibrated, an amber
  statement that lengths are pixels until then.
- Drafting snap markers: square end point, triangle midpoint, cross intersection.

## Display notes

On the dark theme the overlaid source image is shown inverted so geometry stays legible.
Side by side shows it unaltered. Exports are unaffected.
