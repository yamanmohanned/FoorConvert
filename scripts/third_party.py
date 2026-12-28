#!/usr/bin/env python3
"""Generate the third-party notices and a CycloneDX inventory of shipped code.

Covers what the Windows desktop application links or bundles: normal Rust
dependencies of the desktop crate for the Windows target, production JavaScript
packages, and assets embedded by dependencies.

    python scripts/third_party.py           # rewrite the files
    python scripts/third_party.py --check   # fail if they are out of date
"""

from __future__ import annotations

import hashlib
import json
import shutil
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
NOTICES = ROOT / "docs" / "THIRD_PARTY_NOTICES.md"
SBOM = ROOT / "docs" / "sbom.cdx.json"
TARGET = "x86_64-pc-windows-msvc"

# Data embedded by dependencies under terms of its own.
ASSETS = [
    ("hayro-font", "assets/LICENSE_FOXIT", "Foxit substitute fonts for the standard PDF fonts (from PDFium)"),
    ("hayro-cmap", "assets/LICENSE.txt", "Adobe character maps for PDF text"),
    ("hayro-interpret", "assets/CGATS_LICENSE.txt", "Compact CMYK colour profile"),
]

# Machine-learning models compiled into the application: (directory, name, version, license).
MODELS = [
    ("assets/models/ppocr-v4-rec", "PP-OCRv4 mobile text recognition", "4", "Apache-2.0"),
]

MIT = """Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""


def run(*command: str, cwd: Path = ROOT) -> str:
    executable = shutil.which(command[0]) or command[0]
    return subprocess.run(
        [executable, *command[1:]], cwd=cwd, check=True, capture_output=True, text=True, encoding="utf-8"
    ).stdout


def rust_components() -> list[dict]:
    metadata = json.loads(run("cargo", "metadata", "--format-version", "1", "--locked"))
    packages = {(p["name"], p["version"]): p for p in metadata["packages"]}
    tree = run(
        "cargo", "tree", "-p", "floorconvert-desktop", "-e", "normal", "--target", TARGET,
        "--prefix", "none", "--format", "{p}", "--locked",
    )  # fmt: skip
    shipped = set()
    for line in tree.splitlines():
        parts = line.split()
        if len(parts) >= 2:
            shipped.add((parts[0], parts[1].lstrip("v")))
    out = []
    for key in sorted(shipped):
        package = packages[key]
        # Workspace members are our own code.
        if package["source"] is None:
            continue
        out.append(
            {
                "name": package["name"],
                "version": package["version"],
                "license": (package["license"] or "see license file").replace("/", " OR "),
                "directory": Path(package["manifest_path"]).parent,
                "purl": f"pkg:cargo/{package['name']}@{package['version']}",
            }
        )
    return out


def javascript_components() -> list[dict]:
    listed = json.loads(run("pnpm", "licenses", "list", "--prod", "--json", cwd=ROOT / "apps" / "desktop"))
    out = []
    for license_name, packages in listed.items():
        for package in packages:
            for version, path in zip(package["versions"], package["paths"]):
                out.append(
                    {
                        "name": package["name"],
                        "version": version,
                        "license": license_name,
                        "directory": Path(path),
                        "purl": f"pkg:npm/{package['name'].replace('@', '%40')}@{version}",
                    }
                )
    return sorted(out, key=lambda c: (c["name"], c["version"]))


def license_texts(directory: Path) -> list[str]:
    files = sorted(
        p
        for p in directory.iterdir()
        if p.is_file() and p.name.lower().startswith(("license", "licence", "copying", "notice", "unlicense"))
    )
    return [normalise(p.read_text(encoding="utf-8", errors="replace")) for p in files]


def normalise(text: str) -> str:
    return "\n".join(line.rstrip() for line in text.replace("\r\n", "\n").strip().split("\n"))


def build() -> tuple[str, str]:
    components = rust_components() + javascript_components()
    by_text: dict[str, list[str]] = defaultdict(list)
    without_text = []
    for c in components:
        label = f"{c['name']} {c['version']}"
        texts = license_texts(c["directory"])
        if not texts:
            without_text.append(f"- {label}: {c['license']}")
        for text in texts:
            by_text[text].append(label)
    for crate, relative, title in ASSETS:
        owner = next(c for c in components if c["name"] == crate)
        by_text[normalise((owner["directory"] / relative).read_text(encoding="utf-8"))].append(title)

    for directory, name, _, _ in MODELS:
        by_text[normalise((ROOT / directory / "LICENSE").read_text(encoding="utf-8"))].append(name)

    lines = [
        "# Third-party notices",
        "",
        "FloorConvert includes the components below. Each keeps its own license.",
        "Source code of the components under the Mozilla Public License 2.0, used",
        "unmodified, is available from https://crates.io under the names and versions listed.",
        "",
        "Generated by `scripts/third_party.py`; do not edit by hand.",
        "",
        "## Components",
        "",
        "| Component | Version | License |",
        "| --- | --- | --- |",
    ]
    lines += [f"| {c['name']} | {c['version']} | {c['license']} |" for c in components]
    if without_text:
        lines += [
            "",
            "## Components whose package carries no license file",
            "",
            "The standard text of the declared license applies to these, with copyright held",
            "by their respective authors. The MIT text follows; the others appear under",
            "License texts.",
            "",
            *without_text,
            "",
            "````text",
            MIT,
            "````",
        ]
    lines += ["", "## Bundled models", ""]
    for directory, _, _, _ in MODELS:
        notice = normalise((ROOT / directory / "NOTICE.md").read_text(encoding="utf-8"))
        lines += [f"##{line}" if line.startswith("# ") else line for line in notice.split("\n")]
    lines += ["", "## License texts", ""]
    for text, users in sorted(by_text.items(), key=lambda item: sorted(item[1])):
        lines += [f"### {', '.join(sorted(set(users)))}", "", "````text", text, "````", ""]

    sbom = {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "version": 1,
        "metadata": {"component": {"type": "application", "name": "FloorConvert"}},
        "components": [
            {
                "type": "library",
                "name": c["name"],
                "version": c["version"],
                "purl": c["purl"],
                "licenses": [{"expression": c["license"]}],
            }
            for c in components
        ]
        + [
            {
                "type": "machine-learning-model",
                "name": name,
                "version": version,
                "hashes": [{"alg": "SHA-256", "content": hashlib.sha256((ROOT / d / "model.onnx").read_bytes()).hexdigest()}],
                "licenses": [{"expression": license_name}],
            }
            for d, name, version, license_name in MODELS
        ],
    }
    return "\n".join(lines), json.dumps(sbom, indent=1) + "\n"


def main() -> int:
    outputs = dict(zip((NOTICES, SBOM), build()))
    if "--check" in sys.argv:
        stale = [p.name for p, text in outputs.items() if not p.exists() or p.read_text(encoding="utf-8") != text]
        if stale:
            print(f"out of date: {', '.join(stale)}; run python scripts/third_party.py")
            return 1
        return 0
    for path, text in outputs.items():
        path.write_text(text, encoding="utf-8", newline="\n")
        print(f"wrote {path.relative_to(ROOT)} ({len(text) // 1024} kB)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
