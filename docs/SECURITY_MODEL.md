# Security and privacy model

## Assets and threats

User drawings are confidential. Imported files and project files are untrusted input.

| Threat | Control |
| --- | --- |
| Hostile image or PDF | Memory-safe Rust parsers; size, pixel and page limits; panics caught during conversion. No scripts or embedded files are executed. |
| Hostile project archive | Fixed entry names only; declared-size limits; SHA-256 per entry; no paths taken from the archive. |
| Recovery identifiers | Validated; cannot address files outside the recovery folder. |
| Compromised webview content | CSP without inline or eval script; no remote content; no file, shell or network permission. |
| Forged license | Ed25519 signature verified against a public key embedded at build time; no private key in the application or repository. |
| Interrupted save | Temporary file, flush, rename; previous version kept as `.bak`. |
| Vulnerable dependency | `cargo audit` and `pnpm audit` in CI; lockfiles committed. |

## Privacy

No network requests, telemetry or accounts. Autosave copies (which include the imported
plan) are stored unencrypted in the application data folder until saved or discarded.
The crash note contains only the version and a source code location.

## Residual risks

- The installer and binaries are **not code signed**.
- No external security review or fuzzing campaign has been performed.
- Offline licensing deters casual copying only; a modified binary can bypass it, and the
  evaluation period can be reset by deleting application data.
- The development server is for testing and must not be shipped or exposed.
