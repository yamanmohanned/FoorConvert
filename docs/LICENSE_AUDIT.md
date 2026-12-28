# License audit

Scope: what the Windows application links or bundles. The full list with texts is
generated into [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) (installed with the
program) and [sbom.cdx.json](sbom.cdx.json); CI fails if they are out of date.

| Group | Terms | Assessment |
| --- | --- | --- |
| Most Rust crates and JavaScript packages | MIT, Apache-2.0, BSD, ISC, Zlib, 0BSD, Unicode-3.0, BSL-1.0, CC0 | Permissive; attribution provided |
| `cssparser`, `cssparser-macros`, `selectors`, `dtoa-short`, `option-ext` | MPL-2.0 | Used unmodified; file-level copyleft; source availability noted in notices |
| Foxit substitute fonts (in `hayro-font`) | BSD-3-Clause (PDFium) | Attribution provided |
| Adobe character maps (in `hayro-cmap`) | BSD-3-Clause | Attribution provided |
| Inter, JetBrains Mono | SIL OFL 1.1 | Bundling permitted; not sold on their own |
| Microsoft WebView2 bootstrapper | Microsoft distribution terms | Redistribution is the intended use; owner to accept terms |
| NSIS installer stub | zlib/libpng | Permissive |

No GPL, LGPL or AGPL component is linked on Windows. No datasets or model weights are
included.

To confirm before release: a few packages ship no license file (listed in the notices),
so their copyright lines should be taken from the upstream repositories; a lawyer should
review this audit. The Linux development build additionally uses the system WebKitGTK and
GTK (LGPL), which is not distributed.
